//! Background GitHub release update check via Windows `WinHttp`.

use std::ffi::c_void;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Mutex, PoisonError};
use std::thread::JoinHandle;

#[link(name = "kernel32")]
extern "system" {
    fn CreateEventW(
        attrs: *const c_void,
        manual_reset: i32,
        initial_state: i32,
        name: *const u16,
    ) -> *mut c_void;
    fn OpenEventW(desired_access: u32, inherit_handle: i32, name: *const u16) -> *mut c_void;
    fn CloseHandle(handle: *mut c_void) -> i32;
    fn GetCurrentProcessId() -> u32;
    fn GetLastError() -> u32;
}

use windows_sys::Win32::Networking::WinHttp::{
    WinHttpCloseHandle, WinHttpConnect, WinHttpOpen, WinHttpOpenRequest, WinHttpQueryHeaders,
    WinHttpReadData, WinHttpReceiveResponse, WinHttpSendRequest, WinHttpSetOption,
    WinHttpSetTimeouts, WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, WINHTTP_ACCESS_TYPE_DEFAULT_PROXY,
    WINHTTP_DISABLE_REDIRECTS, WINHTTP_FLAG_SECURE, WINHTTP_OPTION_DISABLE_FEATURE,
    WINHTTP_QUERY_FLAG_NUMBER, WINHTTP_QUERY_LOCATION, WINHTTP_QUERY_STATUS_CODE,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;

use crate::log;

const REPO_HOST: &str = "github.com";
const LATEST_RELEASE_PATH: &str = "/0xAuro/NativeQuit/releases/latest";
const RAW_HOST: &str = "raw.githubusercontent.com";
const VISE_COMPAT_PATH: &str = "/0xAuro/NativeQuit/main/vise-compat.json";
const MAX_COMPAT_BYTES: usize = 4096;
pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");

/// Compiled-in fallback minimum VISE version (overridden live by `vise-compat.json` when online).
pub const MIN_VISE_VERSION: &str = "1.1.0";
/// Compiled-in fallback recommended VISE version (overridden live by `vise-compat.json` when online).
pub const RECOMMENDED_VISE_VERSION: &str = "1.3.0";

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
    FeatureAlert {
        title: String,
        line1: String,
        line2: String,
    },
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
            UpdateNotice::FeatureAlert { title, .. } => title.clone(),
        }
    }

    pub fn toast_accent(&self) -> (f32, f32, f32) {
        match self {
            UpdateNotice::ModUpdate { .. } => (0.55, 0.36, 0.96),
            UpdateNotice::OutdatedVise { required: true, .. } => (0.96, 0.42, 0.24),
            UpdateNotice::OutdatedVise {
                required: false, ..
            } => (0.96, 0.68, 0.22),
            UpdateNotice::FeatureAlert { .. } => (0.22, 0.78, 0.88),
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
            UpdateNotice::FeatureAlert { line1, line2, .. } => (line1.clone(), line2.clone()),
        }
    }

    fn hint_body_for(&self, lang: crate::lang::Lang) -> String {
        let texts = crate::lang::table(lang);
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
            UpdateNotice::FeatureAlert { line1, line2, .. } => lang.join_sentences(line1, line2),
        };
        crate::lang::clamp_bytes(&body, 255)
    }

    pub fn hint_body(&self) -> String {
        self.hint_body_for(crate::lang::current())
    }
}

static CHECK_STARTED: AtomicBool = AtomicBool::new(false);
static HAS_PENDING_MOD: AtomicBool = AtomicBool::new(false);
static PENDING_MOD: Mutex<Option<UpdateNotice>> = Mutex::new(None);
static HAS_PENDING_VISE: AtomicBool = AtomicBool::new(false);
static PENDING_VISE: Mutex<Option<UpdateNotice>> = Mutex::new(None);
static MOD_WORKER: Mutex<Option<JoinHandle<()>>> = Mutex::new(None);
static VISE_WORKER: Mutex<Option<JoinHandle<()>>> = Mutex::new(None);
static REQ_HANDLE: AtomicUsize = AtomicUsize::new(0);
static CLAIM_HANDLE: AtomicUsize = AtomicUsize::new(0);

struct HttpCancelToken {
    aborted: AtomicBool,
}

impl HttpCancelToken {
    const fn new() -> Self {
        Self {
            aborted: AtomicBool::new(false),
        }
    }

    fn reset(&self) {
        self.aborted.store(false, Ordering::Release);
    }

    fn is_aborted(&self) -> bool {
        self.aborted.load(Ordering::Acquire)
    }

    fn cancel(&self) {
        // Never close a synchronous WinHTTP handle from another thread while the worker may be
        // entering or inside a WinHTTP API call (handles are process-global heap pointers shared
        // with the title). Workers check `is_aborted()` between steps with short timeouts and
        // close their own RAII `WinHttpHandle`s exclusively on their owning thread.
        self.aborted.store(true, Ordering::Release);
    }
}

static MOD_CANCEL: HttpCancelToken = HttpCancelToken::new();
static VISE_CANCEL: HttpCancelToken = HttpCancelToken::new();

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
    let trimmed = location.trim();
    let after = trimmed
        .strip_prefix("https://github.com/0xAuro/NativeQuit/releases/tag/")
        .or_else(|| trimmed.strip_prefix("/0xAuro/NativeQuit/releases/tag/"))?;
    let tag = after.split(['?', '#', '/']).next()?.trim();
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
            // SAFETY: `self.0` is an exclusively owned WinHTTP handle.
            unsafe {
                WinHttpCloseHandle(self.0);
            }
        }
    }
}

fn open_winhttp_session(agent: &[u16]) -> WinHttpHandle {
    // SAFETY: `agent` is NUL-terminated UTF-16 and the returned session is owned by `WinHttpHandle`.
    let handle = unsafe {
        let h = WinHttpOpen(
            agent.as_ptr(),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            std::ptr::null(),
            std::ptr::null(),
            0,
        );
        if h.is_null() {
            WinHttpOpen(
                agent.as_ptr(),
                WINHTTP_ACCESS_TYPE_DEFAULT_PROXY,
                std::ptr::null(),
                std::ptr::null(),
                0,
            )
        } else {
            h
        }
    };
    WinHttpHandle(handle)
}

fn fetch_latest_version() -> Option<String> {
    if MOD_CANCEL.is_aborted() {
        return None;
    }
    let agent = to_wide_null(&format!("NativeQuit/{CURRENT_VERSION}"));
    let session = open_winhttp_session(&agent);
    if session.0.is_null() || MOD_CANCEL.is_aborted() {
        return None;
    }
    let host = to_wide_null(REPO_HOST);
    // SAFETY: `session.0` is a valid WinHTTP session handle and `host` is NUL-terminated UTF-16.
    let conn = WinHttpHandle(unsafe {
        WinHttpSetTimeouts(session.0, 2_000, 2_000, 2_000, 2_000);
        WinHttpConnect(session.0, host.as_ptr(), 443, 0)
    });
    if conn.0.is_null() || MOD_CANCEL.is_aborted() {
        return None;
    }

    let method = to_wide_null("HEAD");
    let path = to_wide_null(LATEST_RELEASE_PATH);
    // SAFETY: `conn.0` is valid and `method`/`path` are NUL-terminated UTF-16 strings.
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
    if req.0.is_null() || MOD_CANCEL.is_aborted() {
        return None;
    }

    let disable_redirects = WINHTTP_DISABLE_REDIRECTS;
    let mut status_code: u32 = 0;
    let mut status_len = size_of::<u32>() as u32;
    let mut byte_len: u32 = 0;
    // SAFETY: `req.0` is exclusively owned by this thread; stack variables match passed sizes.
    let sent = unsafe {
        WinHttpSetOption(
            req.0,
            WINHTTP_OPTION_DISABLE_FEATURE,
            (&raw const disable_redirects).cast::<c_void>(),
            size_of::<u32>() as u32,
        );
        if WinHttpSendRequest(req.0, std::ptr::null(), 0, std::ptr::null(), 0, 0, 0) != 0
            && !MOD_CANCEL.is_aborted()
            && WinHttpReceiveResponse(req.0, std::ptr::null_mut()) != 0
            && WinHttpQueryHeaders(
                req.0,
                WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
                std::ptr::null(),
                (&raw mut status_code).cast::<c_void>(),
                &raw mut status_len,
                std::ptr::null_mut(),
            ) != 0
            && matches!(status_code, 301..=308)
        {
            WinHttpQueryHeaders(
                req.0,
                WINHTTP_QUERY_LOCATION,
                std::ptr::null(),
                std::ptr::null_mut(),
                &raw mut byte_len,
                std::ptr::null_mut(),
            );
            true
        } else {
            false
        }
    };
    if !sent || MOD_CANCEL.is_aborted() || byte_len == 0 || byte_len > 4096 {
        return None;
    }

    let mut buf = vec![0u16; (byte_len as usize).div_ceil(2)];
    // SAFETY: `buf` is allocated to at least `byte_len` bytes for `WinHttpQueryHeaders`.
    let ok = unsafe {
        WinHttpQueryHeaders(
            req.0,
            WINHTTP_QUERY_LOCATION,
            std::ptr::null(),
            buf.as_mut_ptr().cast::<c_void>(),
            &raw mut byte_len,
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
    MOD_CANCEL.reset();
    let prev = MOD_WORKER
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .take();
    if let Some(h) = prev {
        let _ = h.join();
    }
    let spawned = std::thread::Builder::new()
        .name("nq-update-check".into())
        .spawn(|| {
            if MOD_CANCEL.aborted.load(Ordering::Acquire) {
                return;
            }
            let Some(latest) = fetch_latest_version() else {
                if !MOD_CANCEL.aborted.load(Ordering::Acquire) {
                    log::line("NativeQuit: update check skipped (offline or unavailable)");
                }
                return;
            };
            if MOD_CANCEL.aborted.load(Ordering::Acquire) {
                return;
            }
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
        })
        .ok();
    *MOD_WORKER.lock().unwrap_or_else(PoisonError::into_inner) = spawned;
}

fn set_pending_mod(notice: UpdateNotice) {
    *PENDING_MOD.lock().unwrap_or_else(PoisonError::into_inner) = Some(notice);
    HAS_PENDING_MOD.store(true, Ordering::Release);
}

fn set_pending_vise(notice: UpdateNotice) {
    *PENDING_VISE.lock().unwrap_or_else(PoisonError::into_inner) = Some(notice);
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
        let mut out = Vec::new();
        while *idx < bytes.len() {
            let b = bytes[*idx];
            *idx += 1;
            if b == b'\\' {
                if *idx >= bytes.len() {
                    return None;
                }
                let esc = bytes[*idx];
                *idx += 1;
                match esc {
                    b'"' | b'\\' | b'/' => out.push(esc),
                    b'b' => out.push(0x08),
                    b'f' => out.push(0x0C),
                    b'n' => out.push(b'\n'),
                    b'r' => out.push(b'\r'),
                    b't' => out.push(b'\t'),
                    other => out.push(other),
                }
            } else if b == b'"' {
                return String::from_utf8(out).ok();
            } else {
                out.push(b);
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

fn push_unique_manifest(out: &mut Vec<PathBuf>, dir: &Path) {
    let candidate = dir.join("vise-bundle.json");
    if !out.contains(&candidate) {
        out.push(candidate);
    }
}

pub(crate) fn loaded_vise_core_dir() -> Option<PathBuf> {
    let name = to_wide_null("vise_core.dll");
    // SAFETY: `name` is NUL-terminated UTF-16 and `GetModuleHandleW` does not increment refcounts.
    let h = unsafe { GetModuleHandleW(name.as_ptr()) };
    if h.is_null() {
        return None;
    }
    crate::module_path_from_handle(h as usize).and_then(|p| p.parent().map(Path::to_path_buf))
}

fn vise_manifest_candidates(
    plugin_dir: Option<&Path>,
    runner_root: Option<&Path>,
    exe_path: Option<&Path>,
) -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Some(root) = runner_root {
        if !root.as_os_str().is_empty() {
            push_unique_manifest(&mut out, root);
        }
    }
    if let Some(dir) = plugin_dir {
        for anc in dir.ancestors().take(4) {
            push_unique_manifest(&mut out, anc);
        }
    }
    if let Some(core_dir) = loaded_vise_core_dir() {
        push_unique_manifest(&mut out, &core_dir);
    }
    if let Some(parent) = exe_path.and_then(Path::parent) {
        push_unique_manifest(&mut out, parent);
    }
    out
}

fn resolve_installed_vise_version(
    plugin_dir: Option<&Path>,
    host_info: Option<&crate::vise::HostInfoSnapshot>,
) -> Option<String> {
    if let Some(ver) = host_info
        .and_then(|info| info.version.as_deref())
        .filter(|v| parse_semver(v).is_some())
    {
        return Some(ver.to_string());
    }
    let runner_root = host_info.and_then(|info| info.runner_root.as_deref());
    let exe = std::env::current_exe().ok();
    let Some((path, json)) = vise_manifest_candidates(plugin_dir, runner_root, exe.as_deref())
        .into_iter()
        .find_map(|p| {
            crate::read_bounded_utf8(&p, crate::MAX_CONFIG_FILE_BYTES)
                .ok()
                .map(|text| (p, text))
        })
    else {
        log::line("NativeQuit: vise-bundle.json not found; skipping VISE version check");
        return None;
    };
    let installed = extract_json_string(&json, "version");
    if installed.is_none() {
        log::line(&format!(
            "NativeQuit: could not read version from {}",
            path.display()
        ));
    }
    installed
}

const VISE_REQ_EVENTS: &[(&str, &str)] = &[
    ("NFP", "NativeFirstPerson"),
    ("NQ", "NativeQuit"),
    ("NT", "NativeTransmission"),
];

fn register_vise_requester(short_id: &str) {
    if REQ_HANDLE.load(Ordering::Acquire) != 0 {
        return;
    }

    // SAFETY: `GetCurrentProcessId` takes no pointers and is always safe to call.
    let pid = unsafe { GetCurrentProcessId() };
    let name = to_wide_null(&format!("Local\\0xAuro_VISE_Req_{short_id}_{pid}"));
    // SAFETY: valid NUL-terminated UTF-16 name; closed on plugin shutdown (or immediately on race).
    let handle = unsafe { CreateEventW(std::ptr::null(), 1, 0, name.as_ptr()) };
    if !handle.is_null()
        && REQ_HANDLE
            .compare_exchange(0, handle as usize, Ordering::AcqRel, Ordering::Acquire)
            .is_err()
    {
        // SAFETY: `handle` was just created and lost the CAS race, so we own it exclusively.
        unsafe {
            CloseHandle(handle);
        }
    }
}

pub fn vise_requesters_line() -> String {
    const SYNCHRONIZE: u32 = 0x0010_0000;
    // SAFETY: `GetCurrentProcessId` takes no pointers and is always safe to call.
    let pid = unsafe { GetCurrentProcessId() };
    let mut names = Vec::new();
    for &(short_id, label) in VISE_REQ_EVENTS {
        let name = to_wide_null(&format!("Local\\0xAuro_VISE_Req_{short_id}_{pid}"));
        // SAFETY: `name` is NUL-terminated UTF-16 and any non-null handle is closed immediately.
        let found = unsafe {
            let h = OpenEventW(SYNCHRONIZE, 0, name.as_ptr());
            if h.is_null() {
                false
            } else {
                CloseHandle(h);
                true
            }
        };
        if found {
            names.push(label);
        }
    }
    if names.is_empty() {
        names.push("NativeQuit");
    }
    crate::lang::current().format_requesters(&names)
}

fn claim_vise_warning_once() -> bool {
    const ERROR_ALREADY_EXISTS: u32 = 183;
    if CLAIM_HANDLE.load(Ordering::Acquire) != 0 {
        return true;
    }

    // SAFETY: `GetCurrentProcessId` takes no pointers and is always safe to call.
    let pid = unsafe { GetCurrentProcessId() };
    let name = to_wide_null(&format!("Local\\0xAuro_VISE_Outdated_Warned_{pid}"));
    // SAFETY: valid NUL-terminated UTF-16 name; `GetLastError` immediately inspects the result and
    // duplicate handles are closed before returning.
    let (handle, already) = unsafe {
        let h = CreateEventW(std::ptr::null(), 1, 0, name.as_ptr());
        let already = !h.is_null() && GetLastError() == ERROR_ALREADY_EXISTS;
        (h, already)
    };
    if handle.is_null() {
        return true;
    }
    if already {
        // SAFETY: `handle` is a duplicate handle owned by this call.
        unsafe { CloseHandle(handle) };
        return false;
    }
    if CLAIM_HANDLE
        .compare_exchange(0, handle as usize, Ordering::AcqRel, Ordering::Acquire)
        .is_err()
    {
        // SAFETY: `handle` lost the CAS race and is owned exclusively here.
        unsafe {
            CloseHandle(handle);
        }
    }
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
    if VISE_CANCEL.is_aborted() {
        return None;
    }
    let agent = to_wide_null(&format!("NativeQuit/{CURRENT_VERSION}"));
    let session = open_winhttp_session(&agent);
    if session.0.is_null() || VISE_CANCEL.is_aborted() {
        return None;
    }
    let host = to_wide_null(RAW_HOST);
    // SAFETY: `session.0` is a valid WinHTTP session handle and `host` is NUL-terminated UTF-16.
    let conn = WinHttpHandle(unsafe {
        WinHttpSetTimeouts(session.0, 2_000, 2_000, 2_000, 2_000);
        WinHttpConnect(session.0, host.as_ptr(), 443, 0)
    });
    if conn.0.is_null() || VISE_CANCEL.is_aborted() {
        return None;
    }

    let method = to_wide_null("GET");
    let path = to_wide_null(VISE_COMPAT_PATH);
    // SAFETY: `conn.0` is valid and `method`/`path` are NUL-terminated UTF-16 strings.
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
    if req.0.is_null() || VISE_CANCEL.is_aborted() {
        return None;
    }

    let disable_redirects = WINHTTP_DISABLE_REDIRECTS;
    let mut status_code: u32 = 0;
    let mut status_len = size_of::<u32>() as u32;
    // SAFETY: `req.0` is exclusively owned by this thread and `status_code` is a valid output slot.
    let ok_200 = unsafe {
        WinHttpSetOption(
            req.0,
            WINHTTP_OPTION_DISABLE_FEATURE,
            (&raw const disable_redirects).cast::<c_void>(),
            size_of::<u32>() as u32,
        );
        WinHttpSendRequest(req.0, std::ptr::null(), 0, std::ptr::null(), 0, 0, 0) != 0
            && !VISE_CANCEL.is_aborted()
            && WinHttpReceiveResponse(req.0, std::ptr::null_mut()) != 0
            && WinHttpQueryHeaders(
                req.0,
                WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
                std::ptr::null(),
                (&raw mut status_code).cast::<c_void>(),
                &raw mut status_len,
                std::ptr::null_mut(),
            ) != 0
            && status_code == 200
    };
    if !ok_200 || VISE_CANCEL.is_aborted() {
        return None;
    }

    let mut body = Vec::new();
    let mut chunk = [0u8; 1024];
    while body.len() < MAX_COMPAT_BYTES {
        if VISE_CANCEL.is_aborted() {
            return None;
        }
        let to_read = chunk.len().min(MAX_COMPAT_BYTES - body.len()) as u32;
        let mut read = 0u32;
        // SAFETY: `chunk` has capacity `>= to_read` bytes and `req.0` is open for reading.
        let ok = unsafe {
            WinHttpReadData(
                req.0,
                chunk.as_mut_ptr().cast::<c_void>(),
                to_read,
                &raw mut read,
            )
        };
        if ok == 0 || read == 0 {
            break;
        }
        body.extend_from_slice(&chunk[..read as usize]);
    }
    let text = std::str::from_utf8(&body).ok()?;
    Some(parse_vise_compat_json(text))
}

/// Checks the installed VISE version (preferring ABI 1.12 `host_info`, falling back to
/// `vise-bundle.json`) against remote `vise-compat.json` (with compiled-in fallback when offline)
/// and queues a warning if outdated.
pub fn check_vise_version(plugin_dir: Option<&Path>) {
    if !crate::config::warn_outdated_vise_enabled() {
        log::line("NativeQuit: VISE version warning disabled (warn_outdated_vise = false)");
        return;
    }
    let host_info = crate::host_info_snapshot();
    let Some(installed) = resolve_installed_vise_version(plugin_dir, host_info.as_ref()) else {
        return;
    };

    VISE_CANCEL.reset();
    let prev = VISE_WORKER
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .take();
    if let Some(h) = prev {
        let _ = h.join();
    }
    let spawned = std::thread::Builder::new()
        .name("nq-vise-compat".into())
        .spawn(move || {
            if VISE_CANCEL.aborted.load(Ordering::Acquire) {
                return;
            }
            let (min_ver, rec_ver, source) = match fetch_remote_vise_compat() {
                Some((min_v, rec_v)) => (min_v, rec_v, "remote"),
                None if VISE_CANCEL.aborted.load(Ordering::Acquire) => return,
                None => (
                    MIN_VISE_VERSION.to_string(),
                    RECOMMENDED_VISE_VERSION.to_string(),
                    "fallback",
                ),
            };
            if VISE_CANCEL.aborted.load(Ordering::Acquire) {
                return;
            }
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
        })
        .ok();
    *VISE_WORKER.lock().unwrap_or_else(PoisonError::into_inner) = spawned;
}

/// Cancels any in-flight `WinHTTP` requests, optionally joins worker threads (on non-quitting
/// plugin unloads / hot-reloads before `FreeLibrary`), and closes kernel event handles.
pub fn shutdown(join_workers: bool) {
    MOD_CANCEL.cancel();
    VISE_CANCEL.cancel();
    if join_workers {
        let mod_h = MOD_WORKER
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        if let Some(h) = mod_h {
            let _ = h.join();
        }
        let vise_h = VISE_WORKER
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        if let Some(h) = vise_h {
            let _ = h.join();
        }
    }
    let req = REQ_HANDLE.swap(0, Ordering::AcqRel);
    if req != 0 {
        // SAFETY: `req` is an event handle created by `register_vise_requester` and taken via swap.
        unsafe {
            CloseHandle(req as *mut c_void);
        }
    }
    let claim = CLAIM_HANDLE.swap(0, Ordering::AcqRel);
    if claim != 0 {
        // SAFETY: `claim` is an event handle created by `claim_vise_warning_once` and taken via swap.
        unsafe {
            CloseHandle(claim as *mut c_void);
        }
    }
    clear_pending_mod();
    clear_pending_vise();
    CHECK_STARTED.store(false, Ordering::Release);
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
        .unwrap_or_else(PoisonError::into_inner)
        .clone()
}

pub fn clear_pending_mod() {
    *PENDING_MOD.lock().unwrap_or_else(PoisonError::into_inner) = None;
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
        .unwrap_or_else(PoisonError::into_inner)
        .clone()
}

pub fn clear_pending_vise() {
    *PENDING_VISE.lock().unwrap_or_else(PoisonError::into_inner) = None;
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
        let utf8_json =
            r#"{ "author": "Ümlaut / 日本語", "notes": "line1\n\"quoted\"", "version": "0.9.8" }"#;
        assert_eq!(
            extract_json_string(utf8_json, "author").as_deref(),
            Some("Ümlaut / 日本語")
        );
        assert_eq!(
            extract_json_string(utf8_json, "notes").as_deref(),
            Some("line1\n\"quoted\"")
        );
        assert_eq!(
            extract_json_string(utf8_json, "version").as_deref(),
            Some("0.9.8")
        );
        let token = super::HttpCancelToken::new();
        token.cancel();
        assert!(token.is_aborted());
        token.reset();
        assert!(!token.is_aborted());
        assert_eq!(
            extract_tag_from_location("https://github.com/0xAuro/NativeQuit/releases/tag/v0.4.6")
                .as_deref(),
            Some("0.4.6")
        );
        assert_eq!(
            extract_tag_from_location("https://evil.example/releases/tag/v9.9.9"),
            None
        );

        super::set_pending_mod(UpdateNotice::ModUpdate {
            current: "0.4.2".into(),
            latest: "0.4.3".into(),
        });
        assert!(super::has_pending());
        assert!(super::peek_pending().is_some());
        super::shutdown(false);
        assert!(!super::has_pending());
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

    #[test]
    fn feature_alert_hint_body_avoids_double_periods_and_uses_locale_punctuation() {
        use crate::lang::Lang;

        let en = UpdateNotice::FeatureAlert {
            title: "New in NativeQuit".into(),
            line1: "Randomized exit backgrounds are now live.".into(),
            line2: "You can disable it at any time in VISE Plugins -> Native Quit.".into(),
        };
        assert_eq!(
            en.hint_body_for(Lang::En),
            "Randomized exit backgrounds are now live. You can disable it at any time in VISE Plugins -> Native Quit."
        );

        let zh = UpdateNotice::FeatureAlert {
            title: "NativeQuit 新功能".into(),
            line1: "退出界面随机背景现已启用。".into(),
            line2: "可随时在 VISE Plugins -> Native Quit 中关闭。".into(),
        };
        assert_eq!(
            zh.hint_body_for(Lang::Zh),
            "退出界面随机背景现已启用。可随时在 VISE Plugins -> Native Quit 中关闭。"
        );

        let zh_tw = UpdateNotice::FeatureAlert {
            title: "NativeQuit 新功能".into(),
            line1: "「儲存並結束」現已預設開啟".into(),
            line2: "可隨時在 VISE Plugins -> Native Quit 中關閉。".into(),
        };
        assert_eq!(
            zh_tw.hint_body_for(Lang::ZhTw),
            "「儲存並結束」現已預設開啟。可隨時在 VISE Plugins -> Native Quit 中關閉。"
        );

        let ja = UpdateNotice::FeatureAlert {
            title: "NativeQuit の新機能".into(),
            line1: "終了画面のランダム背景が利用可能になりました。".into(),
            line2: "VISE Plugins -> Native Quit からいつでもオフにできます。".into(),
        };
        assert_eq!(
            ja.hint_body_for(Lang::Ja),
            "終了画面のランダム背景が利用可能になりました。VISE Plugins -> Native Quit からいつでもオフにできます。"
        );

        assert!(super::vise_requesters_line().contains("NativeQuit"));
    }

    #[test]
    fn vise_manifest_candidates_walk_four_ancestors_for_packages_and_hook_layouts() {
        let pkg_plugins = std::path::Path::new(r"X:\Host\packages\game-pkg\plugins");
        let runner_root = std::path::Path::new(r"X:\RunnerRoot");
        let exe = std::path::Path::new(r"X:\Host\bin\runner.exe");
        let cands =
            super::vise_manifest_candidates(Some(pkg_plugins), Some(runner_root), Some(exe));
        assert_eq!(
            cands[0],
            std::path::PathBuf::from(r"X:\RunnerRoot\vise-bundle.json")
        );
        assert!(cands.contains(&std::path::PathBuf::from(
            r"X:\Host\packages\game-pkg\plugins\vise-bundle.json"
        )));
        assert!(cands.contains(&std::path::PathBuf::from(
            r"X:\Host\packages\game-pkg\vise-bundle.json"
        )));
        assert!(cands.contains(&std::path::PathBuf::from(
            r"X:\Host\packages\vise-bundle.json"
        )));
        assert!(cands.contains(&std::path::PathBuf::from(r"X:\Host\vise-bundle.json")));
        assert!(cands.contains(&std::path::PathBuf::from(r"X:\Host\bin\vise-bundle.json")));

        let hook_plugins = std::path::Path::new(r"X:\Host\VISE-Hook\plugins");
        let hook_cands = super::vise_manifest_candidates(Some(hook_plugins), None, None);
        assert!(hook_cands.contains(&std::path::PathBuf::from(
            r"X:\Host\VISE-Hook\vise-bundle.json"
        )));
        assert!(hook_cands.contains(&std::path::PathBuf::from(r"X:\Host\vise-bundle.json")));

        let snap = crate::vise::HostInfoSnapshot {
            version: Some("1.3.0".to_string()),
            runner_root: None,
            game_dir: None,
        };
        assert_eq!(
            super::resolve_installed_vise_version(None, Some(&snap)).as_deref(),
            Some("1.3.0")
        );
    }
}
