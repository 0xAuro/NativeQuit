//! Full-screen quit alert via VISE's `vise_gameui_api_v1` page surface (zero hardcoded RVAs).
//!
//! Uses VISE v1.1.0+'s `page_show` / `page_update_buttons` (with `0..=5` buttons, including
//! buttonless backdrop/status alerts) and thread-safe `page_poll` / `page_close`. On older VISE
//! builds (`< v1.1.0`) where `button_count == 0` returns `VISE_ERR_INVALID_ARG`, buttonless
//! calls cleanly return `false` so the caller falls back to the drawn panel or buttoned alert.

use std::ffi::{c_char, c_void, CString};
use std::sync::atomic::{AtomicU32, AtomicU64, AtomicU8, AtomicUsize, Ordering};

use windows_sys::Win32::System::LibraryLoader::{
    GetModuleHandleA, GetModuleHandleExW, GetProcAddress, GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS,
    GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
};
use windows_sys::Win32::System::Threading::GetCurrentThreadId;

use crate::lang::Strings;
use crate::log;

const STATUS_OK: i32 = 0;
const STATUS_NOT_FOUND: i32 = 6;
const STATUS_UNAVAILABLE: i32 = 7;

const SLOT_A: i32 = 1;
const SLOT_B: i32 = 2;
const SLOT_X: i32 = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AlertChoice {
    SaveAndQuit,
    /// Player chose Quit Without Saving on the 3-button screen; confirm on a 2-button alert.
    ConfirmUnsaved,
    /// Player declined the 2-button Quit Without Saving confirmation; return to the 3-button screen.
    BackToThree,
    /// Confirmed Quit Without Saving (either from the 2-button confirmation or `save_before_quit = false`).
    QuitWithoutSaving,
    Cancel,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
enum AlertPhase {
    None = 0,
    /// Three-button screen: A = Save and quit, B = Cancel, X = Quit without saving.
    AskingThree = 1,
    /// Direct two-button screen (`save_before_quit = false`):
    /// A = Yes (quit without saving), B = No (cancel back to Pause Menu).
    AskingUnsaved = 2,
    /// Answered (saving, fading out, or buttonless backdrop owned by overlay); ignores slot polls.
    Answered = 3,
    /// Two-button confirmation after pressing X on the 3-button screen (no-overlay fallback):
    /// A = Yes (quit without saving), B = No (return to 3-button screen).
    AskingUnsavedConfirm = 4,
}

impl AlertPhase {
    const fn from_u8(v: u8) -> Self {
        match v {
            1 => Self::AskingThree,
            2 => Self::AskingUnsaved,
            3 => Self::Answered,
            4 => Self::AskingUnsavedConfirm,
            _ => Self::None,
        }
    }
}

const HUD_TLS_UNKNOWN: u8 = 0;
const HUD_TLS_YES: u8 = 1;
const HUD_TLS_NO: u8 = 2;

static HOST_MODULE: AtomicUsize = AtomicUsize::new(0);
/// The active VISE page handle, or 0.
static ALERT: AtomicU64 = AtomicU64::new(0);
/// Current phase of `ALERT`.
static ALERT_PHASE: AtomicU8 = AtomicU8::new(AlertPhase::None as u8);
/// When `request_close` was called, or 0.
static CLOSE_REQUESTED_MS: AtomicU64 = AtomicU64::new(0);
/// How long the overlay leaves a requested close to the script thread, which is stopped while
/// the game is paused.
const CLOSE_ON_OVERLAY_AFTER_MS: u64 = 500;
static ALERT_BACKGROUND: AtomicU8 = AtomicU8::new(0);
/// Whether the `on_hud` thread has valid title TLS (probed per OS thread via `notice_cancel`).
static HUD_TITLE_TLS: AtomicU8 = AtomicU8::new(HUD_TLS_UNKNOWN);
/// OS thread ID for which `HUD_TITLE_TLS` was last probed (re-probed if the HUD thread changes).
static HUD_TITLE_TLS_TID: AtomicU32 = AtomicU32::new(0);

// Verified byte offsets in VISE `vise_gameui_api_v1` (v1.0.x / v1.1.0, `VISE_GAMEUI_API_VERSION = 1`).
const GAMEUI_EXPECTED_VERSION: u32 = 1;
const GAMEUI_VERSION_OFFSET: usize = 4;
const GAMEUI_AVAILABLE_OFFSET: usize = 8;
const GAMEUI_CTX_OFFSET: usize = 16;
const GAMEUI_NOTICE_CANCEL_OFFSET: usize = 40;
const GAMEUI_PAGE_SHOW_OFFSET: usize = 112;
const GAMEUI_PAGE_CLOSE_OFFSET: usize = 120;
const GAMEUI_PAGE_POLL_OFFSET: usize = 136;
const GAMEUI_PAGE_UPDATE_BUTTONS_OFFSET: usize = 456;
const GAMEUI_COPY_SIZE: usize = GAMEUI_PAGE_UPDATE_BUTTONS_OFFSET + 8;

type NoticeCancelFn = unsafe extern "C" fn(*mut c_void, u32) -> i32;
type PageShowFn = unsafe extern "C" fn(
    *mut c_void,
    *const c_char,
    *const c_char,
    *const *const c_char,
    u32,
    u32,
    u32,
    *mut u64,
) -> i32;
type PageCloseFn = unsafe extern "C" fn(*mut c_void, u64) -> i32;
type PagePollFn = unsafe extern "C" fn(*mut c_void, u64, *mut i32) -> i32;
type PageUpdateButtonsFn = unsafe extern "C" fn(
    *mut c_void,
    u64,
    *const c_char,
    *const c_char,
    *const *const c_char,
    u32,
) -> i32;

const fn choice_for(slot: i32, phase: AlertPhase) -> Option<AlertChoice> {
    match (slot, phase) {
        (SLOT_A, AlertPhase::AskingThree) => Some(AlertChoice::SaveAndQuit),
        (SLOT_X, AlertPhase::AskingThree) => Some(AlertChoice::ConfirmUnsaved),
        (SLOT_A, AlertPhase::AskingUnsaved | AlertPhase::AskingUnsavedConfirm) => {
            Some(AlertChoice::QuitWithoutSaving)
        }
        (SLOT_B, AlertPhase::AskingUnsavedConfirm) => Some(AlertChoice::BackToThree),
        (SLOT_B, AlertPhase::AskingThree | AlertPhase::AskingUnsaved) => Some(AlertChoice::Cancel),
        _ => None,
    }
}

/// Records the loaded VISE host module owning `fn_addr` so `vise_core_get_gameui_api` can still
/// be resolved even on a host that embeds or renames `vise_core.dll`.
pub fn set_host_module_from_fn(fn_addr: usize) {
    if fn_addr == 0 {
        return;
    }
    let mut module: *mut c_void = std::ptr::null_mut();
    // SAFETY: queries module ownership of `fn_addr` without changing its loader refcount.
    let ok = unsafe {
        GetModuleHandleExW(
            GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
            fn_addr as *const u16,
            &raw mut module,
        )
    };
    if ok != 0 && !module.is_null() {
        HOST_MODULE.store(module as usize, Ordering::Release);
    }
}

/// Resolves the loaded VISE core module handle (`vise_core.dll` first, falling back to the
/// host module recorded during `vise_plugin_init`).
pub(crate) fn host_vise_module() -> *mut c_void {
    // SAFETY: `GetModuleHandleA` takes a static NUL-terminated ASCII module name.
    let core = unsafe { GetModuleHandleA(c"vise_core.dll".as_ptr().cast()) };
    if !core.is_null() {
        return core;
    }
    HOST_MODULE.load(Ordering::Acquire) as *mut c_void
}

fn gameui_header_valid(table: &[u8; GAMEUI_COPY_SIZE]) -> bool {
    let filled = u32::from_ne_bytes([table[0], table[1], table[2], table[3]]) as usize;
    let version = u32::from_ne_bytes([
        table[GAMEUI_VERSION_OFFSET],
        table[GAMEUI_VERSION_OFFSET + 1],
        table[GAMEUI_VERSION_OFFSET + 2],
        table[GAMEUI_VERSION_OFFSET + 3],
    ]);
    let available = u32::from_ne_bytes([
        table[GAMEUI_AVAILABLE_OFFSET],
        table[GAMEUI_AVAILABLE_OFFSET + 1],
        table[GAMEUI_AVAILABLE_OFFSET + 2],
        table[GAMEUI_AVAILABLE_OFFSET + 3],
    ]);
    filled >= GAMEUI_COPY_SIZE && version == GAMEUI_EXPECTED_VERSION && available != 0
}

/// Copies the start of the host's game UI table up through `page_update_buttons`.
fn gameui_table() -> Option<[u8; GAMEUI_COPY_SIZE]> {
    type GetGameUiApiFn = unsafe extern "C" fn(*mut c_void, u32) -> i32;
    let mut table = [0u8; GAMEUI_COPY_SIZE];
    let module = host_vise_module();
    if module.is_null() {
        return None;
    }
    // SAFETY: `vise_core_get_gameui_api` writes at most `GAMEUI_COPY_SIZE` bytes into `table`.
    let copied = unsafe {
        let proc = GetProcAddress(module, c"vise_core_get_gameui_api".as_ptr().cast())?;
        let get: GetGameUiApiFn = std::mem::transmute(proc);
        get(table.as_mut_ptr().cast(), GAMEUI_COPY_SIZE as u32)
    };
    (copied != 0 && gameui_header_valid(&table)).then_some(table)
}

fn slot(table: &[u8; GAMEUI_COPY_SIZE], offset: usize) -> usize {
    let mut bytes = [0u8; 8];
    bytes.copy_from_slice(&table[offset..offset + 8]);
    usize::from_ne_bytes(bytes)
}

/// Side-effect-free probe of whether the calling thread can safely call VISE's
/// `page_close` and `page_update_buttons`.
///
/// Prefers probing `page_update_buttons(ctx, u64::MAX, "", "", null, 0)` directly:
/// - Returns `Some(true)` on `VISE_ERR_NOT_FOUND` (either this thread carries title TLS,
///   or the VISE host queues off-thread page updates/closes onto a title thread safely).
/// - Returns `Some(false)` on `VISE_ERR_UNAVAILABLE` (older VISE host that requires
///   title TLS on the calling thread).
///
/// Falls back to `notice_cancel(ctx, u32::MAX)` only if `page_update_buttons` is absent.
fn current_thread_can_manage_pages(table: &[u8; GAMEUI_COPY_SIZE]) -> Option<bool> {
    let ctx = slot(table, GAMEUI_CTX_OFFSET);
    if ctx == 0 {
        return None;
    }
    let update_fn_addr = slot(table, GAMEUI_PAGE_UPDATE_BUTTONS_OFFSET);
    if update_fn_addr != 0 {
        // SAFETY: validated `vise_gameui_api_v1::page_update_buttons` slot and non-null host ctx.
        let status = unsafe {
            let update_fn: PageUpdateButtonsFn = std::mem::transmute(update_fn_addr);
            update_fn(
                ctx as *mut c_void,
                u64::MAX,
                c"".as_ptr(),
                c"".as_ptr(),
                std::ptr::null(),
                0,
            )
        };
        return match status {
            STATUS_NOT_FOUND => Some(true),
            STATUS_UNAVAILABLE => Some(false),
            _ => None,
        };
    }
    let cancel_fn_addr = slot(table, GAMEUI_NOTICE_CANCEL_OFFSET);
    if cancel_fn_addr == 0 {
        return None;
    }
    // SAFETY: validated `vise_gameui_api_v1::notice_cancel` slot and non-null host ctx.
    let status = unsafe {
        let cancel: NoticeCancelFn = std::mem::transmute(cancel_fn_addr);
        cancel(ctx as *mut c_void, u32::MAX)
    };
    Some(status != STATUS_UNAVAILABLE)
}

fn page_show_raw(heading: &str, body: &str, buttons: &[&str], background: u8) -> Result<u64, i32> {
    let table = gameui_table().ok_or(STATUS_UNAVAILABLE)?;
    let function = slot(&table, GAMEUI_PAGE_SHOW_OFFSET);
    let ctx = slot(&table, GAMEUI_CTX_OFFSET);
    if function == 0 || ctx == 0 {
        return Err(STATUS_UNAVAILABLE);
    }
    let heading_c = CString::new(heading).map_err(|_| -1)?;
    let body_c = CString::new(body).map_err(|_| -1)?;
    let btn_c: Vec<CString> = buttons
        .iter()
        .map(|s| CString::new(*s))
        .collect::<Result<_, _>>()
        .map_err(|_| -1)?;
    let btn_ptrs: Vec<*const c_char> = btn_c.iter().map(|c| c.as_ptr()).collect();
    let btn_ptr = if btn_ptrs.is_empty() {
        std::ptr::null()
    } else {
        btn_ptrs.as_ptr()
    };
    let mut handle = 0u64;
    // SAFETY: validated `vise_gameui_api_v1::page_show` slot, non-null host ctx, and live C strings.
    let status = unsafe {
        let show_fn: PageShowFn = std::mem::transmute(function);
        show_fn(
            ctx as *mut c_void,
            heading_c.as_ptr(),
            body_c.as_ptr(),
            btn_ptr,
            btn_ptrs.len() as u32,
            0,
            u32::from(background.min(6)),
            &raw mut handle,
        )
    };
    if status == STATUS_OK && handle != 0 {
        Ok(handle)
    } else {
        Err(status)
    }
}

fn page_update_buttons_raw(
    handle: u64,
    heading: &str,
    body: &str,
    buttons: &[&str],
) -> Result<(), i32> {
    if handle == 0 {
        return Err(STATUS_NOT_FOUND);
    }
    let table = gameui_table().ok_or(STATUS_UNAVAILABLE)?;
    let function = slot(&table, GAMEUI_PAGE_UPDATE_BUTTONS_OFFSET);
    let ctx = slot(&table, GAMEUI_CTX_OFFSET);
    if function == 0 || ctx == 0 {
        return Err(STATUS_UNAVAILABLE);
    }
    let heading_c = CString::new(heading).map_err(|_| -1)?;
    let body_c = CString::new(body).map_err(|_| -1)?;
    let btn_c: Vec<CString> = buttons
        .iter()
        .map(|s| CString::new(*s))
        .collect::<Result<_, _>>()
        .map_err(|_| -1)?;
    let btn_ptrs: Vec<*const c_char> = btn_c.iter().map(|c| c.as_ptr()).collect();
    let btn_ptr = if btn_ptrs.is_empty() {
        std::ptr::null()
    } else {
        btn_ptrs.as_ptr()
    };
    // SAFETY: validated `vise_gameui_api_v1::page_update_buttons` slot, non-null ctx, live C strings.
    let status = unsafe {
        let update_fn: PageUpdateButtonsFn = std::mem::transmute(function);
        update_fn(
            ctx as *mut c_void,
            handle,
            heading_c.as_ptr(),
            body_c.as_ptr(),
            btn_ptr,
            btn_ptrs.len() as u32,
        )
    };
    if status == STATUS_OK {
        Ok(())
    } else {
        Err(status)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum HostCloseOutcome {
    Closed,
    NoTitleTls,
    Unavailable,
}

/// Closes `alert` via VISE's SEH-guarded, TLS-checked `vise_gameui_api_v1::page_close`.
fn try_host_page_close(alert: u64) -> HostCloseOutcome {
    let Some(table) = gameui_table() else {
        return HostCloseOutcome::Unavailable;
    };
    let function = slot(&table, GAMEUI_PAGE_CLOSE_OFFSET);
    let ctx = slot(&table, GAMEUI_CTX_OFFSET);
    if function == 0 || ctx == 0 {
        return HostCloseOutcome::Unavailable;
    }
    // SAFETY: validated `vise_gameui_api_v1::page_close` slot and non-null host ctx.
    let status = unsafe {
        let close_fn: PageCloseFn = std::mem::transmute(function);
        close_fn(ctx as *mut c_void, alert)
    };
    if status == STATUS_OK {
        HostCloseOutcome::Closed
    } else if status == STATUS_UNAVAILABLE {
        if current_thread_can_manage_pages(&table) == Some(false) {
            HostCloseOutcome::NoTitleTls
        } else {
            // Valid title thread (or thread-safe host), alert manager gone or already closed.
            HostCloseOutcome::Closed
        }
    } else {
        HostCloseOutcome::Unavailable
    }
}

/// Closes any open alert safely and clears module state during plugin shutdown.
pub fn shutdown() {
    let _ = try_close_off_thread(1);
    HUD_TITLE_TLS.store(HUD_TLS_UNKNOWN, Ordering::Release);
    HUD_TITLE_TLS_TID.store(0, Ordering::Release);
    HOST_MODULE.store(0, Ordering::Release);
}

pub fn is_open() -> bool {
    ALERT.load(Ordering::Acquire) != 0
}

/// Whether `on_hud` has been verified to run on a thread with title TLS (safe to call
/// `page_close` / `page_update_buttons` directly). False on external D3D11 overlays (e.g.
/// Frame Generation fallback) or before the first HUD frame has probed.
pub fn hud_can_close_alert() -> bool {
    HUD_TITLE_TLS.load(Ordering::Acquire) == HUD_TLS_YES
}

fn backdrop_body_text(body: &str) -> String {
    format!("{body} ")
}

fn three_button_labels(strings: &Strings) -> [&'static str; 3] {
    [
        strings.save_and_quit,
        strings.cancel,
        strings.quit_without_saving,
    ]
}

fn two_button_labels(strings: &Strings) -> [&'static str; 2] {
    [strings.yes, strings.no]
}

/// Shows the buttoned native alert (fallback for no-overlay or non-TLS hosts). Title thread only.
pub fn show(saves: bool, background: u8) -> bool {
    close_on_title_thread();
    let strings = crate::lang::strings();
    let three = three_button_labels(strings);
    let two = two_button_labels(strings);
    let (body, buttons, phase): (&str, &[&str], AlertPhase) = if saves {
        (strings.save_alert_body, &three, AlertPhase::AskingThree)
    } else {
        (strings.modal_body, &two, AlertPhase::AskingUnsaved)
    };
    let Ok(handle) = page_show_raw(strings.modal_title, body, buttons, background) else {
        return false;
    };
    ALERT_BACKGROUND.store(background, Ordering::Release);
    ALERT_PHASE.store(phase as u8, Ordering::Release);
    ALERT.store(handle, Ordering::Release);
    log::line(&format!(
        "NativeQuit: alert: shown via VISE page_show, saves={saves} background={background}"
    ));
    true
}

/// Shows a buttonless native alert (background picture, heading, and body text only) so
/// `NativeQuit` can draw its own bottom-right buttons with live dynamic controller/keyboard glyphs.
/// Requires VISE v1.1.0+ (`button_count == 0`); returns `false` on older hosts. Title thread only.
pub fn show_backdrop_only(saves: bool, background: u8) -> bool {
    close_on_title_thread();
    let strings = crate::lang::strings();
    let body = if saves {
        strings.save_alert_body
    } else {
        strings.modal_body
    };
    let Ok(handle) = page_show_raw(strings.modal_title, body, &[], background) else {
        return false;
    };
    ALERT_BACKGROUND.store(background, Ordering::Release);
    ALERT_PHASE.store(AlertPhase::Answered as u8, Ordering::Release);
    ALERT.store(handle, Ordering::Release);
    log::line(&format!(
        "NativeQuit: alert: shown zero-button backdrop via VISE page_show, saves={saves} background={background}"
    ));
    true
}

/// Updates the active alert in-place via `page_update_buttons` (push-then-remove, zero flash),
/// or opens a fresh page when no handle is active. Title thread (or HUD thread with title TLS).
fn update_or_show(
    background: u8,
    phase: AlertPhase,
    heading: &str,
    body: &str,
    buttons: &[&str],
) -> bool {
    CLOSE_REQUESTED_MS.store(0, Ordering::Release);
    let current = ALERT.load(Ordering::Acquire);
    if current != 0 && page_update_buttons_raw(current, heading, body, buttons).is_ok() {
        ALERT_PHASE.store(phase as u8, Ordering::Release);
        return true;
    }
    let Ok(handle) = page_show_raw(heading, body, buttons, background) else {
        close_on_title_thread();
        return false;
    };
    ALERT_BACKGROUND.store(background, Ordering::Release);
    ALERT_PHASE.store(phase as u8, Ordering::Release);
    let old = ALERT.swap(handle, Ordering::AcqRel);
    if old != 0 && old != handle {
        let _ = try_host_page_close(old);
    }
    true
}

/// Replaces the 3-button alert with a buttonless alert keeping the exact same background
/// picture, heading, and body text so they remain visibly dimmed behind the bottom confirmation
/// modal without accepting alert-button input.
pub fn show_backdrop_with_text() -> bool {
    let background = ALERT_BACKGROUND.load(Ordering::Acquire);
    let strings = crate::lang::strings();
    let body = backdrop_body_text(strings.save_alert_body);
    let shown = update_or_show(
        background,
        AlertPhase::Answered,
        strings.modal_title,
        &body,
        &[],
    );
    if shown {
        log::line("NativeQuit: alert: keeping alert text dimmed behind confirmation modal");
    }
    shown
}

/// Restores the 3-button Save & Quit / Cancel / Quit Without Saving alert in place.
pub fn restore_three_button_alert() -> bool {
    let background = ALERT_BACKGROUND.load(Ordering::Acquire);
    let strings = crate::lang::strings();
    let three = three_button_labels(strings);
    let shown = update_or_show(
        background,
        AlertPhase::AskingThree,
        strings.modal_title,
        strings.save_alert_body,
        &three,
    );
    if shown {
        log::line("NativeQuit: alert: restored three-button exit prompt");
    }
    shown
}

/// Asks for Yes/No confirmation right on the native alert when the drawn bottom modal is not
/// available (for example if the overlay stalled).
pub fn show_confirm_unsaved() -> bool {
    let background = ALERT_BACKGROUND.load(Ordering::Acquire);
    let strings = crate::lang::strings();
    let two = two_button_labels(strings);
    let shown = update_or_show(
        background,
        AlertPhase::AskingUnsavedConfirm,
        strings.confirm_unsaved_title,
        strings.modal_body,
        &two,
    );
    if shown {
        log::line("NativeQuit: alert: confirming quit without saving");
    }
    shown
}

/// "EXITING GAME" / "Saving game and then exiting...", buttonless, until the game closes.
pub fn show_saving(background: Option<u8>) -> bool {
    let bg = background.unwrap_or_else(|| ALERT_BACKGROUND.load(Ordering::Acquire));
    let strings = crate::lang::strings();
    let shown = if background.is_some() {
        close_on_title_thread();
        match page_show_raw(strings.exiting_title, strings.saving, &[], bg) {
            Ok(handle) => {
                ALERT_BACKGROUND.store(bg, Ordering::Release);
                ALERT_PHASE.store(AlertPhase::Answered as u8, Ordering::Release);
                ALERT.store(handle, Ordering::Release);
                true
            }
            Err(_) => false,
        }
    } else {
        update_or_show(
            bg,
            AlertPhase::Answered,
            strings.exiting_title,
            strings.saving,
            &[],
        )
    };
    if shown {
        log::line("NativeQuit: alert: staying up while the game saves");
    }
    shown
}

/// Takes our alert down from a title thread (Pause Menu or script thread).
pub fn close_on_title_thread() {
    CLOSE_REQUESTED_MS.store(0, Ordering::Release);
    ALERT_PHASE.store(AlertPhase::None as u8, Ordering::Release);
    let alert = ALERT.swap(0, Ordering::AcqRel);
    if alert != 0 {
        let _ = try_host_page_close(alert);
    }
}

/// Attempts to close the alert from any thread strictly through VISE's TLS-checked `page_close`.
/// Defers to the next title-thread callback when title TLS is absent.
pub fn try_close_off_thread(now_ms: u64) -> bool {
    let alert = ALERT.load(Ordering::Acquire);
    if alert == 0 {
        CLOSE_REQUESTED_MS.store(0, Ordering::Release);
        ALERT_PHASE.store(AlertPhase::None as u8, Ordering::Release);
        return true;
    }
    match try_host_page_close(alert) {
        HostCloseOutcome::Closed => {
            if ALERT
                .compare_exchange(alert, 0, Ordering::AcqRel, Ordering::Acquire)
                .is_ok()
            {
                CLOSE_REQUESTED_MS.store(0, Ordering::Release);
                ALERT_PHASE.store(AlertPhase::None as u8, Ordering::Release);
            }
            true
        }
        HostCloseOutcome::NoTitleTls | HostCloseOutcome::Unavailable => {
            request_close(now_ms);
            false
        }
    }
}

/// Asks for `close` from any thread. Drained on title threads or via `on_hud_frame` when the
/// HUD thread carries title TLS.
pub fn request_close(now_ms: u64) {
    if is_open() {
        let _ = CLOSE_REQUESTED_MS.compare_exchange(
            0,
            now_ms.max(1),
            Ordering::AcqRel,
            Ordering::Acquire,
        );
    }
}

const fn overlay_should_close(requested_ms: u64, now_ms: u64) -> bool {
    requested_ms != 0 && now_ms.saturating_sub(requested_ms) >= CLOSE_ON_OVERLAY_AFTER_MS
}

/// Drains a pending close request on any title thread (`on_tick`, `on_pause_command`,
/// `on_pause_select`).
pub fn drain_pending_close_on_title_thread() {
    if CLOSE_REQUESTED_MS.load(Ordering::Acquire) != 0 {
        close_on_title_thread();
    }
}

/// Polls VISE's thread-safe `page_poll` for a button answer when a buttoned native alert is
/// awaiting user input. Safe to call from both title threads and render/HUD threads (VISE v1.1.0+).
pub fn poll_choice() -> Option<AlertChoice> {
    let alert = ALERT.load(Ordering::Acquire);
    let phase = AlertPhase::from_u8(ALERT_PHASE.load(Ordering::Acquire));
    if alert == 0
        || !matches!(
            phase,
            AlertPhase::AskingThree | AlertPhase::AskingUnsaved | AlertPhase::AskingUnsavedConfirm
        )
    {
        return None;
    }
    let table = gameui_table()?;
    let function = slot(&table, GAMEUI_PAGE_POLL_OFFSET);
    let ctx = slot(&table, GAMEUI_CTX_OFFSET);
    if function == 0 || ctx == 0 {
        return None;
    }
    let mut pressed_slot = 0i32;
    // SAFETY: validated `vise_gameui_api_v1::page_poll` slot and non-null host ctx.
    let status = unsafe {
        let poll_fn: PagePollFn = std::mem::transmute(function);
        poll_fn(ctx as *mut c_void, alert, &raw mut pressed_slot)
    };
    if status != STATUS_OK || pressed_slot == 0 {
        return None;
    }
    let Some(choice) = choice_for(pressed_slot, phase) else {
        log::line_nonblocking(&format!(
            "NativeQuit: alert: slot {pressed_slot} ignored in {phase:?}"
        ));
        return None;
    };
    ALERT_PHASE.store(AlertPhase::Answered as u8, Ordering::Release);
    log::line_nonblocking(&format!("NativeQuit: alert: answered {choice:?}"));
    Some(choice)
}

/// Probes whether the current `on_hud` OS thread carries title TLS (re-probing automatically
/// if the host switches overlay threads, e.g. to an external D3D11 overlay under Frame Gen),
/// and drains delayed close requests strictly via TLS-checked `page_close`.
pub fn on_hud_frame(now_ms: u64) {
    // SAFETY: `GetCurrentThreadId` reads the calling thread's TEB ID with no side effects.
    let tid = unsafe { GetCurrentThreadId() };
    let prev_tid = HUD_TITLE_TLS_TID.load(Ordering::Relaxed);
    if tid != prev_tid || HUD_TITLE_TLS.load(Ordering::Acquire) == HUD_TLS_UNKNOWN {
        if let Some(table) = gameui_table() {
            if let Some(can_manage) = current_thread_can_manage_pages(&table) {
                let state = if can_manage { HUD_TLS_YES } else { HUD_TLS_NO };
                let prev_state = HUD_TITLE_TLS.swap(state, Ordering::AcqRel);
                HUD_TITLE_TLS_TID.store(tid, Ordering::Release);
                if !can_manage && prev_state != HUD_TLS_NO {
                    log::line_nonblocking(
                        "NativeQuit: alert: HUD thread cannot manage pages directly; skipping buttonless overlays",
                    );
                }
            }
        }
    }
    if overlay_should_close(CLOSE_REQUESTED_MS.load(Ordering::Acquire), now_ms)
        && hud_can_close_alert()
    {
        let _ = try_close_off_thread(now_ms);
    }
}

/// Simulates an answered alert staying up without a game (for unit tests).
#[cfg(test)]
pub fn pretend_answered() {
    ALERT.store(1, Ordering::Release);
    ALERT_PHASE.store(AlertPhase::Answered as u8, Ordering::Release);
}

/// Sets the probed HUD TLS state in unit tests.
#[cfg(test)]
pub fn set_hud_title_tls_for_test(has_tls: Option<bool>) {
    let v = match has_tls {
        None => HUD_TLS_UNKNOWN,
        Some(true) => HUD_TLS_YES,
        Some(false) => HUD_TLS_NO,
    };
    HUD_TITLE_TLS.store(v, Ordering::Release);
}

/// Whether a buttoned native alert is up and waiting for its answer.
pub fn is_asking() -> bool {
    is_open()
        && matches!(
            AlertPhase::from_u8(ALERT_PHASE.load(Ordering::Acquire)),
            AlertPhase::AskingThree | AlertPhase::AskingUnsaved | AlertPhase::AskingUnsavedConfirm
        )
}

#[cfg(test)]
mod tests {
    use super::{
        backdrop_body_text, choice_for, gameui_header_valid, hud_can_close_alert,
        overlay_should_close, set_hud_title_tls_for_test, AlertChoice, AlertPhase,
        GAMEUI_AVAILABLE_OFFSET, GAMEUI_COPY_SIZE, GAMEUI_EXPECTED_VERSION,
        GAMEUI_PAGE_CLOSE_OFFSET, GAMEUI_PAGE_POLL_OFFSET, GAMEUI_PAGE_SHOW_OFFSET,
        GAMEUI_PAGE_UPDATE_BUTTONS_OFFSET, GAMEUI_VERSION_OFFSET, SLOT_A, SLOT_B, SLOT_X,
    };

    #[test]
    fn gameui_v110_offsets_match_c_abi() {
        assert_eq!(GAMEUI_PAGE_SHOW_OFFSET, 112);
        assert_eq!(GAMEUI_PAGE_CLOSE_OFFSET, 120);
        assert_eq!(GAMEUI_PAGE_POLL_OFFSET, 136);
        assert_eq!(GAMEUI_PAGE_UPDATE_BUTTONS_OFFSET, 456);
        assert_eq!(GAMEUI_COPY_SIZE, 464);
    }

    #[test]
    fn each_slot_leads_to_its_own_choice() {
        assert_eq!(
            choice_for(SLOT_A, AlertPhase::AskingThree),
            Some(AlertChoice::SaveAndQuit)
        );
        assert_eq!(
            choice_for(SLOT_B, AlertPhase::AskingThree),
            Some(AlertChoice::Cancel)
        );
        assert_eq!(
            choice_for(SLOT_X, AlertPhase::AskingThree),
            Some(AlertChoice::ConfirmUnsaved)
        );

        assert_eq!(
            choice_for(SLOT_A, AlertPhase::AskingUnsaved),
            Some(AlertChoice::QuitWithoutSaving)
        );
        assert_eq!(
            choice_for(SLOT_B, AlertPhase::AskingUnsaved),
            Some(AlertChoice::Cancel)
        );
        assert_eq!(choice_for(SLOT_X, AlertPhase::AskingUnsaved), None);

        assert_eq!(
            choice_for(SLOT_A, AlertPhase::AskingUnsavedConfirm),
            Some(AlertChoice::QuitWithoutSaving)
        );
        assert_eq!(
            choice_for(SLOT_B, AlertPhase::AskingUnsavedConfirm),
            Some(AlertChoice::BackToThree)
        );
        assert_eq!(choice_for(SLOT_X, AlertPhase::AskingUnsavedConfirm), None);
        assert_eq!(choice_for(SLOT_A, AlertPhase::Answered), None);
        assert_eq!(choice_for(SLOT_B, AlertPhase::None), None);
    }

    #[test]
    fn the_overlay_closes_only_when_the_script_thread_did_not() {
        assert!(!overlay_should_close(0, 10_000));
        assert!(!overlay_should_close(1_000, 1_499));
        assert!(overlay_should_close(1_000, 1_500));
    }

    #[test]
    fn backdrop_body_differs_from_choose_body() {
        let base = "Save your progress before exiting, or quit without saving.";
        let bd = backdrop_body_text(base);
        assert_ne!(bd, base);
        assert_eq!(bd.trim_end(), base);
    }

    #[test]
    fn gameui_header_validation_checks_size_version_and_available() {
        let mut table = [0u8; GAMEUI_COPY_SIZE];
        table[0..4].copy_from_slice(&(GAMEUI_COPY_SIZE as u32).to_ne_bytes());
        table[GAMEUI_VERSION_OFFSET..GAMEUI_VERSION_OFFSET + 4]
            .copy_from_slice(&GAMEUI_EXPECTED_VERSION.to_ne_bytes());
        table[GAMEUI_AVAILABLE_OFFSET..GAMEUI_AVAILABLE_OFFSET + 4]
            .copy_from_slice(&1u32.to_ne_bytes());
        assert!(gameui_header_valid(&table));

        let mut short = table;
        short[0..4].copy_from_slice(&((GAMEUI_COPY_SIZE - 8) as u32).to_ne_bytes());
        assert!(!gameui_header_valid(&short));

        let mut wrong_ver = table;
        wrong_ver[GAMEUI_VERSION_OFFSET..GAMEUI_VERSION_OFFSET + 4]
            .copy_from_slice(&2u32.to_ne_bytes());
        assert!(!gameui_header_valid(&wrong_ver));

        let mut unavailable = table;
        unavailable[GAMEUI_AVAILABLE_OFFSET..GAMEUI_AVAILABLE_OFFSET + 4]
            .copy_from_slice(&0u32.to_ne_bytes());
        assert!(!gameui_header_valid(&unavailable));
    }

    #[test]
    fn hud_can_close_alert_requires_confirmed_title_tls() {
        set_hud_title_tls_for_test(None);
        assert!(!hud_can_close_alert());
        set_hud_title_tls_for_test(Some(false));
        assert!(!hud_can_close_alert());
        set_hud_title_tls_for_test(Some(true));
        assert!(hud_can_close_alert());
        set_hud_title_tls_for_test(None);
    }

    #[test]
    fn probe_prefers_page_update_buttons_over_notice_cancel() {
        use super::{
            current_thread_can_manage_pages, GAMEUI_CTX_OFFSET, GAMEUI_NOTICE_CANCEL_OFFSET,
            STATUS_NOT_FOUND, STATUS_UNAVAILABLE,
        };
        use std::ffi::{c_char, c_void};

        unsafe extern "C" fn fake_update_not_found(
            _ctx: *mut c_void,
            _handle: u64,
            _heading: *const c_char,
            _body: *const c_char,
            _buttons: *const *const c_char,
            _count: u32,
        ) -> i32 {
            STATUS_NOT_FOUND
        }

        unsafe extern "C" fn fake_update_unavailable(
            _ctx: *mut c_void,
            _handle: u64,
            _heading: *const c_char,
            _body: *const c_char,
            _buttons: *const *const c_char,
            _count: u32,
        ) -> i32 {
            STATUS_UNAVAILABLE
        }

        unsafe extern "C" fn fake_cancel_unavailable(_ctx: *mut c_void, _id: u32) -> i32 {
            STATUS_UNAVAILABLE
        }

        let mut table = [0u8; GAMEUI_COPY_SIZE];
        table[GAMEUI_CTX_OFFSET..GAMEUI_CTX_OFFSET + 8].copy_from_slice(&1usize.to_ne_bytes());
        table[GAMEUI_NOTICE_CANCEL_OFFSET..GAMEUI_NOTICE_CANCEL_OFFSET + 8]
            .copy_from_slice(&(fake_cancel_unavailable as *const () as usize).to_ne_bytes());

        // Thread-safe VISE host returns STATUS_NOT_FOUND from page_update_buttons even when
        // notice_cancel returns STATUS_UNAVAILABLE.
        table[GAMEUI_PAGE_UPDATE_BUTTONS_OFFSET..GAMEUI_PAGE_UPDATE_BUTTONS_OFFSET + 8]
            .copy_from_slice(&(fake_update_not_found as *const () as usize).to_ne_bytes());
        assert_eq!(current_thread_can_manage_pages(&table), Some(true));

        // Older VISE host returns STATUS_UNAVAILABLE from page_update_buttons off-thread.
        table[GAMEUI_PAGE_UPDATE_BUTTONS_OFFSET..GAMEUI_PAGE_UPDATE_BUTTONS_OFFSET + 8]
            .copy_from_slice(&(fake_update_unavailable as *const () as usize).to_ne_bytes());
        assert_eq!(current_thread_can_manage_pages(&table), Some(false));

        // Missing page_update_buttons slot falls back to notice_cancel.
        table[GAMEUI_PAGE_UPDATE_BUTTONS_OFFSET..GAMEUI_PAGE_UPDATE_BUTTONS_OFFSET + 8]
            .copy_from_slice(&0usize.to_ne_bytes());
        assert_eq!(current_thread_can_manage_pages(&table), Some(false));
    }
}
