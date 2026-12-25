use std::fs::OpenOptions;
use std::io::Write;
use std::path::PathBuf;
use std::sync::OnceLock;

static PATH: OnceLock<PathBuf> = OnceLock::new();

pub fn init_beside_module(module: usize) {
    let _ = PATH.get_or_init(|| {
        let mut buf = [0u16; 1024];
        // SAFETY: `buf` is a valid writable UTF-16 buffer of length `buf.len()`, and `module` is
        // the HMODULE recorded at DLL attach (or 0 for the current executable).
        let len = unsafe {
            windows_sys::Win32::System::LibraryLoader::GetModuleFileNameW(
                module as *mut std::ffi::c_void,
                buf.as_mut_ptr(),
                buf.len() as u32,
            )
        };
        if len == 0 {
            return PathBuf::from("NativeQuit.log");
        }
        PathBuf::from(String::from_utf16_lossy(&buf[..len as usize]))
            .with_file_name("NativeQuit.log")
    });
}

pub fn line(msg: &str) {
    let Some(path) = PATH.get() else {
        return;
    };
    if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(f, "{msg}");
    }
}
