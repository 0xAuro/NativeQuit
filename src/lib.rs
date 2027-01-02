#![cfg(windows)]
#![allow(non_snake_case, reason = "Windows DLL crate name and DllMain ABI")]

mod bg_preview;
mod bg_ttpf;
mod busy_ring;
mod button_icons;
mod cjk_text;
mod config;
mod feature_alert;
mod game_input;
mod lang;
mod log;
mod native_alert;
mod native_settings;
mod quit_modal;
mod save_flow;
mod settings_lang;
mod sony_hid;
mod update_check;
mod vise;

use std::ffi::{c_void, OsString};
use std::io::Read;
use std::os::windows::ffi::OsStringExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Mutex, PoisonError};

use windows_sys::Win32::System::LibraryLoader::{LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32};

#[link(name = "kernel32")]
extern "system" {
    fn GetSystemDirectoryW(buffer: *mut u16, size: u32) -> u32;
}

pub use vise::{vise_plugin_init, vise_plugin_shutdown};

const DLL_PROCESS_ATTACH: u32 = 1;
const MAX_MODULE_PATH_U16: usize = 32_768;
pub(crate) const MAX_CONFIG_FILE_BYTES: usize = 256 * 1024;
pub(crate) const MAX_STATE_FILE_BYTES: usize = 16 * 1024;

static MODULE_HANDLE: AtomicUsize = AtomicUsize::new(0);
static RUNTIME_INIT: AtomicBool = AtomicBool::new(false);
static HOST_INFO: Mutex<Option<vise::HostInfoSnapshot>> = Mutex::new(None);

pub(crate) fn set_host_info(info: Option<vise::HostInfoSnapshot>) {
    *HOST_INFO.lock().unwrap_or_else(PoisonError::into_inner) = info;
}

pub(crate) fn host_info_snapshot() -> Option<vise::HostInfoSnapshot> {
    HOST_INFO
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone()
}

/// Reads a UTF-8 file up to `max_bytes`, rejecting oversized files before allocating unbounded memory.
pub(crate) fn read_bounded_utf8(path: &Path, max_bytes: usize) -> std::io::Result<String> {
    let file = std::fs::File::open(path)?;
    let limit = max_bytes.saturating_add(1) as u64;
    let mut buf = Vec::new();
    file.take(limit).read_to_end(&mut buf)?;
    if buf.len() > max_bytes {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "file exceeds maximum allowed size",
        ));
    }
    String::from_utf8(buf).map_err(|err| std::io::Error::new(std::io::ErrorKind::InvalidData, err))
}

fn system_directory_wide() -> Option<Vec<u16>> {
    // SAFETY: passing null/0 queries the required buffer size including the NUL terminator.
    let needed = unsafe { GetSystemDirectoryW(std::ptr::null_mut(), 0) } as usize;
    if needed == 0 || needed > MAX_MODULE_PATH_U16 {
        return None;
    }
    let mut buf = vec![0u16; needed];
    // SAFETY: `buf` has length `needed` writable UTF-16 code units.
    let written = unsafe { GetSystemDirectoryW(buf.as_mut_ptr(), buf.len() as u32) } as usize;
    if written == 0 || written >= buf.len() {
        return None;
    }
    buf.truncate(written);
    Some(buf)
}

/// Loads a Windows system DLL strictly from System32 using `GetSystemDirectoryW` and
/// `LoadLibraryExW(..., LOAD_LIBRARY_SEARCH_SYSTEM32)`, preventing DLL search-order hijacking
/// from the game or plugin directory.
pub(crate) fn load_system_dll(name: &str) -> *mut c_void {
    const BACKSLASH: u16 = b'\\' as u16;
    const SLASH: u16 = b'/' as u16;
    if let Some(mut path) = system_directory_wide() {
        if !matches!(path.last().copied(), Some(BACKSLASH | SLASH)) {
            path.push(BACKSLASH);
        }
        path.extend(name.encode_utf16());
        path.push(0);
        // SAFETY: `path` is NUL-terminated UTF-16 and `LOAD_LIBRARY_SEARCH_SYSTEM32` restricts
        // dependent DLL resolution to System32.
        let h = unsafe {
            LoadLibraryExW(
                path.as_ptr(),
                std::ptr::null_mut(),
                LOAD_LIBRARY_SEARCH_SYSTEM32,
            )
        };
        if !h.is_null() {
            return h;
        }
    }
    let wide_name: Vec<u16> = name.encode_utf16().chain(std::iter::once(0)).collect();
    // SAFETY: `wide_name` is NUL-terminated UTF-16 and `LOAD_LIBRARY_SEARCH_SYSTEM32` searches
    // only System32.
    unsafe {
        LoadLibraryExW(
            wide_name.as_ptr(),
            std::ptr::null_mut(),
            LOAD_LIBRARY_SEARCH_SYSTEM32,
        )
    }
}

pub(crate) fn module_path_from_handle(module: usize) -> Option<PathBuf> {
    if module == 0 {
        return None;
    }
    let mut cap: usize = 260;
    loop {
        let mut buf = vec![0u16; cap];
        // SAFETY: `buf` is a writable UTF-16 buffer of length `cap` and `module` is a live
        // non-null HMODULE recorded from `DllMain` or `GetModuleHandleW`.
        let len = unsafe {
            windows_sys::Win32::System::LibraryLoader::GetModuleFileNameW(
                module as *mut c_void,
                buf.as_mut_ptr(),
                cap as u32,
            )
        } as usize;
        if len == 0 {
            return None;
        }
        if len < cap {
            return Some(PathBuf::from(OsString::from_wide(&buf[..len])));
        }
        if cap >= MAX_MODULE_PATH_U16 {
            return None;
        }
        cap = (cap * 2).min(MAX_MODULE_PATH_U16);
    }
}

/// Resolves the canonical plugin directory from a module path, stripping VISE's ephemeral
/// `.vise-hot` staging folder so config, log, and persistent state files stay in `plugins\`.
pub(crate) fn plugin_dir_from_module_path(module_path: &Path) -> Option<PathBuf> {
    let dir = module_path.parent()?;
    if dir
        .file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| n.eq_ignore_ascii_case(".vise-hot"))
    {
        return dir.parent().map(Path::to_path_buf);
    }
    Some(dir.to_path_buf())
}

pub(crate) fn plugin_dir_for_module(module: usize) -> Option<PathBuf> {
    module_path_from_handle(module)
        .as_deref()
        .and_then(plugin_dir_from_module_path)
}

fn ini_path_beside_module(plugin_dir: Option<&Path>) -> PathBuf {
    plugin_dir.map_or_else(
        || PathBuf::from("NativeQuit.ini"),
        |dir| dir.join("NativeQuit.ini"),
    )
}

pub(crate) fn ensure_runtime_init() {
    if RUNTIME_INIT.swap(true, Ordering::AcqRel) {
        return;
    }
    let module = MODULE_HANDLE.load(Ordering::Acquire);
    let plugin_dir = plugin_dir_for_module(module);
    log::init_beside_module(module);
    log::line("NativeQuit: runtime initialized");
    let ini = ini_path_beside_module(plugin_dir.as_deref());
    config::init(ini);
    quit_modal::init_audio_restore(plugin_dir.as_deref());
    quit_modal::prewarm_input_backends();
    feature_alert::init(plugin_dir.as_deref());
    bg_preview::init(plugin_dir.as_deref());
    update_check::check_vise_version(plugin_dir.as_deref());
    if config::check_updates_enabled() {
        update_check::start_background_check();
    }
}

/// Resets the runtime-init guard at the end of a non-quitting plugin shutdown so a
/// same-`HMODULE` soft re-init restarts background subsystems cleanly.
pub(crate) fn reset_runtime_init() {
    RUNTIME_INIT.store(false, Ordering::Release);
}

/// Windows DLL entry point.
///
/// # Safety
/// Called by the Windows loader under loader lock; performs no I/O or thread creation.
#[no_mangle]
pub unsafe extern "system" fn DllMain(
    module: *mut c_void,
    reason: u32,
    _reserved: *mut c_void,
) -> i32 {
    if reason == DLL_PROCESS_ATTACH {
        MODULE_HANDLE.store(module as usize, Ordering::Release);
        // SAFETY: `module` is the valid HMODULE supplied by the Windows loader on attach.
        unsafe {
            windows_sys::Win32::System::LibraryLoader::DisableThreadLibraryCalls(module);
        }
    }
    1
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plugin_dir_strips_vise_hot_case_insensitively() {
        let hot = Path::new(r"X:\Game\plugins\.vise-hot\NativeQuit.1234.asi");
        assert_eq!(
            plugin_dir_from_module_path(hot),
            Some(PathBuf::from(r"X:\Game\plugins"))
        );

        let hot_upper = Path::new(r"X:\Game\plugins\.VISE-HOT\NativeQuit.asi");
        assert_eq!(
            plugin_dir_from_module_path(hot_upper),
            Some(PathBuf::from(r"X:\Game\plugins"))
        );

        let normal = Path::new(r"X:\Game\plugins\NativeQuit.asi");
        assert_eq!(
            plugin_dir_from_module_path(normal),
            Some(PathBuf::from(r"X:\Game\plugins"))
        );

        assert_eq!(module_path_from_handle(0), None);
    }

    #[test]
    fn load_system_dll_resolves_system32_modules() {
        assert!(!load_system_dll("winmm.dll").is_null());
        assert!(load_system_dll("nonexistent_nativequit_probe_12345.dll").is_null());
    }

    #[test]
    fn read_bounded_utf8_enforces_size_limit_and_valid_utf8() {
        let dir = std::env::temp_dir().join(format!("nq_bounded_read_{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let ok_path = dir.join("small.txt");
        let big_path = dir.join("big.txt");
        let bad_utf8_path = dir.join("bad.bin");

        std::fs::write(&ok_path, "hello").unwrap();
        std::fs::write(&big_path, vec![b'a'; 33]).unwrap();
        std::fs::write(&bad_utf8_path, [0xFFu8, 0xFEu8]).unwrap();

        assert_eq!(read_bounded_utf8(&ok_path, 32).unwrap(), "hello");
        assert!(read_bounded_utf8(&big_path, 32).is_err());
        assert!(read_bounded_utf8(&bad_utf8_path, 32).is_err());

        let _ = std::fs::remove_dir_all(&dir);
    }
}
