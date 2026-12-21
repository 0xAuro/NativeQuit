//! Background GitHub release update check via Windows `WinHttp`.

use std::ffi::c_void;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

use windows_sys::Win32::Networking::WinHttp::{
    WinHttpCloseHandle, WinHttpConnect, WinHttpOpen, WinHttpOpenRequest, WinHttpQueryHeaders,
    WinHttpReadData, WinHttpReceiveResponse, WinHttpSendRequest, WinHttpSetOption,
    WinHttpSetTimeouts, WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, WINHTTP_DISABLE_REDIRECTS,
    WINHTTP_FLAG_SECURE, WINHTTP_OPTION_DISABLE_FEATURE, WINHTTP_QUERY_FLAG_NUMBER,
    WINHTTP_QUERY_LOCATION, WINHTTP_QUERY_STATUS_CODE,
};

use crate::log;

const REPO_HOST: &str = "github.com";
const LATEST_RELEASE_PATH: &str = "/0xAuro/NativeQuit/releases/latest";
const RAW_HOST: &str = "raw.githubusercontent.com";
const VISE_COMPAT_PATH: &str = "/0xAuro/NativeQuit/main/vise-compat.json";
const MAX_COMPAT_BYTES: usize = 4096;
pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");

/// Compiled-in fallback minimum VISE version (overridden live by `vise-compat.json` when online).
pub const MIN_VISE_VERSION: &str = "0.9.1";
/// Compiled-in fallback recommended VISE version (overridden live by `vise-compat.json` when online).
pub const RECOMMENDED_VISE_VERSION: &str = "0.9.5";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UpdateNotice {
    ModUpdate {
        current: String,
        latest: String,
    },
    OutdatedVise {
        installed: String,
        target: String,
        required: bool,
    },
    FeatureSaveBeforeQuit,
}

impl UpdateNotice {
    pub fn hint_title(&self) -> String {
        let texts = crate::lang::strings();
        match self {
            UpdateNotice::ModUpdate { .. } => texts.mod_update_title.to_string(),
            UpdateNotice::OutdatedVise { required: true, .. } => {
                texts.vise_required_title.to_string()
            }
            UpdateNotice::OutdatedVise {
                required: false, ..
            } => texts.vise_recommended_title.to_string(),
            UpdateNotice::FeatureSaveBeforeQuit => texts.feature_alert_title.to_string(),
        }
    }

    pub fn toast_accent(&self) -> (f32, f32, f32) {
        match self {
            UpdateNotice::ModUpdate { .. } => (0.55, 0.36, 0.96),
            UpdateNotice::OutdatedVise { required: true, .. } => (0.96, 0.42, 0.24),
            UpdateNotice::OutdatedVise {
                required: false, ..
            } => (0.96, 0.68, 0.22),
            UpdateNotice::FeatureSaveBeforeQuit => (0.22, 0.78, 0.88),
        }
    }

    pub fn toast_lines(&self) -> (String, String) {
        let texts = crate::lang::strings();
        match self {
            UpdateNotice::ModUpdate { current, latest } => (
                crate::lang::fill(
                    texts.mod_line1,
                    &[("{latest}", latest), ("{current}", current)],
                ),
                texts.mod_line2.to_string(),
            ),
            UpdateNotice::OutdatedVise {
                installed,
                target,
                required: true,
            } => (
                crate::lang::fill(
                    texts.vise_min_line1,
                    &[("{installed}", installed), ("{target}", target)],
                ),
                texts.vise_min_line2.to_string(),
            ),
            UpdateNotice::OutdatedVise {
                installed,
                target,
                required: false,
            } => (
                crate::lang::fill(
                    texts.vise_rec_line1,
                    &[("{installed}", installed), ("{target}", target)],
                ),
                texts.vise_rec_line2.to_string(),
            ),
            UpdateNotice::FeatureSaveBeforeQuit => (
                texts.feature_save_line1.to_string(),
                texts.feature_save_line2.to_string(),
            ),
        }
    }

    pub fn hint_body(&self) -> String {
        let texts = crate::lang::strings();
        let body = match self {
            UpdateNotice::ModUpdate { current, latest } => crate::lang::fill(
                texts.mod_hint,
                &[("{latest}", latest), ("{current}", current)],
            ),
            UpdateNotice::OutdatedVise {
                installed,
                target,
                required: true,
            } => crate::lang::fill(
                texts.vise_min_hint,
                &[("{installed}", installed), ("{target}", target)],
            ),
            UpdateNotice::OutdatedVise {
                installed,
                target,
                required: false,
            } => crate::lang::fill(
                texts.vise_rec_hint,
                &[("{installed}", installed), ("{target}", target)],
            ),
            UpdateNotice::FeatureSaveBeforeQuit => format!(
                "{}. {}.",
                texts.feature_save_line1, texts.feature_save_line2
            ),
        };
        crate::lang::clamp_bytes(&body, 255)
    }
}

static CHECK_STARTED: AtomicBool = AtomicBool::new(false);
static HAS_PENDING_MOD: AtomicBool = AtomicBool::new(false);
static PENDING_MOD: Mutex<Option<UpdateNotice>> = Mutex::new(None);
static HAS_PENDING_VISE: AtomicBool = AtomicBool::new(false);
static PENDING_VISE: Mutex<Option<UpdateNotice>> = Mutex::new(None);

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
                set_pending_mod(notice);
            } else {
                log::line(&format!(
                    "NativeQuit: up to date (v{CURRENT_VERSION}, latest v{latest})"
                ));
            }
        });
}

fn set_pending_mod(notice: UpdateNotice) {
    *PENDING_MOD.lock().unwrap_or_else(|e| e.into_inner()) = Some(notice);
    HAS_PENDING_MOD.store(true, Ordering::Release);
}

fn set_pending_vise(notice: UpdateNotice) {
    *PENDING_VISE.lock().unwrap_or_else(|e| e.into_inner()) = Some(notice);
    HAS_PENDING_VISE.store(true, Ordering::Release);
}

/// Extracts a top-level (brace depth 1) string field from a JSON object without external dependencies.
fn extract_json_string(json: &str, key: &str) -> Option<String> {
    let bytes = json.as_bytes();
    let mut i = 0usize;
    let mut depth = 0i32;

    let skip_ws = |idx: &mut usize| {
        while *idx < bytes.len() && bytes[*idx].is_ascii_whitespace() {
            *idx += 1;
        }
    };
    let read_str = |idx: &mut usize| -> Option<String> {
        if *idx >= bytes.len() || bytes[*idx] != b'"' {
            return None;
        }
        *idx += 1;
        let mut out = String::new();
        while *idx < bytes.len() {
            let b = bytes[*idx];
            *idx += 1;
            if b == b'\\' {
                if *idx < bytes.len() {
                    out.push(bytes[*idx] as char);
                    *idx += 1;
                }
            } else if b == b'"' {
                return Some(out);
            } else {
                out.push(b as char);
            }
        }
        None
    };

    while i < bytes.len() {
        skip_ws(&mut i);
        if i >= bytes.len() {
            break;
        }
        match bytes[i] {
            b'{' => {
                depth += 1;
                i += 1;
            }
            b'}' => {
                depth -= 1;
                i += 1;
            }
            b'"' => {
                let s = read_str(&mut i)?;
                skip_ws(&mut i);
                if depth == 1 && i < bytes.len() && bytes[i] == b':' {
                    i += 1;
                    skip_ws(&mut i);
                    if s == key && i < bytes.len() && bytes[i] == b'"' {
                        return read_str(&mut i);
                    }
                }
            }
            _ => {
                i += 1;
            }
        }
    }
    None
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

const VISE_REQ_EVENTS: &[(&str, &str)] = &[("NFP", "NativeFirstPerson"), ("NQ", "NativeQuit")];

fn register_vise_requester(short_id: &str) {
    use std::sync::atomic::AtomicUsize;
    static REQ_HANDLE: AtomicUsize = AtomicUsize::new(0);

    #[link(name = "kernel32")]
    extern "system" {
        fn CreateEventW(
            attrs: *const c_void,
            manual_reset: i32,
            initial_state: i32,
            name: *const u16,
        ) -> *mut c_void;
        fn GetCurrentProcessId() -> u32;
    }

    let pid = unsafe { GetCurrentProcessId() };
    let name = to_wide_null(&format!("Local\\0xAuro_VISE_Req_{short_id}_{pid}"));
    // SAFETY: valid null-terminated UTF-16 name; kept open for process lifetime.
    let handle = unsafe { CreateEventW(std::ptr::null(), 1, 0, name.as_ptr()) };
    if !handle.is_null() {
        REQ_HANDLE.store(handle as usize, Ordering::Relaxed);
    }
}

pub fn vise_requesters_line() -> String {
    #[link(name = "kernel32")]
    extern "system" {
        fn OpenEventW(desired_access: u32, inherit_handle: i32, name: *const u16) -> *mut c_void;
        fn CloseHandle(handle: *mut c_void) -> i32;
        fn GetCurrentProcessId() -> u32;
    }
    const SYNCHRONIZE: u32 = 0x0010_0000;
    let pid = unsafe { GetCurrentProcessId() };
    let mut names = Vec::new();
    for &(short_id, label) in VISE_REQ_EVENTS {
        let name = to_wide_null(&format!("Local\\0xAuro_VISE_Req_{short_id}_{pid}"));
        let h = unsafe { OpenEventW(SYNCHRONIZE, 0, name.as_ptr()) };
        if !h.is_null() {
            unsafe { CloseHandle(h) };
            names.push(label);
        }
    }
    if names.is_empty() {
        names.push("NativeQuit");
    }
    format!(
        "{}: {}",
        crate::lang::strings().requested_by,
        names.join(", ")
    )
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
        fn CloseHandle(handle: *mut c_void) -> i32;
        fn GetCurrentProcessId() -> u32;
        fn GetLastError() -> u32;
    }

    let pid = unsafe { GetCurrentProcessId() };
    let name = to_wide_null(&format!("Local\\0xAuro_VISE_Outdated_Warned_{pid}"));
    // SAFETY: valid null-terminated UTF-16 name; winning handle stays open for process lifetime.
    let handle = unsafe { CreateEventW(std::ptr::null(), 1, 0, name.as_ptr()) };
    if handle.is_null() {
        return true;
    }
    let already = unsafe { GetLastError() } == ERROR_ALREADY_EXISTS;
    if already {
        unsafe { CloseHandle(handle) };
        return false;
    }
    CLAIM_HANDLE.store(handle as usize, Ordering::Relaxed);
    true
}

fn parse_vise_compat_json(json: &str) -> (String, String) {
    let min_ver = extract_json_string(json, "min_vise_version")
        .filter(|v| parse_semver(v).is_some())
        .unwrap_or_else(|| MIN_VISE_VERSION.to_string());
    let rec_ver = extract_json_string(json, "recommended_vise_version")
        .filter(|v| parse_semver(v).is_some())
        .unwrap_or_else(|| RECOMMENDED_VISE_VERSION.to_string());
    (min_ver, rec_ver)
}

fn evaluate_vise_compat(installed: &str, min_ver: &str, rec_ver: &str) -> Option<UpdateNotice> {
    if is_newer(installed, min_ver) {
        Some(UpdateNotice::OutdatedVise {
            installed: installed.to_string(),
            target: min_ver.to_string(),
            required: true,
        })
    } else if is_newer(installed, rec_ver) {
        Some(UpdateNotice::OutdatedVise {
            installed: installed.to_string(),
            target: rec_ver.to_string(),
            required: false,
        })
    } else {
        None
    }
}

fn fetch_remote_vise_compat() -> Option<(String, String)> {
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
        WinHttpSetTimeouts(session.0, 3_000, 3_000, 3_000, 3_000);
    }

    let host = to_wide_null(RAW_HOST);
    let conn = WinHttpHandle(unsafe { WinHttpConnect(session.0, host.as_ptr(), 443, 0) });
    if conn.0.is_null() {
        return None;
    }

    let method = to_wide_null("GET");
    let path = to_wide_null(VISE_COMPAT_PATH);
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

    if unsafe { WinHttpSendRequest(req.0, std::ptr::null(), 0, std::ptr::null(), 0, 0, 0) } == 0 {
        return None;
    }
    if unsafe { WinHttpReceiveResponse(req.0, std::ptr::null_mut()) } == 0 {
        return None;
    }

    let mut status_code: u32 = 0;
    let mut status_len = std::mem::size_of::<u32>() as u32;
    if unsafe {
        WinHttpQueryHeaders(
            req.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            std::ptr::null(),
            std::ptr::addr_of_mut!(status_code).cast::<c_void>(),
            &mut status_len,
            std::ptr::null_mut(),
        )
    } == 0
        || status_code != 200
    {
        return None;
    }

    let mut body = Vec::new();
    let mut chunk = [0u8; 1024];
    while body.len() < MAX_COMPAT_BYTES {
        let to_read = chunk.len().min(MAX_COMPAT_BYTES - body.len()) as u32;
        let mut read = 0u32;
        if unsafe {
            WinHttpReadData(
                req.0,
                chunk.as_mut_ptr().cast::<c_void>(),
                to_read,
                &mut read,
            )
        } == 0
            || read == 0
        {
            break;
        }
        body.extend_from_slice(&chunk[..read as usize]);
    }
    let text = std::str::from_utf8(&body).ok()?;
    Some(parse_vise_compat_json(text))
}

/// Checks the installed `vise-bundle.json` version against remote `vise-compat.json`
/// (with compiled-in fallback when offline) and queues a warning if outdated.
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

    let _ = std::thread::Builder::new()
        .name("nq-vise-compat".into())
        .spawn(move || {
            let (min_ver, rec_ver, source) = match fetch_remote_vise_compat() {
                Some((min_v, rec_v)) => (min_v, rec_v, "remote"),
                None => (
                    MIN_VISE_VERSION.to_string(),
                    RECOMMENDED_VISE_VERSION.to_string(),
                    "fallback",
                ),
            };
            if let Some(notice) = evaluate_vise_compat(&installed, &min_ver, &rec_ver) {
                register_vise_requester("NQ");
                if claim_vise_warning_once() {
                    log::line(&format!(
                        "NativeQuit: VISE v{installed} triggered {source} pin (min v{min_ver}, rec v{rec_ver})"
                    ));
                    set_pending_vise(notice);
                } else {
                    log::line(&format!(
                        "NativeQuit: VISE v{installed} triggered {source} pin (warning already claimed by another 0xAuro plugin)"
                    ));
                }
            } else {
                log::line(&format!(
                    "NativeQuit: installed VISE v{installed} meets {source} pins (min v{min_ver}, rec v{rec_ver})"
                ));
            }
        });
}

pub fn has_pending_mod() -> bool {
    HAS_PENDING_MOD.load(Ordering::Acquire)
}

pub fn peek_pending_mod() -> Option<UpdateNotice> {
    if !has_pending_mod() {
        return None;
    }
    PENDING_MOD
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone()
}

pub fn clear_pending_mod() {
    *PENDING_MOD.lock().unwrap_or_else(|e| e.into_inner()) = None;
    HAS_PENDING_MOD.store(false, Ordering::Release);
}

pub fn has_pending_vise() -> bool {
    HAS_PENDING_VISE.load(Ordering::Acquire)
}

pub fn peek_pending_vise() -> Option<UpdateNotice> {
    if !has_pending_vise() {
        return None;
    }
    PENDING_VISE
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone()
}

pub fn clear_pending_vise() {
    *PENDING_VISE.lock().unwrap_or_else(|e| e.into_inner()) = None;
    HAS_PENDING_VISE.store(false, Ordering::Release);
}

pub fn has_pending() -> bool {
    has_pending_vise() || has_pending_mod()
}

pub fn peek_pending() -> Option<UpdateNotice> {
    peek_pending_vise().or_else(peek_pending_mod)
}

pub fn clear_pending() {
    if has_pending_vise() {
        clear_pending_vise();
    } else {
        clear_pending_mod();
    }
}

#[cfg(test)]
mod tests {
    use super::{
        evaluate_vise_compat, extract_json_string, extract_tag_from_location, is_newer,
        parse_semver, parse_vise_compat_json, Semver, UpdateNotice, MIN_VISE_VERSION,
        RECOMMENDED_VISE_VERSION,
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
        let json = r#"{ "bundled_kerosene": { "version": "v0.12.1-alpha" }, "schema": "vise.bundle_manifest.v1", "version": "0.8.0", "abi": "1.1" }"#;
        assert_eq!(
            extract_json_string(json, "version").as_deref(),
            Some("0.8.0")
        );
        assert!(is_newer("0.8.0", "0.9.1"));
        assert!(!is_newer("0.8.0", "0.8.0"));
        assert!(!is_newer("0.9.0", "0.8.0"));
        let warn = UpdateNotice::OutdatedVise {
            installed: "0.7.1".into(),
            target: "0.8.0".into(),
            required: true,
        };
        assert_eq!(warn.hint_title(), "VISE Update Required");
        assert!(warn.hint_body().contains("warn_outdated_vise = false"));
        assert!(warn.hint_body().len() <= 255);

        let rec = UpdateNotice::OutdatedVise {
            installed: "0.9.1".into(),
            target: "0.9.2".into(),
            required: false,
        };
        assert_eq!(rec.hint_title(), "VISE Update Recommended");
        assert!(rec.hint_body().len() <= 255);
    }

    #[test]
    fn parses_and_evaluates_remote_vise_compat_pins() {
        let (min_v, rec_v) = parse_vise_compat_json(
            r#"{ "min_vise_version": "0.9.1", "recommended_vise_version": "0.9.2" }"#,
        );
        assert_eq!(min_v, "0.9.1");
        assert_eq!(rec_v, "0.9.2");

        let (min_f, rec_f) = parse_vise_compat_json(r#"{ "min_vise_version": "bad" }"#);
        assert_eq!(min_f, MIN_VISE_VERSION);
        assert_eq!(rec_f, RECOMMENDED_VISE_VERSION);

        assert_eq!(
            evaluate_vise_compat("0.9.0", "0.9.1", "0.9.2"),
            Some(UpdateNotice::OutdatedVise {
                installed: "0.9.0".into(),
                target: "0.9.1".into(),
                required: true,
            })
        );
        assert_eq!(
            evaluate_vise_compat("0.9.1", "0.9.1", "0.9.2"),
            Some(UpdateNotice::OutdatedVise {
                installed: "0.9.1".into(),
                target: "0.9.2".into(),
                required: false,
            })
        );
        assert_eq!(evaluate_vise_compat("0.9.2", "0.9.1", "0.9.2"), None);
    }
}
