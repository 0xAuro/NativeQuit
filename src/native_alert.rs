//! Asks the quit question on the game's own full-screen alert.
//!
//! Once the player chose to leave, the alert stays up to the end, without buttons while the
//! game saves. The host offers the same alert (`page_show`), but it wants at least one button,
//! so the game's functions are called directly. They are used only when their code matches byte
//! for byte; otherwise the drawn panel is shown.
//!
//! How to show the alert and read its answer comes from Just Quit (Chadwick2332) and Extras
//! Menu (Vausito), the background list from VISE (letilav0). All MIT, see `THIRD-PARTY.txt`.

use std::ffi::{c_char, c_void, CString};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicU8, AtomicUsize, Ordering};
use std::sync::{Mutex, PoisonError};

use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleA, GetProcAddress};

use crate::lang::{Lang, Strings};
use crate::log;

#[link(name = "kernel32")]
extern "system" {
    fn GetCurrentProcess() -> *mut c_void;
    fn ReadProcessMemory(
        process: *mut c_void,
        address: *const c_void,
        buffer: *mut c_void,
        size: usize,
        read: *mut usize,
    ) -> i32;
}

const STATUS_OK: i32 = 0;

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
    QuitWithoutSaving,
    Cancel,
}

/// Text numbers the game resolves to our words, and the body it reads directly.
#[derive(Clone, Copy)]
struct Words {
    lang: u8,
    title: u32,
    /// Shows as nothing, or is the title again when the host has no key for a space.
    blank: u32,
    save_and_quit: u32,
    quit_without_saving: u32,
    cancel: u32,
    yes: u32,
    no: u32,
    body: &'static std::ffi::CStr,
    saving_body: &'static std::ffi::CStr,
}

static IMAGE_BASE: AtomicUsize = AtomicUsize::new(0);
static IMAGE_SIZE: AtomicU64 = AtomicU64::new(0);
static INSTALL_TRIED: AtomicBool = AtomicBool::new(false);
static READY: AtomicBool = AtomicBool::new(false);
static HOOK: Mutex<Option<HookHandle>> = Mutex::new(None);
static ORIGINAL: AtomicUsize = AtomicUsize::new(0);
static ON_CHOICE: Mutex<Option<fn(AlertChoice)>> = Mutex::new(None);
static WORDS: Mutex<Option<Words>> = Mutex::new(None);
static WORDS_FAILED_LANG: AtomicU8 = AtomicU8::new(u8::MAX);
/// The alert on screen, or 0.
static ALERT: AtomicU64 = AtomicU64::new(0);
/// Whether that alert offers to save first.
static ALERT_SAVES: AtomicBool = AtomicBool::new(false);
/// The question was answered: the alert stays up until the game closes, or the save fails.
static ANSWERED: AtomicBool = AtomicBool::new(false);
/// When `request_close` was called, or 0.
static CLOSE_REQUESTED_MS: AtomicU64 = AtomicU64::new(0);
/// How long the overlay leaves a requested close to the script thread, which is stopped while
/// the game is paused.
const CLOSE_ON_OVERLAY_AFTER_MS: u64 = 500;
static ALERT_BACKGROUND: AtomicU8 = AtomicU8::new(0);

/// Copies `T` out of this process without faulting on an address that is gone.
fn read_at<T: Copy + Default>(address: usize) -> Option<T> {
    if address == 0 {
        return None;
    }
    let mut value = T::default();
    let mut read = 0usize;
    // SAFETY: the buffer is a live `T` of the size given, and the call reports an unreadable
    // source instead of faulting. Only used with plain integers and byte arrays.
    let ok = unsafe {
        ReadProcessMemory(
            GetCurrentProcess(),
            address as *const c_void,
            (&raw mut value).cast(),
            size_of::<T>(),
            &raw mut read,
        )
    };
    (ok != 0 && read == size_of::<T>()).then_some(value)
}

fn site_matches(base: usize, image_size: u64, site: &Site) -> bool {
    u64::from(site.rva) + 16 <= image_size
        && read_at::<[u8; 16]>(base + site.rva as usize) == Some(site.code)
}

fn choice_for(action: u32, saves: bool) -> Option<AlertChoice> {
    match (action, saves) {
        (PRESSED_A, true) => Some(AlertChoice::SaveAndQuit),
        (PRESSED_A, false) | (PRESSED_X, true) => Some(AlertChoice::QuitWithoutSaving),
        (PRESSED_B, _) => Some(AlertChoice::Cancel),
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

/// Checks the game's functions and hooks the one that receives the answer. Tried once, as soon
/// as the image is known.
///
/// # Safety
/// `host_ctx` and `register` must come from the active host table.
pub unsafe fn install(
    host_ctx: *mut c_void,
    register: Option<RegisterHookFn>,
    on_choice: fn(AlertChoice),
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
    *ON_CHOICE.lock().unwrap_or_else(PoisonError::into_inner) = Some(on_choice);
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
        log::line(&format!(
            "NativeQuit: alert: register_hook returned {status}, using the panel"
        ));
        return;
    }
    *HOOK.lock().unwrap_or_else(PoisonError::into_inner) = Some(handle);
    READY.store(true, Ordering::Release);
    log::line("NativeQuit: alert: ready");
}

/// Takes the alert down and removes the hook.
///
/// # Safety
/// `host_ctx` and `unregister` must come from the host table `install` was given.
pub unsafe fn uninstall(host_ctx: *mut c_void, unregister: Option<UnregisterHookFn>) {
    close();
    READY.store(false, Ordering::Release);
    let handle = HOOK.lock().unwrap_or_else(PoisonError::into_inner).take();
    if let (Some(handle), Some(unregister)) = (handle, unregister) {
        // SAFETY: the caller vouches for the host, and `handle` came from its `register_hook`.
        let status = unsafe { unregister(host_ctx, handle) };
        if status != STATUS_OK {
            log::line(&format!(
                "NativeQuit: alert: unregister_hook returned {status}"
            ));
        }
    }
    *WORDS.lock().unwrap_or_else(PoisonError::into_inner) = None;
    WORDS_FAILED_LANG.store(u8::MAX, Ordering::Release);
    INSTALL_TRIED.store(false, Ordering::Release);
}

const GAMEUI_CTX_OFFSET: usize = 16;
const GAMEUI_TEXT_KEY_OFFSET: usize = 464;
const GAMEUI_COPY_SIZE: usize = GAMEUI_TEXT_KEY_OFFSET + 8;

/// Copies the start of the host's game UI table, up to `text_key`.
fn gameui_table() -> Option<[u8; GAMEUI_COPY_SIZE]> {
    type GetGameUiApiFn = unsafe extern "C" fn(*mut c_void, u32) -> i32;
    let mut table = [0u8; GAMEUI_COPY_SIZE];
    // SAFETY: `vise_core_get_gameui_api` has this signature and writes at most the size given.
    let copied = unsafe {
        let module = GetModuleHandleA(c"vise_core.dll".as_ptr().cast());
        if module.is_null() {
            return None;
        }
        let proc = GetProcAddress(module, c"vise_core_get_gameui_api".as_ptr().cast())?;
        let get: GetGameUiApiFn = std::mem::transmute(proc);
        get(table.as_mut_ptr().cast(), GAMEUI_COPY_SIZE as u32)
    };
    let filled = u32::from_ne_bytes([table[0], table[1], table[2], table[3]]) as usize;
    (copied != 0 && filled >= GAMEUI_COPY_SIZE).then_some(table)
}

fn slot(table: &[u8; GAMEUI_COPY_SIZE], offset: usize) -> usize {
    let mut bytes = [0u8; 8];
    bytes.copy_from_slice(&table[offset..offset + 8]);
    usize::from_ne_bytes(bytes)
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

fn build_words(lang: Lang, strings: &Strings) -> Result<Words, i32> {
    let table = gameui_table().ok_or(-1)?;
    // The game copies these, but one leaked pair per language change is simpler than an owner.
    let leak = |text: &str| -> Result<&'static std::ffi::CStr, i32> {
        let text = CString::new(text).map_err(|_| -1)?;
        Ok(Box::leak(text.into_boxed_c_str()))
    };
    let title = text_key(&table, strings.modal_title)?;
    let blank = text_key(&table, " ").unwrap_or_else(|status| {
        log::line(&format!(
            "NativeQuit: alert: no key for a blank title ({status}), keeping the title"
        ));
        title
    });
    Ok(Words {
        lang: lang.index(),
        title,
        blank,
        save_and_quit: text_key(&table, strings.save_and_quit)?,
        quit_without_saving: text_key(&table, strings.quit_without_saving)?,
        cancel: text_key(&table, strings.cancel)?,
        yes: text_key(&table, strings.yes)?,
        no: text_key(&table, strings.no)?,
        body: leak(strings.modal_body)?,
        saving_body: leak(strings.saving)?,
    })
}

/// Gets the text numbers for `lang`. Script thread only: the host refuses elsewhere.
pub fn sync_words(lang: Lang, strings: &Strings) {
    if !READY.load(Ordering::Acquire) {
        return;
    }
    let mut words = WORDS.lock().unwrap_or_else(PoisonError::into_inner);
    if words.as_ref().is_some_and(|w| w.lang == lang.index()) {
        return;
    }
    match build_words(lang, strings) {
        Ok(new) => {
            *words = Some(new);
            WORDS_FAILED_LANG.store(u8::MAX, Ordering::Release);
            log::line(&format!(
                "NativeQuit: alert: words ready in {}",
                lang.code()
            ));
        }
        Err(status) => {
            *words = None;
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
fn push(title: u32, body: &'static std::ffi::CStr, buttons: Buttons, picture: u32) -> Option<u64> {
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

fn remove(alert: u64) {
    if alert == 0 {
        return;
    }
    let base = IMAGE_BASE.load(Ordering::Acquire);
    if let Some(manager) = manager(base) {
        // SAFETY: the function's code matched, the manager is not null, and the game ignores
        // the handle of an alert that is already gone.
        unsafe {
            let remove: RemoveFn = std::mem::transmute(base + REMOVE.rva as usize);
            remove(manager, alert);
        }
    }
}

fn picture(background: u8) -> u32 {
    BACKGROUNDS
        .get(usize::from(background))
        .copied()
        .unwrap_or(0)
}

/// Shows the question. Pause Menu thread. Returns `false` when the panel must be used instead.
pub fn show(saves: bool, background: u8) -> bool {
    if !READY.load(Ordering::Acquire) {
        return false;
    }
    close(); // one that went away unanswered
    let Some(words) = *WORDS.lock().unwrap_or_else(PoisonError::into_inner) else {
        return false;
    };
    ALERT_SAVES.store(saves, Ordering::Release);
    ALERT_BACKGROUND.store(background, Ordering::Release);
    let buttons = buttons_for(&words, saves);
    let Some(alert) = push(words.title, words.body, buttons, picture(background)) else {
        return false;
    };
    ALERT.store(alert, Ordering::Release);
    log::line(&format!(
        "NativeQuit: alert: shown, saves={saves} background={background}"
    ));
    true
}

/// Replaces the question, if there is one, with an alert without buttons. Returns `false` when
/// there is no alert to stay on.
fn stay_up(background: u8, text: impl FnOnce(&Words) -> (u32, &'static std::ffi::CStr)) -> bool {
    if !READY.load(Ordering::Acquire) {
        return false;
    }
    let Some(words) = *WORDS.lock().unwrap_or_else(PoisonError::into_inner) else {
        close();
        return false;
    };
    let (title, body) = text(&words);
    CLOSE_REQUESTED_MS.store(0, Ordering::Release);
    ANSWERED.store(true, Ordering::Release);
    // The new alert goes up before the old one comes down, so the menu does not show between.
    let Some(alert) = push(title, body, Buttons::default(), picture(background)) else {
        close();
        return false;
    };
    remove(ALERT.swap(alert, Ordering::AcqRel));
    true
}

/// "Saving", until the game closes. Pause Menu thread.
pub fn show_saving(background: Option<u8>) -> bool {
    let background = background.unwrap_or_else(|| ALERT_BACKGROUND.load(Ordering::Acquire));
    let shown = stay_up(background, |words| (words.save_and_quit, words.saving_body));
    if shown {
        log::line("NativeQuit: alert: staying up while the game saves");
    }
    shown
}

/// Only the picture, behind the panel that asks for confirmation. Pause Menu thread.
fn show_backdrop() {
    let background = ALERT_BACKGROUND.load(Ordering::Acquire);
    // The game keys the alert by its body: a space has a key, an empty text has none.
    if stay_up(background, |words| (words.blank, c" ")) {
        log::line("NativeQuit: alert: picture kept behind the panel");
    }
}

/// Takes our alert down, if there is one.
pub fn close() {
    CLOSE_REQUESTED_MS.store(0, Ordering::Release);
    ANSWERED.store(false, Ordering::Release);
    remove(ALERT.swap(0, Ordering::AcqRel));
}

/// Asks for `close` from any thread. See `on_script_tick` and `on_hud_frame`.
pub fn request_close(now_ms: u64) {
    if is_open() {
        CLOSE_REQUESTED_MS.store(now_ms.max(1), Ordering::Release);
    }
}

fn overlay_should_close(requested_ms: u64, now_ms: u64) -> bool {
    requested_ms != 0 && now_ms.saturating_sub(requested_ms) >= CLOSE_ON_OVERLAY_AFTER_MS
}

pub fn on_script_tick() {
    if CLOSE_REQUESTED_MS.load(Ordering::Acquire) != 0 {
        close();
    }
}

/// The host accepts its own alert calls on this thread too (its `page_poll` answered there).
pub fn on_hud_frame(now_ms: u64) {
    if overlay_should_close(CLOSE_REQUESTED_MS.load(Ordering::Acquire), now_ms) {
        close();
    }
}

/// The state `show_backdrop` leaves, without a game.
#[cfg(test)]
pub fn pretend_backdrop() {
    ALERT.store(1, Ordering::Release);
    ANSWERED.store(true, Ordering::Release);
}

/// Whether a question is up and waits for its answer.
pub fn is_asking() -> bool {
    is_open() && !ANSWERED.load(Ordering::Acquire)
}

/// With three choices, one press of the third would lose progress without a word. With two, the
/// alert is that warning already.
pub fn needs_confirmation(choice: AlertChoice, saves: bool) -> bool {
    saves && choice == AlertChoice::QuitWithoutSaving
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
    let button = if alert == 0 || ANSWERED.load(Ordering::Acquire) {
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
    let Some(choice) = choice_for(button, ALERT_SAVES.load(Ordering::Acquire)) else {
        log::line(&format!("NativeQuit: alert: button 0x{button:08X} ignored"));
        return;
    };
    log::line(&format!("NativeQuit: alert: answered {choice:?}"));
    match choice {
        AlertChoice::Cancel => close(),
        // The panel asks once more, over the picture.
        _ if needs_confirmation(choice, ALERT_SAVES.load(Ordering::Acquire)) => show_backdrop(),
        // Stays up under the fade to black, and takes no other answer.
        AlertChoice::QuitWithoutSaving => ANSWERED.store(true, Ordering::Release),
        AlertChoice::SaveAndQuit => {
            let _ = show_saving(None);
        }
    }
    let on_choice = *ON_CHOICE.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(on_choice) = on_choice {
        on_choice(choice);
    }
}

#[cfg(test)]
mod tests {
    use super::{
        buttons_for, choice_for, needs_confirmation, overlay_should_close, pressed_button, read_at,
        site_matches, AlertChoice, Buttons, HookDesc, Site, Words, PRESSED_A, PRESSED_B, PRESSED_X,
    };

    fn words() -> Words {
        Words {
            lang: 0,
            title: 1,
            blank: 99,
            save_and_quit: 2,
            quit_without_saving: 3,
            cancel: 4,
            yes: 5,
            no: 6,
            body: c"body",
            saving_body: c"saving",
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
        assert_eq!(choice_for(PRESSED_A, true), Some(AlertChoice::SaveAndQuit));
        assert_eq!(choice_for(PRESSED_B, true), Some(AlertChoice::Cancel));
        assert_eq!(
            choice_for(PRESSED_X, true),
            Some(AlertChoice::QuitWithoutSaving)
        );

        let two = buttons_for(&words(), false);
        assert_eq!(two.text, [5, 6, 0, 0, 0]);
        assert_eq!(
            choice_for(PRESSED_A, false),
            Some(AlertChoice::QuitWithoutSaving)
        );
        assert_eq!(choice_for(PRESSED_B, false), Some(AlertChoice::Cancel));
        assert_eq!(choice_for(PRESSED_X, false), None);
        assert_eq!(choice_for(0, true), None);
    }

    #[test]
    fn only_leaving_without_the_offered_save_is_confirmed() {
        assert!(needs_confirmation(AlertChoice::QuitWithoutSaving, true));
        assert!(!needs_confirmation(AlertChoice::QuitWithoutSaving, false));
        assert!(!needs_confirmation(AlertChoice::SaveAndQuit, true));
        assert!(!needs_confirmation(AlertChoice::Cancel, true));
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
}
