//! Asks the quit question on the game's own full-screen alert.
//!
//! Once the player chose to leave, the alert stays up to the end, without buttons while the
//! game saves. The host offers the same alert (`page_show`), but it wants at least one button,
//! so the game's functions are called directly. They are used only when their code matches byte
//! for byte; otherwise the drawn panel is shown.
//!
//! How to show the alert and read its answer comes from Just Quit (Chadwick2332) and Extras
//! Menu (Vausito), the background list from VISE (letilav0). All MIT, see `THIRD-PARTY.txt`.

use std::ffi::{c_char, c_void, CStr, CString};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicU8, AtomicUsize, Ordering};
use std::sync::{Mutex, PoisonError};

use windows_sys::Win32::System::LibraryLoader::{
    GetModuleHandleA, GetModuleHandleExW, GetProcAddress, GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS,
    GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
};
use windows_sys::Win32::System::Memory::{
    VirtualQuery, MEMORY_BASIC_INFORMATION, MEM_COMMIT, PAGE_EXECUTE_READ, PAGE_EXECUTE_READWRITE,
    PAGE_EXECUTE_WRITECOPY, PAGE_GUARD, PAGE_NOACCESS, PAGE_READONLY, PAGE_READWRITE,
    PAGE_WRITECOPY,
};
use windows_sys::Win32::System::Threading::GetCurrentThreadId;

use crate::lang::{Lang, Strings};
use crate::log;

const STATUS_OK: i32 = 0;
const STATUS_NOT_FOUND: i32 = 6;
const STATUS_UNAVAILABLE: i32 = 7;

/// A game function: its offset from the image base and the bytes it must start with.
struct Site {
    rva: u32,
    code: [u8; 16],
}

const MANAGER: Site = Site {
    rva: 0x053D_54B0,
    code: [
        0x48, 0x8B, 0x05, 0x41, 0xF9, 0xA4, 0x04, 0xC3, 0xCC, 0xCC, 0xCC, 0xCC, 0xCC, 0xCC, 0xCC,
        0xCC,
    ],
};
const SHOW: Site = Site {
    rva: 0x0235_98B0,
    code: [
        0x41, 0x57, 0x41, 0x56, 0x41, 0x54, 0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xEC, 0x50, 0x40,
        0x8A,
    ],
};
const REMOVE: Site = Site {
    rva: 0x0235_8900,
    code: [
        0x41, 0x57, 0x41, 0x56, 0x56, 0x57, 0x53, 0x48, 0x83, 0xEC, 0x20, 0x48, 0x8D, 0xB1, 0x08,
        0x02,
    ],
};
const ANSWER: Site = Site {
    rva: 0x0235_85B0,
    code: [
        0x56, 0x57, 0x48, 0x83, 0xEC, 0x28, 0x48, 0x8D, 0x7C, 0x24, 0x20, 0x48, 0x89, 0xCE, 0x48,
        0x89,
    ],
};

const PRESSED_A: u32 = 0xBECD_815A;
const PRESSED_B: u32 = 0x946F_81F8;
const PRESSED_X: u32 = 0x2C7A_6CD3;

/// Pictures the game has for its alerts, in the host's order. 0 is no picture.
const BACKGROUNDS: [u32; 7] = [
    0,
    0x0BE3_F066,
    0x9E28_94F1,
    0x6F1D_B6BC,
    0x5F9E_8F30,
    0x87E4_5FB3,
    0x750C_BA04,
];

/// Labels for the A, B, X, Y and fifth buttons (0 = no button), then the "hold" flags.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Buttons {
    text: [u32; 5],
    hold: u8,
    pad: [u8; 3],
}

type ManagerFn = unsafe extern "C" fn() -> *mut c_void;
type ShowFn = unsafe extern "C" fn(*mut c_void, u32, *const c_char, *const Buttons, u8, u32) -> u64;
type RemoveFn = unsafe extern "C" fn(*mut c_void, u64);
type AnswerFn = unsafe extern "C" fn(*mut c_void);
type ChoiceCallbackFn = fn(AlertChoice);

/// `vise_handle_t`.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct HookHandle {
    id: u32,
    generation: u32,
}

/// `vise_hook_desc_v1`.
#[repr(C)]
pub struct HookDesc {
    size: u32,
    flags: u32,
    target_rva: u64,
    detour: *mut c_void,
    original: *mut *mut c_void,
    expected: *const u8,
    expected_len: u32,
    reserved: u32,
}

pub type RegisterHookFn =
    unsafe extern "C" fn(*mut c_void, *const HookDesc, *mut HookHandle) -> i32;
pub type UnregisterHookFn = unsafe extern "C" fn(*mut c_void, HookHandle) -> i32;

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
    /// Answered (saving or fading out); ignores all further button events.
    Answered = 3,
    /// Two-button confirmation after pressing X on the 3-button screen (no-overlay fallback):
    /// A = Yes (quit without saving), B = No (return to 3-button screen).
    AskingUnsavedConfirm = 4,
}

impl AlertPhase {
    fn from_u8(v: u8) -> Self {
        match v {
            1 => Self::AskingThree,
            2 => Self::AskingUnsaved,
            3 => Self::Answered,
            4 => Self::AskingUnsavedConfirm,
            _ => Self::None,
        }
    }
}

/// Text numbers the game resolves to our words, and owned UTF-8 C strings copied by `SHOW`.
#[derive(Clone)]
struct Words {
    lang: u8,
    title: u32,
    confirm_unsaved_title: u32,
    exiting_title: u32,
    save_and_quit: u32,
    quit_without_saving: u32,
    cancel: u32,
    yes: u32,
    no: u32,
    choose_body: CString,
    /// Trailing-space copy of `choose_body` so the buttonless backdrop alert gets a distinct
    /// `(headingHash << 32) | bodyHash` handle without adding any visible leading space.
    backdrop_body: CString,
    unsaved_body: CString,
    saving_body: CString,
}

impl Words {
    /// Host text keys acquired for this language.
    fn release_keys(&self) -> [u32; 8] {
        [
            self.title,
            self.confirm_unsaved_title,
            self.exiting_title,
            self.save_and_quit,
            self.quit_without_saving,
            self.cancel,
            self.yes,
            self.no,
        ]
    }
}

const HUD_TLS_UNKNOWN: u8 = 0;
const HUD_TLS_YES: u8 = 1;
const HUD_TLS_NO: u8 = 2;

static IMAGE_BASE: AtomicUsize = AtomicUsize::new(0);
static IMAGE_SIZE: AtomicU64 = AtomicU64::new(0);
static HOST_MODULE: AtomicUsize = AtomicUsize::new(0);
static INSTALL_TRIED: AtomicBool = AtomicBool::new(false);
static READY: AtomicBool = AtomicBool::new(false);
static HOOK: Mutex<Option<HookHandle>> = Mutex::new(None);
static ORIGINAL: AtomicUsize = AtomicUsize::new(0);
static ON_CHOICE: AtomicUsize = AtomicUsize::new(0);
static WORDS: Mutex<Option<Words>> = Mutex::new(None);
static WORDS_FAILED_LANG: AtomicU8 = AtomicU8::new(u8::MAX);
/// The alert on screen, or 0.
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

fn readable_memory(address: usize, bytes: usize) -> bool {
    const READABLE_MASK: u32 = PAGE_READONLY
        | PAGE_READWRITE
        | PAGE_WRITECOPY
        | PAGE_EXECUTE_READ
        | PAGE_EXECUTE_READWRITE
        | PAGE_EXECUTE_WRITECOPY;
    if address == 0 || bytes == 0 {
        return false;
    }
    // SAFETY: `MEMORY_BASIC_INFORMATION` is a plain Win32 struct where all-zero is valid.
    let mut info: MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
    // SAFETY: `VirtualQuery` only inspects virtual memory metadata for `address`.
    let queried = unsafe {
        VirtualQuery(
            address as *const c_void,
            &raw mut info,
            size_of::<MEMORY_BASIC_INFORMATION>(),
        )
    };
    if queried == 0
        || info.State != MEM_COMMIT
        || (info.Protect & (PAGE_NOACCESS | PAGE_GUARD)) != 0
        || (info.Protect & READABLE_MASK) == 0
    {
        return false;
    }
    let start = info.BaseAddress as usize;
    let end = start.saturating_add(info.RegionSize);
    address >= start && address < end && (end - address) >= bytes
}

/// Copies `T` out of committed readable memory in this process without importing
/// `ReadProcessMemory`.
fn read_at<T: Copy>(address: usize) -> Option<T> {
    if !readable_memory(address, size_of::<T>()) {
        return None;
    }
    // SAFETY: `readable_memory` verified `size_of::<T>()` committed readable bytes at `address`,
    // and `read_unaligned` handles arbitrary alignment for plain integer/byte-array types.
    Some(unsafe { (address as *const T).read_unaligned() })
}

fn site_matches(base: usize, image_size: u64, site: &Site) -> bool {
    u64::from(site.rva) + 16 <= image_size
        && read_at::<[u8; 16]>(base + site.rva as usize) == Some(site.code)
}

fn choice_for(action: u32, phase: AlertPhase) -> Option<AlertChoice> {
    match (action, phase) {
        (PRESSED_A, AlertPhase::AskingThree) => Some(AlertChoice::SaveAndQuit),
        (PRESSED_X, AlertPhase::AskingThree) => Some(AlertChoice::ConfirmUnsaved),
        (PRESSED_A, AlertPhase::AskingUnsaved | AlertPhase::AskingUnsavedConfirm) => {
            Some(AlertChoice::QuitWithoutSaving)
        }
        (PRESSED_B, AlertPhase::AskingUnsavedConfirm) => Some(AlertChoice::BackToThree),
        (PRESSED_B, AlertPhase::AskingThree | AlertPhase::AskingUnsaved) => {
            Some(AlertChoice::Cancel)
        }
        _ => None,
    }
}

fn buttons_for(words: &Words, saves: bool) -> Buttons {
    let mut buttons = Buttons::default();
    if saves {
        buttons.text[0] = words.save_and_quit;
        buttons.text[1] = words.cancel;
        buttons.text[2] = words.quit_without_saving;
    } else {
        buttons.text[0] = words.yes;
        buttons.text[1] = words.no;
    }
    buttons
}

pub fn set_image(base: u64, size: u64) {
    IMAGE_SIZE.store(size, Ordering::Release);
    IMAGE_BASE.store(base as usize, Ordering::Release);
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

/// Checks the game's functions and hooks the one that receives the answer. Tried once, as soon
/// as the image is known.
///
/// # Safety
/// `host_ctx` and `register` must come from the active host table.
pub unsafe fn install(
    host_ctx: *mut c_void,
    register: Option<RegisterHookFn>,
    on_choice: ChoiceCallbackFn,
) {
    let base = IMAGE_BASE.load(Ordering::Acquire);
    if base == 0 || INSTALL_TRIED.swap(true, Ordering::AcqRel) {
        return;
    }
    let Some(register) = register else {
        log::line("NativeQuit: alert: the host has no hooks, using the panel");
        return;
    };
    let size = IMAGE_SIZE.load(Ordering::Acquire);
    for (name, site) in [
        ("manager", &MANAGER),
        ("show", &SHOW),
        ("remove", &REMOVE),
        ("answer", &ANSWER),
    ] {
        if !site_matches(base, size, site) {
            log::line(&format!(
                "NativeQuit: alert: '{name}' does not match this build, using the panel"
            ));
            return;
        }
    }
    ON_CHOICE.store(on_choice as usize, Ordering::Release);
    let desc = HookDesc {
        size: size_of::<HookDesc>() as u32,
        flags: 0,
        target_rva: u64::from(ANSWER.rva),
        detour: on_answer as *mut c_void,
        original: ORIGINAL.as_ptr().cast(),
        expected: ANSWER.code.as_ptr(),
        expected_len: ANSWER.code.len() as u32,
        reserved: 0,
    };
    let mut handle = HookHandle {
        id: 0,
        generation: 0,
    };
    // SAFETY: the caller vouches for the host; `desc` matches `vise_hook_desc_v1`, and the
    // detour and the slot for the original live as long as this module.
    let status = unsafe { register(host_ctx, &raw const desc, &raw mut handle) };
    if status != STATUS_OK {
        ON_CHOICE.store(0, Ordering::Release);
        log::line(&format!(
            "NativeQuit: alert: register_hook returned {status}, using the panel"
        ));
        return;
    }
    *HOOK.lock().unwrap_or_else(PoisonError::into_inner) = Some(handle);
    READY.store(true, Ordering::Release);
    log::line("NativeQuit: alert: ready");
}

/// Takes the alert down (safely, without off-thread raw game calls) and removes the hook.
///
/// # Safety
/// `host_ctx` and `unregister` must come from the host table `install` was given.
pub unsafe fn uninstall(host_ctx: *mut c_void, unregister: Option<UnregisterHookFn>) {
    let _ = try_close_off_thread(1);
    READY.store(false, Ordering::Release);
    HUD_TITLE_TLS.store(HUD_TLS_UNKNOWN, Ordering::Release);
    HUD_TITLE_TLS_TID.store(0, Ordering::Release);
    ON_CHOICE.store(0, Ordering::Release);
    let handle = HOOK.lock().unwrap_or_else(PoisonError::into_inner).take();
    if let (Some(handle), Some(unregister)) = (handle, unregister) {
        // SAFETY: the caller vouches for the host, and `handle` came from its `register_hook`.
        let status = unsafe { unregister(host_ctx, handle) };
        // VISE auto-unregisters plugin hooks before `vise_plugin_shutdown`, so NOT_FOUND is normal.
        if status != STATUS_OK && status != STATUS_NOT_FOUND {
            log::line(&format!(
                "NativeQuit: alert: unregister_hook returned {status}"
            ));
        }
    }
    ORIGINAL.store(0, Ordering::Release);
    let old_words = WORDS.lock().unwrap_or_else(PoisonError::into_inner).take();
    if let Some(old) = old_words {
        release_words(&old);
    }
    WORDS_FAILED_LANG.store(u8::MAX, Ordering::Release);
    HOST_MODULE.store(0, Ordering::Release);
    INSTALL_TRIED.store(false, Ordering::Release);
}

const GAMEUI_EXPECTED_VERSION: u32 = 1;
const GAMEUI_VERSION_OFFSET: usize = 4;
const GAMEUI_AVAILABLE_OFFSET: usize = 8;
const GAMEUI_CTX_OFFSET: usize = 16;
const GAMEUI_NOTICE_CANCEL_OFFSET: usize = 40;
const GAMEUI_PAGE_CLOSE_OFFSET: usize = 120;
const GAMEUI_TEXT_KEY_OFFSET: usize = 464;
const GAMEUI_TEXT_KEY_RELEASE_OFFSET: usize = 472;
const GAMEUI_COPY_SIZE: usize = GAMEUI_TEXT_KEY_RELEASE_OFFSET + 8;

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

/// Copies the start of the host's game UI table, up to `text_key_release`.
fn gameui_table() -> Option<[u8; GAMEUI_COPY_SIZE]> {
    type GetGameUiApiFn = unsafe extern "C" fn(*mut c_void, u32) -> i32;
    let mut table = [0u8; GAMEUI_COPY_SIZE];
    let module = host_vise_module();
    if module.is_null() {
        return None;
    }
    // SAFETY: `vise_core_get_gameui_api` has this signature and writes at most the size given.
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

/// Side-effect-free probe of VISE's `runtime.thread_ready()` on the calling thread.
/// `notice_cancel(ctx, u32::MAX)` checks `thread_ready()` before scanning the notice list,
/// returning `VISE_ERR_UNAVAILABLE` (7) when title TLS is absent and `VISE_ERR_NOT_FOUND` (6)
/// when present.
fn current_thread_has_title_tls(table: &[u8; GAMEUI_COPY_SIZE]) -> Option<bool> {
    type NoticeCancelFn = unsafe extern "C" fn(*mut c_void, u32) -> i32;
    let function = slot(table, GAMEUI_NOTICE_CANCEL_OFFSET);
    let ctx = slot(table, GAMEUI_CTX_OFFSET);
    if function == 0 || ctx == 0 {
        return None;
    }
    // SAFETY: validated `vise_gameui_api_v1::notice_cancel` slot and non-null host ctx.
    let status = unsafe {
        let cancel: NoticeCancelFn = std::mem::transmute(function);
        cancel(ctx as *mut c_void, u32::MAX)
    };
    Some(status != STATUS_UNAVAILABLE)
}

fn text_key(table: &[u8; GAMEUI_COPY_SIZE], text: &str) -> Result<u32, i32> {
    type TextKeyFn = unsafe extern "C" fn(*mut c_void, *const c_char, *mut u32) -> i32;
    let function = slot(table, GAMEUI_TEXT_KEY_OFFSET);
    let ctx = slot(table, GAMEUI_CTX_OFFSET);
    let Ok(text) = CString::new(text) else {
        return Err(-1);
    };
    if function == 0 || ctx == 0 {
        return Err(-1);
    }
    let mut id = 0u32;
    // SAFETY: the non-null slot holds the host's `text_key`, and all three arguments are live.
    let status = unsafe {
        let function: TextKeyFn = std::mem::transmute(function);
        function(ctx as *mut c_void, text.as_ptr(), &raw mut id)
    };
    if status == STATUS_OK && id != 0 {
        Ok(id)
    } else {
        Err(status)
    }
}

fn text_key_release(table: &[u8; GAMEUI_COPY_SIZE], hash: u32) {
    type TextKeyReleaseFn = unsafe extern "C" fn(*mut c_void, u32) -> i32;
    if hash == 0 {
        return;
    }
    let function = slot(table, GAMEUI_TEXT_KEY_RELEASE_OFFSET);
    let ctx = slot(table, GAMEUI_CTX_OFFSET);
    if function == 0 || ctx == 0 {
        return;
    }
    // SAFETY: validated `vise_gameui_api_v1::text_key_release` slot and non-null host ctx.
    unsafe {
        let release: TextKeyReleaseFn = std::mem::transmute(function);
        let _ = release(ctx as *mut c_void, hash);
    }
}

fn release_key_slice(table: &[u8; GAMEUI_COPY_SIZE], keys: &[u32]) {
    for &key in keys {
        text_key_release(table, key);
    }
}

fn release_words(words: &Words) {
    if let Some(table) = gameui_table() {
        release_key_slice(&table, &words.release_keys());
    }
}

fn acquire_key(
    table: &[u8; GAMEUI_COPY_SIZE],
    acquired: &mut Vec<u32>,
    text: &str,
) -> Result<u32, i32> {
    let id = text_key(table, text)?;
    acquired.push(id);
    Ok(id)
}

fn build_words(lang: Lang, strings: &Strings) -> Result<Words, i32> {
    let table = gameui_table().ok_or(-1)?;
    let mut acquired = Vec::with_capacity(8);
    let res = (|| -> Result<Words, i32> {
        let title = acquire_key(&table, &mut acquired, strings.modal_title)?;
        let confirm_unsaved_title =
            acquire_key(&table, &mut acquired, strings.confirm_unsaved_title)?;
        let exiting_title = acquire_key(&table, &mut acquired, strings.exiting_title)?;
        let save_and_quit = acquire_key(&table, &mut acquired, strings.save_and_quit)?;
        let quit_without_saving = acquire_key(&table, &mut acquired, strings.quit_without_saving)?;
        let cancel = acquire_key(&table, &mut acquired, strings.cancel)?;
        let yes = acquire_key(&table, &mut acquired, strings.yes)?;
        let no = acquire_key(&table, &mut acquired, strings.no)?;
        let choose_body = CString::new(strings.save_alert_body).map_err(|_| -1)?;
        let backdrop_body =
            CString::new(backdrop_body_text(strings.save_alert_body)).map_err(|_| -1)?;
        let unsaved_body = CString::new(strings.modal_body).map_err(|_| -1)?;
        let saving_body = CString::new(strings.saving).map_err(|_| -1)?;
        Ok(Words {
            lang: lang.index(),
            title,
            confirm_unsaved_title,
            exiting_title,
            save_and_quit,
            quit_without_saving,
            cancel,
            yes,
            no,
            choose_body,
            backdrop_body,
            unsaved_body,
            saving_body,
        })
    })();
    if res.is_err() {
        release_key_slice(&table, &acquired);
    }
    res
}

/// Gets the text numbers for `lang`. Script thread only: the host refuses elsewhere.
pub fn sync_words(lang: Lang, strings: &Strings) {
    if !READY.load(Ordering::Acquire) || is_open() {
        return;
    }
    let already_synced = WORDS
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .as_ref()
        .is_some_and(|w| w.lang == lang.index());
    if already_synced {
        return;
    }
    // Build outside the mutex so host FFI calls never hold `WORDS`.
    match build_words(lang, strings) {
        Ok(new) => {
            let old = WORDS
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .replace(new);
            if let Some(old) = old {
                release_words(&old);
            }
            WORDS_FAILED_LANG.store(u8::MAX, Ordering::Release);
            log::line(&format!(
                "NativeQuit: alert: words ready in {}",
                lang.code()
            ));
        }
        Err(status) => {
            let old = WORDS.lock().unwrap_or_else(PoisonError::into_inner).take();
            if let Some(old) = old {
                release_words(&old);
            }
            if WORDS_FAILED_LANG.swap(lang.index(), Ordering::AcqRel) != lang.index() {
                log::line(&format!(
                    "NativeQuit: alert: text_key returned {status}, using the panel until it works"
                ));
            }
        }
    }
}

pub fn is_open() -> bool {
    ALERT.load(Ordering::Acquire) != 0
}

/// Whether `on_hud` has been verified to run on a thread with title TLS (safe to call
/// `page_close` directly). False on external D3D11 overlays (e.g. Frame Generation fallback)
/// or before the first HUD frame has probed.
pub fn hud_can_close_alert() -> bool {
    HUD_TITLE_TLS.load(Ordering::Acquire) == HUD_TLS_YES
}

fn manager(base: usize) -> Option<*mut c_void> {
    if base == 0 {
        return None;
    }
    // SAFETY: `READY` or `ALERT` is only set once this function's code matched. It takes
    // nothing and returns a pointer or null.
    let manager = unsafe {
        let get: ManagerFn = std::mem::transmute(base + MANAGER.rva as usize);
        get()
    };
    (!manager.is_null()).then_some(manager)
}

/// Pushes an alert on top and returns its handle. The one before stays below it.
fn push(title: u32, body: &CStr, buttons: Buttons, picture: u32) -> Option<u64> {
    let base = IMAGE_BASE.load(Ordering::Acquire);
    let Some(manager) = manager(base) else {
        log::line("NativeQuit: alert: the game has no alert manager yet");
        return None;
    };
    // SAFETY: the function's code matched, the manager is not null, and the game copies the
    // body and the buttons during the call.
    let alert = unsafe {
        let show: ShowFn = std::mem::transmute(base + SHOW.rva as usize);
        show(
            manager,
            title,
            body.as_ptr(),
            &raw const buttons,
            0,
            picture,
        )
    };
    (alert != 0).then_some(alert)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum HostCloseOutcome {
    Closed,
    NoTitleTls,
    Unavailable,
}

/// Closes `alert` via VISE's SEH-guarded, TLS-checked `vise_gameui_api_v1::page_close`.
fn try_host_page_close(alert: u64) -> HostCloseOutcome {
    type PageCloseFn = unsafe extern "C" fn(*mut c_void, u64) -> i32;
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
        if current_thread_has_title_tls(&table) == Some(false) {
            HostCloseOutcome::NoTitleTls
        } else {
            // Valid title thread, alert manager gone or already closed.
            HostCloseOutcome::Closed
        }
    } else {
        HostCloseOutcome::Unavailable
    }
}

fn remove_raw_on_title_thread(alert: u64) {
    if alert == 0 {
        return;
    }
    let base = IMAGE_BASE.load(Ordering::Acquire);
    if let Some(manager) = manager(base) {
        // SAFETY: caller is on a title thread, `REMOVE`'s code matched, and the game ignores
        // the handle of an alert that is already gone.
        unsafe {
            let remove: RemoveFn = std::mem::transmute(base + REMOVE.rva as usize);
            remove(manager, alert);
        }
    }
}

fn remove_on_title_thread(alert: u64) {
    if alert == 0 {
        return;
    }
    if try_host_page_close(alert) == HostCloseOutcome::Unavailable {
        remove_raw_on_title_thread(alert);
    }
}

fn picture(background: u8) -> u32 {
    BACKGROUNDS
        .get(usize::from(background))
        .copied()
        .unwrap_or(0)
}

fn snapshot_words() -> Option<Words> {
    WORDS.lock().unwrap_or_else(PoisonError::into_inner).clone()
}

/// Shows the question. Pause Menu thread. Returns `false` when the panel must be used instead.
pub fn show(saves: bool, background: u8) -> bool {
    if !READY.load(Ordering::Acquire) {
        return false;
    }
    close_on_title_thread(); // one that went away unanswered
    let Some(words) = snapshot_words() else {
        return false;
    };
    ALERT_BACKGROUND.store(background, Ordering::Release);
    let buttons = buttons_for(&words, saves);
    let body = if saves {
        &words.choose_body
    } else {
        &words.unsaved_body
    };
    let phase = if saves {
        AlertPhase::AskingThree
    } else {
        AlertPhase::AskingUnsaved
    };
    let Some(alert) = push(words.title, body, buttons, picture(background)) else {
        return false;
    };
    ALERT_PHASE.store(phase as u8, Ordering::Release);
    ALERT.store(alert, Ordering::Release);
    log::line(&format!(
        "NativeQuit: alert: shown, saves={saves} background={background}"
    ));
    true
}

fn backdrop_body_text(body: &str) -> String {
    format!("{body} ")
}

const fn should_remove_replaced_alert(old: u64, new: u64) -> bool {
    old != 0 && old != new
}

/// Replaces the current alert with a new native alert pushed on top before removing the old one,
/// preventing the Pause Menu from flashing between transitions. Title thread only.
fn replace_alert(
    background: u8,
    phase: AlertPhase,
    spec: impl FnOnce(&Words) -> (u32, CString, Buttons),
) -> bool {
    if !READY.load(Ordering::Acquire) {
        return false;
    }
    let Some(words) = snapshot_words() else {
        close_on_title_thread();
        return false;
    };
    let (title, body, buttons) = spec(&words);
    CLOSE_REQUESTED_MS.store(0, Ordering::Release);
    let Some(alert) = push(title, &body, buttons, picture(background)) else {
        close_on_title_thread();
        return false;
    };
    ALERT_PHASE.store(phase as u8, Ordering::Release);
    let old = ALERT.swap(alert, Ordering::AcqRel);
    // The title keys alerts by `(headingHash << 32) | bodyHash`: never remove if handles match.
    if should_remove_replaced_alert(old, alert) {
        remove_on_title_thread(old);
    }
    true
}

/// Replaces the 3-button alert with a buttonless alert keeping the exact same background
/// picture, heading, and body text so they remain visibly dimmed behind the bottom confirmation
/// modal without accepting alert-button input. Title thread only.
pub fn show_backdrop_with_text() -> bool {
    let background = ALERT_BACKGROUND.load(Ordering::Acquire);
    let shown = replace_alert(background, AlertPhase::Answered, |words| {
        (words.title, words.backdrop_body.clone(), Buttons::default())
    });
    if shown {
        log::line("NativeQuit: alert: keeping alert text dimmed behind confirmation modal");
    }
    shown
}

/// Shows a buttonless native alert (background picture, heading, and body text only) so
/// `NativeQuit` can draw its own bottom-right buttons with live dynamic controller/keyboard glyphs.
/// Title thread only. Returns `false` when the panel should open directly over the Pause Menu.
pub fn show_backdrop_only(saves: bool, background: u8) -> bool {
    if !READY.load(Ordering::Acquire) {
        return false;
    }
    close_on_title_thread();
    let Some(words) = snapshot_words() else {
        return false;
    };
    ALERT_BACKGROUND.store(background, Ordering::Release);
    let body = if saves {
        &words.backdrop_body
    } else {
        &words.unsaved_body
    };
    let Some(alert) = push(words.title, body, Buttons::default(), picture(background)) else {
        return false;
    };
    ALERT_PHASE.store(AlertPhase::Answered as u8, Ordering::Release);
    ALERT.store(alert, Ordering::Release);
    log::line(&format!(
        "NativeQuit: alert: shown buttonless backdrop with dynamic buttons, saves={saves} background={background}"
    ));
    true
}

/// Restores the 3-button Save & Quit / Cancel / Quit Without Saving alert in place
/// (pushing it on top before removing the previous alert so the Pause Menu never flashes).
/// Title thread (or HUD thread verified to carry title TLS) only.
pub fn restore_three_button_alert() -> bool {
    let background = ALERT_BACKGROUND.load(Ordering::Acquire);
    let shown = replace_alert(background, AlertPhase::AskingThree, |words| {
        (
            words.title,
            words.choose_body.clone(),
            buttons_for(words, true),
        )
    });
    if shown {
        log::line("NativeQuit: alert: restored three-button exit prompt");
    }
    shown
}

/// Asks for Yes/No confirmation right on the native alert when the drawn bottom modal is not
/// available (for example if the overlay stalled). Title thread only.
pub fn show_confirm_unsaved() -> bool {
    let background = ALERT_BACKGROUND.load(Ordering::Acquire);
    let shown = replace_alert(background, AlertPhase::AskingUnsavedConfirm, |words| {
        (
            words.confirm_unsaved_title,
            words.unsaved_body.clone(),
            buttons_for(words, false),
        )
    });
    if shown {
        log::line("NativeQuit: alert: confirming quit without saving");
    }
    shown
}

/// "EXITING GAME" / "Saving game and then exiting...", until the game closes. Pause Menu thread.
pub fn show_saving(background: Option<u8>) -> bool {
    let background = background.unwrap_or_else(|| ALERT_BACKGROUND.load(Ordering::Acquire));
    let shown = replace_alert(background, AlertPhase::Answered, |words| {
        (
            words.exiting_title,
            words.saving_body.clone(),
            Buttons::default(),
        )
    });
    if shown {
        log::line("NativeQuit: alert: staying up while the game saves");
    }
    shown
}

/// Takes our alert down from a title thread (Pause Menu or script thread).
pub fn close_on_title_thread() {
    CLOSE_REQUESTED_MS.store(0, Ordering::Release);
    ALERT_PHASE.store(AlertPhase::None as u8, Ordering::Release);
    remove_on_title_thread(ALERT.swap(0, Ordering::AcqRel));
}

/// Attempts to close the alert from a non-title thread (`on_hud`, `nq-save-driver`, or
/// shutdown) strictly through VISE's TLS-checked `page_close`. Never invokes raw game code
/// without title TLS; defers to the next title-thread callback when TLS is absent.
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

fn overlay_should_close(requested_ms: u64, now_ms: u64) -> bool {
    requested_ms != 0 && now_ms.saturating_sub(requested_ms) >= CLOSE_ON_OVERLAY_AFTER_MS
}

/// Drains a pending close request on any title thread (`on_tick`, `on_pause_command`,
/// `on_pause_select`).
pub fn drain_pending_close_on_title_thread() {
    if CLOSE_REQUESTED_MS.load(Ordering::Acquire) != 0 {
        close_on_title_thread();
    }
}

/// Probes whether the current `on_hud` OS thread carries title TLS (re-probing automatically
/// if the host switches overlay threads, e.g. to an external D3D11 overlay under Frame Gen),
/// and drains delayed close requests strictly via TLS-checked `page_close`.
pub fn on_hud_frame(now_ms: u64) {
    if READY.load(Ordering::Acquire) {
        // SAFETY: `GetCurrentThreadId` reads the calling thread's TEB ID with no side effects.
        let tid = unsafe { GetCurrentThreadId() };
        let prev_tid = HUD_TITLE_TLS_TID.load(Ordering::Relaxed);
        if tid != prev_tid || HUD_TITLE_TLS.load(Ordering::Acquire) == HUD_TLS_UNKNOWN {
            if let Some(table) = gameui_table() {
                if let Some(has_tls) = current_thread_has_title_tls(&table) {
                    let state = if has_tls { HUD_TLS_YES } else { HUD_TLS_NO };
                    let prev_state = HUD_TITLE_TLS.swap(state, Ordering::AcqRel);
                    HUD_TITLE_TLS_TID.store(tid, Ordering::Release);
                    if !has_tls && prev_state != HUD_TLS_NO {
                        log::line(
                            "NativeQuit: alert: HUD thread has no title TLS; skipping buttonless overlays",
                        );
                    }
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

/// Whether a question is up and waits for its answer.
pub fn is_asking() -> bool {
    is_open()
        && matches!(
            AlertPhase::from_u8(ALERT_PHASE.load(Ordering::Acquire)),
            AlertPhase::AskingThree | AlertPhase::AskingUnsaved | AlertPhase::AskingUnsavedConfirm
        )
}

/// Which button of `alert` this event reports, if any.
fn pressed_button(event: usize, alert: u64) -> Option<u32> {
    let about = read_at::<u64>(event.checked_add(0x18)?)? as usize;
    if about == 0 || read_at::<u64>(about.checked_add(8)?)? != alert {
        return None;
    }
    read_at::<u32>(about.checked_add(0x10)?)
}

unsafe extern "C" fn on_answer(event: *mut c_void) {
    // Read before the game handles the event, which may free it.
    let alert = ALERT.load(Ordering::Acquire);
    let phase = AlertPhase::from_u8(ALERT_PHASE.load(Ordering::Acquire));
    let button = if alert == 0
        || !matches!(
            phase,
            AlertPhase::AskingThree | AlertPhase::AskingUnsaved | AlertPhase::AskingUnsavedConfirm
        ) {
        None
    } else {
        pressed_button(event as usize, alert)
    };
    let original = ORIGINAL.load(Ordering::Acquire);
    if original != 0 {
        // SAFETY: the host wrote the way to the original function before the hook went live.
        unsafe {
            let original: AnswerFn = std::mem::transmute(original);
            original(event);
        }
    }
    let Some(button) = button else {
        return;
    };
    let Some(choice) = choice_for(button, phase) else {
        log::line(&format!("NativeQuit: alert: button 0x{button:08X} ignored"));
        return;
    };
    // Latch answered before invoking the callback so a duplicate event cannot re-enter.
    ALERT_PHASE.store(AlertPhase::Answered as u8, Ordering::Release);
    log::line(&format!("NativeQuit: alert: answered {choice:?}"));
    let cb = ON_CHOICE.load(Ordering::Acquire);
    if cb != 0 {
        // SAFETY: `ON_CHOICE` is only populated with a valid `ChoiceCallbackFn` in `install`.
        let on_choice: ChoiceCallbackFn = unsafe { std::mem::transmute(cb) };
        on_choice(choice);
    } else if choice == AlertChoice::Cancel {
        close_on_title_thread();
    }
}

#[cfg(test)]
mod tests {
    use std::ffi::CString;

    use super::{
        backdrop_body_text, buttons_for, choice_for, gameui_header_valid, hud_can_close_alert,
        overlay_should_close, pressed_button, read_at, set_hud_title_tls_for_test,
        should_remove_replaced_alert, site_matches, AlertChoice, AlertPhase, Buttons, HookDesc,
        Site, Words, GAMEUI_AVAILABLE_OFFSET, GAMEUI_COPY_SIZE, GAMEUI_EXPECTED_VERSION,
        GAMEUI_VERSION_OFFSET, PRESSED_A, PRESSED_B, PRESSED_X,
    };

    fn words() -> Words {
        Words {
            lang: 0,
            title: 1,
            confirm_unsaved_title: 98,
            exiting_title: 99,
            save_and_quit: 2,
            quit_without_saving: 3,
            cancel: 4,
            yes: 5,
            no: 6,
            choose_body: CString::from(c"choose"),
            backdrop_body: CString::from(c"choose "),
            unsaved_body: CString::from(c"unsaved"),
            saving_body: CString::from(c"saving"),
        }
    }

    #[test]
    fn layouts_match_the_game_and_the_host() {
        assert_eq!(size_of::<Buttons>(), 0x18);
        assert_eq!(size_of::<HookDesc>(), 48);
    }

    #[test]
    fn each_button_label_leads_to_its_own_choice() {
        let three = buttons_for(&words(), true);
        assert_eq!(three.text, [2, 4, 3, 0, 0]);
        assert_eq!(
            choice_for(PRESSED_A, AlertPhase::AskingThree),
            Some(AlertChoice::SaveAndQuit)
        );
        assert_eq!(
            choice_for(PRESSED_B, AlertPhase::AskingThree),
            Some(AlertChoice::Cancel)
        );
        assert_eq!(
            choice_for(PRESSED_X, AlertPhase::AskingThree),
            Some(AlertChoice::ConfirmUnsaved)
        );

        let two = buttons_for(&words(), false);
        assert_eq!(two.text, [5, 6, 0, 0, 0]);
        assert_eq!(
            choice_for(PRESSED_A, AlertPhase::AskingUnsaved),
            Some(AlertChoice::QuitWithoutSaving)
        );
        assert_eq!(
            choice_for(PRESSED_B, AlertPhase::AskingUnsaved),
            Some(AlertChoice::Cancel)
        );
        assert_eq!(choice_for(PRESSED_X, AlertPhase::AskingUnsaved), None);
        assert_eq!(
            choice_for(PRESSED_A, AlertPhase::AskingUnsavedConfirm),
            Some(AlertChoice::QuitWithoutSaving)
        );
        assert_eq!(
            choice_for(PRESSED_B, AlertPhase::AskingUnsavedConfirm),
            Some(AlertChoice::BackToThree)
        );
        assert_eq!(
            choice_for(PRESSED_X, AlertPhase::AskingUnsavedConfirm),
            None
        );
        assert_eq!(choice_for(PRESSED_A, AlertPhase::Answered), None);
        assert_eq!(choice_for(0, AlertPhase::AskingThree), None);
    }

    #[test]
    fn the_overlay_closes_only_when_the_script_thread_did_not() {
        assert!(!overlay_should_close(0, 10_000));
        assert!(!overlay_should_close(1_000, 1_499));
        assert!(overlay_should_close(1_000, 1_500));
    }

    #[test]
    fn unreadable_addresses_are_refused_without_faulting() {
        assert_eq!(read_at::<u64>(0), None);
        assert_eq!(read_at::<u64>(8), None);
        assert_eq!(pressed_button(8, 1), None);
        assert_eq!(pressed_button(usize::MAX, 1), None);
    }

    #[test]
    fn only_a_press_on_our_alert_is_read() {
        let about: [u64; 3] = [0, 77, u64::from(PRESSED_X)];
        let event: [u64; 4] = [0, 0, 0, about.as_ptr() as u64];
        let event = event.as_ptr() as usize;
        assert_eq!(pressed_button(event, 77), Some(PRESSED_X));
        assert_eq!(pressed_button(event, 78), None);
    }

    #[test]
    fn a_site_must_match_every_byte_and_fit_the_image() {
        let image = [7u8; 32];
        let base = image.as_ptr() as usize;
        let mut site = Site {
            rva: 16,
            code: [7; 16],
        };
        assert!(site_matches(base, 32, &site));
        assert!(!site_matches(base, 31, &site));
        site.code[15] = 8;
        assert!(!site_matches(base, 32, &site));
    }

    #[test]
    fn release_keys_includes_all_eight_acquired_keys() {
        let w = words();
        assert_eq!(w.release_keys(), [1, 98, 99, 2, 3, 4, 5, 6]);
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

        let mut bad_ver = table;
        bad_ver[GAMEUI_VERSION_OFFSET..GAMEUI_VERSION_OFFSET + 4]
            .copy_from_slice(&2u32.to_ne_bytes());
        assert!(!gameui_header_valid(&bad_ver));

        let mut unavail = table;
        unavail[GAMEUI_AVAILABLE_OFFSET..GAMEUI_AVAILABLE_OFFSET + 4]
            .copy_from_slice(&0u32.to_ne_bytes());
        assert!(!gameui_header_valid(&unavail));

        let mut short = table;
        short[0..4].copy_from_slice(&((GAMEUI_COPY_SIZE - 8) as u32).to_ne_bytes());
        assert!(!gameui_header_valid(&short));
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
    fn backdrop_body_differs_from_choose_body_and_replace_skips_same_handle() {
        let choose = "Save your progress before exiting, or quit without saving.";
        let backdrop = backdrop_body_text(choose);
        assert_ne!(backdrop, choose);
        assert!(backdrop.starts_with(choose));
        assert_eq!(backdrop.trim_end(), choose);
        assert!(!should_remove_replaced_alert(0, 42));
        assert!(!should_remove_replaced_alert(42, 42));
        assert!(should_remove_replaced_alert(41, 42));
    }
}
