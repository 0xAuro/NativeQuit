#![cfg(windows)]
#![allow(non_snake_case, reason = "Windows DLL crate name and DllMain ABI")]

mod busy_ring;
mod button_icons;
mod cjk_text;
mod config;
mod feature_alert;
mod game_input;
mod lang;
mod log;
mod native_alert;
mod quit_modal;
mod save_flow;
mod sony_hid;
mod update_check;
mod vise;

use std::ffi::{c_void, OsString};
use std::os::windows::ffi::OsStringExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

pub use vise::{vise_plugin_init, vise_plugin_shutdown};

const DLL_PROCESS_ATTACH: u32 = 1;
const MAX_MODULE_PATH_U16: usize = 32_768;

static MODULE_HANDLE: AtomicUsize = AtomicUsize::new(0);
static RUNTIME_INIT: AtomicBool = AtomicBool::new(false);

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
}
