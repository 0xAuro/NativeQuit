#![cfg(windows)]
#![allow(non_snake_case)]

mod button_icons;
mod config;
mod feature_alert;
mod lang;
mod log;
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
        let ini_was_missing = !ini.exists();
        let plugin_dir = ini.parent().map(std::path::Path::to_path_buf);
        config::init(ini);
        quit_modal::init_audio_restore(plugin_dir.as_deref());
        quit_modal::prewarm_input_backends();
        feature_alert::init(plugin_dir.as_deref(), ini_was_missing);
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
    }
    1
}
