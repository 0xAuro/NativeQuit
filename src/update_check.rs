//! Background GitHub release update check via Windows `WinHttp`.

use std::collections::VecDeque;
use std::ffi::c_void;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

use windows_sys::Win32::Networking::WinHttp::{
    WinHttpCloseHandle, WinHttpConnect, WinHttpOpen, WinHttpOpenRequest, WinHttpQueryHeaders,
    WinHttpReceiveResponse, WinHttpSendRequest, WinHttpSetOption, WinHttpSetTimeouts,
    WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, WINHTTP_DISABLE_REDIRECTS, WINHTTP_FLAG_SECURE,
    WINHTTP_OPTION_DISABLE_FEATURE, WINHTTP_QUERY_LOCATION,
};

use crate::log;

const REPO_HOST: &str = "github.com";
const LATEST_RELEASE_PATH: &str = "/0xAuro/NativeQuit/releases/latest";
pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");

/// Minimum recommended VISE version for this release.
/// Bump this constant per release (v0.9.1 includes pause row routing fixes and ABI 1.10 #342 polish).
pub const MIN_VISE_VERSION: &str = "0.9.1";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UpdateNotice {
    ModUpdate { current: String, latest: String },
    OutdatedVise { installed: String, minimum: String },
}

impl UpdateNotice {
    pub fn hint_title(&self) -> &'static str {
        match self {
            UpdateNotice::ModUpdate { .. } => "NativeQuit Update Available",
            UpdateNotice::OutdatedVise { .. } => "VISE Update Recommended",
        }
    }

    pub fn toast_lines(&self) -> (String, &'static str) {
        match self {
            UpdateNotice::ModUpdate { current, latest } => (
                format!("v{latest} available (current: v{current})"),
                "github.com/0xAuro/NativeQuit/releases",
            ),
            UpdateNotice::OutdatedVise { installed, minimum } => (
                format!("Installed VISE v{installed} is below v{minimum}"),
                "Update VISE (warn_outdated_vise = false hides)",
            ),
        }
    }

    pub fn hint_body(&self) -> String {
        match self {
            UpdateNotice::ModUpdate { current, latest } => format!(
                "v{latest} is out (you have v{current}). Download from github.com/0xAuro/NativeQuit/releases"
            ),
            UpdateNotice::OutdatedVise { installed, minimum } => format!(
                "Installed VISE v{installed} is below v{minimum}. Update VISE to avoid bugs. Set warn_outdated_vise = false in NativeQuit.ini to hide."
            ),
        }
    }
}

static CHECK_STARTED: AtomicBool = AtomicBool::new(false);
static HAS_PENDING: AtomicBool = AtomicBool::new(false);
static PENDING_NOTICE: Mutex<VecDeque<UpdateNotice>> = Mutex::new(VecDeque::new());

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Semver(u64, u64, u64);

fn parse_semver(raw: &str) -> Option<Semver> {
    let trimmed = raw.trim();
    let without_v = trimmed
        .strip_prefix('v')
        .or_else(|| trimmed.strip_prefix('V'))
        .unwrap_or(trimmed);
    let core = without_v.split(['-', '+']).next()?;
    let mut parts = core.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next()?.parse().ok()?;
    let patch = parts.next()?.parse().ok()?;
    if parts.next().is_some() {
        return None;
    }
    Some(Semver(major, minor, patch))
}

fn is_newer(current: &str, latest: &str) -> bool {
    match (parse_semver(current), parse_semver(latest)) {
        (Some(c), Some(l)) => l > c,
        _ => false,
    }
}

fn extract_tag_from_location(location: &str) -> Option<String> {
    let after = location.rsplit("/tag/").next()?;
    let tag = after.split(['?', '#']).next()?.trim();
    let ver = tag
        .strip_prefix('v')
        .or_else(|| tag.strip_prefix('V'))
        .unwrap_or(tag);
    parse_semver(ver)?;
    Some(ver.to_string())
}

fn to_wide_null(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

struct WinHttpHandle(*mut c_void);

impl Drop for WinHttpHandle {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                WinHttpCloseHandle(self.0);
            }
        }
    }
}

fn fetch_latest_version() -> Option<String> {
    let agent = to_wide_null(&format!("NativeQuit/{CURRENT_VERSION}"));
    let session = WinHttpHandle(unsafe {
        WinHttpOpen(
            agent.as_ptr(),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            std::ptr::null(),
            std::ptr::null(),
            0,
        )
    });
    if session.0.is_null() {
        return None;
    }
    unsafe {
        WinHttpSetTimeouts(session.0, 4_000, 4_000, 4_000, 4_000);
    }

    let host = to_wide_null(REPO_HOST);
    let conn = WinHttpHandle(unsafe { WinHttpConnect(session.0, host.as_ptr(), 443, 0) });
    if conn.0.is_null() {
        return None;
    }

    let method = to_wide_null("HEAD");
    let path = to_wide_null(LATEST_RELEASE_PATH);
    let req = WinHttpHandle(unsafe {
        WinHttpOpenRequest(
            conn.0,
            method.as_ptr(),
            path.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            std::ptr::null_mut(),
            WINHTTP_FLAG_SECURE,
        )
    });
    if req.0.is_null() {
        return None;
    }

    let disable_redirects = WINHTTP_DISABLE_REDIRECTS;
    unsafe {
        WinHttpSetOption(
            req.0,
            WINHTTP_OPTION_DISABLE_FEATURE,
            &disable_redirects as *const u32 as *const c_void,
            std::mem::size_of::<u32>() as u32,
        );
    }

    if unsafe { WinHttpSendRequest(req.0, std::ptr::null(), 0, std::ptr::null(), 0, 0, 0) } == 0 {
        return None;
    }
    if unsafe { WinHttpReceiveResponse(req.0, std::ptr::null_mut()) } == 0 {
        return None;
    }

    let mut byte_len: u32 = 0;
    unsafe {
        WinHttpQueryHeaders(
            req.0,
            WINHTTP_QUERY_LOCATION,
            std::ptr::null(),
            std::ptr::null_mut(),
            &mut byte_len,
            std::ptr::null_mut(),
        );
    }
    if byte_len == 0 || byte_len > 4096 {
        return None;
    }

    let mut buf = vec![0u16; (byte_len as usize).div_ceil(2)];
    let ok = unsafe {
        WinHttpQueryHeaders(
            req.0,
            WINHTTP_QUERY_LOCATION,
            std::ptr::null(),
            buf.as_mut_ptr() as *mut c_void,
            &mut byte_len,
            std::ptr::null_mut(),
        )
    };
    if ok == 0 {
        return None;
    }

    let char_len = (byte_len as usize) / 2;
    let location = String::from_utf16_lossy(&buf[..char_len.min(buf.len())]);
    extract_tag_from_location(&location)
}

pub fn start_background_check() {
    if CHECK_STARTED.swap(true, Ordering::AcqRel) {
        return;
    }
    let _ = std::thread::Builder::new()
        .name("nq-update-check".into())
        .spawn(|| {
            let Some(latest) = fetch_latest_version() else {
                log::line("NativeQuit: update check skipped (offline or unavailable)");
                return;
            };
            if is_newer(CURRENT_VERSION, &latest) {
                log::line(&format!(
                    "NativeQuit: update available: v{latest} (installed: v{CURRENT_VERSION})"
                ));
                let notice = UpdateNotice::ModUpdate {
                    current: CURRENT_VERSION.to_string(),
                    latest,
                };
                push_pending(notice);
            } else {
                log::line(&format!(
                    "NativeQuit: up to date (v{CURRENT_VERSION}, latest v{latest})"
                ));
            }
        });
}

fn push_pending(notice: UpdateNotice) {
    PENDING_NOTICE
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .push_back(notice);
    HAS_PENDING.store(true, Ordering::Release);
}

fn extract_json_string(json: &str, key: &str) -> Option<String> {
    let needle = format!("\"{key}\"");
    let key_pos = json.find(&needle)?;
    let rest = &json[key_pos + needle.len()..];
    let after_colon = rest.trim_start().strip_prefix(':')?.trim_start();
    let after_quote = after_colon.strip_prefix('"')?;
    let end = after_quote.find('"')?;
    Some(after_quote[..end].to_string())
}

fn vise_manifest_candidates(plugin_dir: Option<&Path>) -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Some(dir) = plugin_dir {
        if let Some(parent) = dir.parent() {
            out.push(parent.join("vise-bundle.json"));
        }
        out.push(dir.join("vise-bundle.json"));
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(parent) = exe.parent() {
            out.push(parent.join("vise-bundle.json"));
        }
    }
    out
}

fn claim_vise_warning_once() -> bool {
    use std::sync::atomic::AtomicUsize;
    static CLAIM_HANDLE: AtomicUsize = AtomicUsize::new(0);
    const ERROR_ALREADY_EXISTS: u32 = 183;

    #[link(name = "kernel32")]
    extern "system" {
        fn CreateEventW(
            attrs: *const c_void,
            manual_reset: i32,
            initial_state: i32,
            name: *const u16,
        ) -> *mut c_void;
        fn GetLastError() -> u32;
    }

    let name = to_wide_null("Local\\0xAuro_VISE_Outdated_Warned");
    // SAFETY: valid null-terminated UTF-16 name; handle is intentionally kept alive for process lifetime.
    let handle = unsafe { CreateEventW(std::ptr::null(), 1, 0, name.as_ptr()) };
    if handle.is_null() {
        return true;
    }
    let already = unsafe { GetLastError() } == ERROR_ALREADY_EXISTS;
    CLAIM_HANDLE.store(handle as usize, Ordering::Relaxed);
    !already
}

/// Checks the installed `vise-bundle.json` version against `MIN_VISE_VERSION` and queues a warning if older.
pub fn check_vise_version(plugin_dir: Option<&Path>) {
    if !crate::config::warn_outdated_vise_enabled() {
        log::line("NativeQuit: VISE version warning disabled (warn_outdated_vise = false)");
        return;
    }
    let Some((path, json)) = vise_manifest_candidates(plugin_dir)
        .into_iter()
        .find_map(|p| std::fs::read_to_string(&p).ok().map(|text| (p, text)))
    else {
        log::line("NativeQuit: vise-bundle.json not found; skipping VISE version check");
        return;
    };
    let Some(installed) = extract_json_string(&json, "version") else {
        log::line(&format!(
            "NativeQuit: could not read version from {}",
            path.display()
        ));
        return;
    };
    if is_newer(&installed, MIN_VISE_VERSION) {
        if claim_vise_warning_once() {
            log::line(&format!(
                "NativeQuit: installed VISE v{installed} is older than minimum v{MIN_VISE_VERSION}"
            ));
            push_pending(UpdateNotice::OutdatedVise {
                installed,
                minimum: MIN_VISE_VERSION.to_string(),
            });
        } else {
            log::line(&format!(
                "NativeQuit: installed VISE v{installed} < v{MIN_VISE_VERSION} (warning already claimed by another 0xAuro plugin)"
            ));
        }
    } else {
        log::line(&format!(
            "NativeQuit: installed VISE v{installed} meets minimum v{MIN_VISE_VERSION}"
        ));
    }
}

pub fn has_pending() -> bool {
    HAS_PENDING.load(Ordering::Acquire)
}

pub fn peek_pending() -> Option<UpdateNotice> {
    if !has_pending() {
        return None;
    }
    PENDING_NOTICE
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .front()
        .cloned()
}

pub fn clear_pending() {
    let mut queue = PENDING_NOTICE.lock().unwrap_or_else(|e| e.into_inner());
    queue.pop_front();
    HAS_PENDING.store(!queue.is_empty(), Ordering::Release);
}

#[cfg(test)]
mod tests {
    use super::{
        extract_json_string, extract_tag_from_location, is_newer, parse_semver, Semver,
        UpdateNotice,
    };

    #[test]
    fn semver_parsing_and_comparison() {
        assert_eq!(parse_semver("v0.1.0"), Some(Semver(0, 1, 0)));
        assert_eq!(parse_semver("1.2.3-rc1"), Some(Semver(1, 2, 3)));
        assert_eq!(parse_semver("not-a-ver"), None);
        assert!(is_newer("0.1.0", "0.2.0"));
        assert!(!is_newer("0.2.0", "0.2.0"));
        assert!(!is_newer("0.2.0", "0.1.0"));
    }

    #[test]
    fn extracts_version_from_release_redirect() {
        assert_eq!(
            extract_tag_from_location("https://github.com/0xAuro/NativeQuit/releases/tag/v0.2.0"),
            Some("0.2.0".to_string())
        );
        assert_eq!(
            extract_tag_from_location("https://github.com/0xAuro/NativeQuit/releases"),
            None
        );
    }

    #[test]
    fn notice_fits_vise_255_byte_limit() {
        let notice = UpdateNotice::ModUpdate {
            current: "0.1.0".into(),
            latest: "0.2.0".into(),
        };
        assert!(notice.hint_title().len() <= 255);
        assert!(notice.hint_body().len() <= 255);
    }

    #[test]
    fn extracts_version_from_vise_bundle_json() {
        let json = r#"{ "schema": "vise.bundle_manifest.v1", "version": "0.8.0", "abi": "1.1" }"#;
        assert_eq!(
            extract_json_string(json, "version").as_deref(),
            Some("0.8.0")
        );
        assert!(is_newer("0.8.0", "0.9.1"));
        assert!(!is_newer("0.8.0", "0.8.0"));
        assert!(!is_newer("0.9.0", "0.8.0"));
        let warn = UpdateNotice::OutdatedVise {
            installed: "0.7.1".into(),
            minimum: "0.8.0".into(),
        };
        assert_eq!(warn.hint_title(), "VISE Update Recommended");
        assert!(warn.hint_body().contains("warn_outdated_vise = false"));
    }
}
