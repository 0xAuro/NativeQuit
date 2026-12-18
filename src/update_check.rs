//! Background GitHub release update check via Windows `WinHttp`.

use std::ffi::c_void;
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

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UpdateNotice {
    pub current: String,
    pub latest: String,
}

impl UpdateNotice {
    pub fn hint_title(&self) -> &'static str {
        "NativeQuit Update Available"
    }

    pub fn hint_body(&self) -> String {
        format!(
            "v{} is out (you have v{}). Download from github.com/0xAuro/NativeQuit/releases",
            self.latest, self.current
        )
    }
}

static CHECK_STARTED: AtomicBool = AtomicBool::new(false);
static HAS_PENDING: AtomicBool = AtomicBool::new(false);
static PENDING_NOTICE: Mutex<Option<UpdateNotice>> = Mutex::new(None);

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
                let notice = UpdateNotice {
                    current: CURRENT_VERSION.to_string(),
                    latest,
                };
                *PENDING_NOTICE.lock().unwrap_or_else(|e| e.into_inner()) = Some(notice);
                HAS_PENDING.store(true, Ordering::Release);
            } else {
                log::line(&format!(
                    "NativeQuit: up to date (v{CURRENT_VERSION}, latest v{latest})"
                ));
            }
        });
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
        .clone()
}

pub fn clear_pending() {
    HAS_PENDING.store(false, Ordering::Release);
    *PENDING_NOTICE.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

#[cfg(test)]
mod tests {
    use super::{extract_tag_from_location, is_newer, parse_semver, Semver, UpdateNotice};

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
        let notice = UpdateNotice {
            current: "0.1.0".into(),
            latest: "0.2.0".into(),
        };
        assert!(notice.hint_title().len() <= 255);
        assert!(notice.hint_body().len() <= 255);
    }
}
