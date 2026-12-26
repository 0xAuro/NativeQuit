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

use std::ffi::c_void;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Once;

pub use vise::{vise_plugin_init, vise_plugin_shutdown};

const DLL_PROCESS_ATTACH: u32 = 1;

static MODULE_HANDLE: AtomicUsize = AtomicUsize::new(0);
static RUNTIME_INIT: Once = Once::new();

fn ini_path_beside_module(module: usize) -> PathBuf {
    let mut buf = [0u16; 1024];
    // SAFETY: `buf` is a valid writable UTF-16 buffer of length `buf.len()`, and `module` is the
    // HMODULE saved from `DllMain` (or 0, which queries the current executable).
    let len = unsafe {
        windows_sys::Win32::System::LibraryLoader::GetModuleFileNameW(
            module as *mut c_void,
            buf.as_mut_ptr(),
            buf.len() as u32,
        )
    };
    if len == 0 {
        return PathBuf::from("NativeQuit.ini");
    }
    PathBuf::from(String::from_utf16_lossy(&buf[..len as usize])).with_file_name("NativeQuit.ini")
}

pub(crate) fn ensure_runtime_init() {
    RUNTIME_INIT.call_once(|| {
        let module = MODULE_HANDLE.load(Ordering::Acquire);
        log::init_beside_module(module);
        log::line("NativeQuit: runtime initialized");
        let ini = ini_path_beside_module(module);
        let plugin_dir = ini.parent().map(std::path::Path::to_path_buf);
        config::init(ini);
        quit_modal::init_audio_restore(plugin_dir.as_deref());
        quit_modal::prewarm_input_backends();
        feature_alert::init(plugin_dir.as_deref());
        update_check::check_vise_version(plugin_dir.as_deref());
        if config::check_updates_enabled() {
            update_check::start_background_check();
        }
    });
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
