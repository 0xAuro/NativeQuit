//! State machine, gamepad/mouse/keyboard input, and clean exit logic for the Quit Game modal.

use std::ffi::c_void;
use std::io::Write;
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicIsize, AtomicU64, AtomicU8, Ordering};
use std::sync::{Mutex, OnceLock, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use windows_sys::core::BOOL;
use windows_sys::Win32::Foundation::{HWND, LPARAM, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::ScreenToClient;
use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleA, GetProcAddress};
use windows_sys::Win32::System::Threading::{
    ExitProcess, GetCurrentProcess, GetCurrentProcessId, TerminateProcess,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP,
    VK_CONTROL, VK_LBUTTON, VK_MENU,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetAncestor, GetClientRect, GetCursorPos, GetForegroundWindow, GetWindowLongW,
    GetWindowRect, GetWindowThreadProcessId, IsIconic, IsWindow, IsWindowVisible, PostMessageW,
    GA_ROOTOWNER, GWL_EXSTYLE, GWL_STYLE, SC_CLOSE, WM_CLOSE, WM_SYSCOMMAND, WS_CHILD,
    WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TRANSPARENT, WS_MINIMIZE,
};

use crate::log;

const VK_BACK: u32 = 0x08;
const VK_RETURN: u32 = 0x0D;
const VK_ESCAPE: u32 = 0x1B;
const VK_SPACE: u32 = 0x20;
const VK_LEFT: u32 = 0x25;
const VK_UP: u32 = 0x26;
const VK_RIGHT: u32 = 0x27;
const VK_DOWN: u32 = 0x28;
const VK_A: u32 = 0x41;
const VK_D: u32 = 0x44;
const VK_S: u32 = 0x53;
const VK_W: u32 = 0x57;

const XINPUT_DPAD_LEFT: u16 = 0x0004;
const XINPUT_DPAD_RIGHT: u16 = 0x0008;
const XINPUT_A: u16 = 0x1000;
const XINPUT_B: u16 = 0x2000;
const XINPUT_X: u16 = 0x4000;
const STICK_DEADZONE: i16 = 14_000;

const SDL_BUTTON_SOUTH: i32 = 0;
const SDL_BUTTON_EAST: i32 = 1;
const SDL_BUTTON_WEST: i32 = 2;
const SDL_BUTTON_DPAD_LEFT: i32 = 13;
const SDL_BUTTON_DPAD_RIGHT: i32 = 14;
const SDL_AXIS_LEFTX: i32 = 0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModalButton {
    Cancel,
    Quit,
    /// Only offered next to a `Quit` that saves first.
    QuitWithoutSaving,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModalAction {
    Left,
    Right,
    Confirm,
    Cancel,
    QuitWithoutSaving,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModalOutcome {
    None,
    Close,
    Quit,
    QuitWithoutSaving,
}

/// The host's key events and the keyboard poller both report the same press.
const SAME_MOVE_MS: u64 = 90;

#[derive(Clone, Copy, Debug)]
pub struct QuitModalState {
    pub selected: ModalButton,
    /// The panel offers save and quit, quit without saving, and cancel. Accept then takes
    /// the selected choice. Otherwise it is a yes or no question.
    pub choices: bool,
    pending_outcome: ModalOutcome,
    last_move: Option<(ModalAction, u64)>,
}

impl QuitModalState {
    pub const fn new() -> Self {
        Self {
            selected: ModalButton::Cancel,
            choices: false,
            pending_outcome: ModalOutcome::None,
            last_move: None,
        }
    }

    pub fn open(&mut self, choices: bool) {
        *self = Self::new();
        self.choices = choices;
        if choices {
            self.selected = ModalButton::Quit;
        }
    }

    pub fn apply(&mut self, action: ModalAction, now_ms: u64) {
        match action {
            ModalAction::Left | ModalAction::Right if self.choices => self.step(action, now_ms),
            // Direct native confirmation: Accept (A/Cross/B/Enter) quits, Cancel (B/Circle/A/Esc) closes.
            ModalAction::Left => self.selected = ModalButton::Quit,
            ModalAction::Right => self.selected = ModalButton::Cancel,
            ModalAction::Confirm if self.choices => self.choose(self.selected),
            ModalAction::Confirm => self.choose(ModalButton::Quit),
            ModalAction::Cancel => self.choose(ModalButton::Cancel),
            ModalAction::QuitWithoutSaving if self.choices => {
                self.choose(ModalButton::QuitWithoutSaving);
            }
            ModalAction::QuitWithoutSaving => {}
        }
    }

    /// Takes a choice directly, as a mouse click does.
    pub fn choose(&mut self, button: ModalButton) {
        self.selected = button;
        self.pending_outcome = match button {
            ModalButton::Cancel => ModalOutcome::Close,
            ModalButton::Quit => ModalOutcome::Quit,
            ModalButton::QuitWithoutSaving => ModalOutcome::QuitWithoutSaving,
        };
    }

    /// On screen, from left to right: quit without saving, save and quit, cancel.
    /// Directional input only switches between quit without saving and save and quit;
    /// cancel is always triggered directly via Back/Esc or mouse click.
    fn step(&mut self, action: ModalAction, now_ms: u64) {
        if let Some((last, at)) = self.last_move {
            if last == action && now_ms.saturating_sub(at) < SAME_MOVE_MS {
                return;
            }
        }
        self.last_move = Some((action, now_ms));
        self.selected = match action {
            ModalAction::Left => ModalButton::QuitWithoutSaving,
            ModalAction::Right => ModalButton::Quit,
            _ => self.selected,
        };
    }

    pub fn take_outcome(&mut self) -> ModalOutcome {
        let out = self.pending_outcome;
        self.pending_outcome = ModalOutcome::None;
        out
    }
}

pub fn action_from_vk(vk_code: u32) -> Option<ModalAction> {
    match vk_code {
        VK_LEFT | VK_UP | VK_A | VK_W => Some(ModalAction::Left),
        VK_RIGHT | VK_DOWN | VK_D | VK_S => Some(ModalAction::Right),
        VK_RETURN | VK_SPACE => Some(ModalAction::Confirm),
        VK_ESCAPE | VK_BACK => Some(ModalAction::Cancel),
        _ => None,
    }
}

const POLLED_VKS: &[u32] = &[
    VK_LEFT, VK_UP, VK_RIGHT, VK_DOWN, VK_A, VK_W, VK_D, VK_S, VK_RETURN, VK_SPACE, VK_ESCAPE,
    VK_BACK,
];

fn foreground_own_window() -> Option<HWND> {
    // SAFETY: `GetForegroundWindow`, `GetWindowThreadProcessId`, and `GetCurrentProcessId`
    // operate on OS window handles and local stack variables without transferring ownership.
    unsafe {
        let fg = GetForegroundWindow();
        if fg.is_null() {
            return None;
        }
        let mut win_pid: u32 = 0;
        GetWindowThreadProcessId(fg, &raw mut win_pid);
        (win_pid == GetCurrentProcessId()).then_some(fg)
    }
}

const fn is_overlay_ex_style(ex_style: u32) -> bool {
    const OVERLAY_MASK: u32 = WS_EX_TOOLWINDOW | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE;
    (ex_style & OVERLAY_MASK) != 0
}

/// Decides whether modal input should be accepted when another window sits in front of the
/// game (for example a fullscreen upscaler, frame-gen wrapper, or click-through HUD overlay).
/// Alt-Tabbing away to an unrelated desktop window stays blocked, as does any minimized state.
const fn is_modal_input_focused(
    own_foreground: bool,
    fg_hwnd: isize,
    opened_fg: isize,
    fg_is_overlay: bool,
    game_visible_unminimized: bool,
) -> bool {
    if own_foreground {
        return true;
    }
    if !game_visible_unminimized {
        return false;
    }
    fg_hwnd == 0 || fg_is_overlay || (opened_fg != 0 && fg_hwnd == opened_fg)
}

fn game_window_visible_unminimized() -> bool {
    let Some(hwnd) = find_game_window() else {
        return false;
    };
    // SAFETY: `IsWindowVisible` and `IsIconic` are read-only Win32 window state queries.
    unsafe { IsWindowVisible(hwnd) != 0 && IsIconic(hwnd) == 0 }
}

/// Returns `(own_foreground, input_allowed, current_fg_hwnd)` for modal keyboard/gamepad polling.
fn modal_input_focus_state(opened_fg: isize) -> (bool, bool, isize) {
    if let Some(own) = foreground_own_window() {
        return (true, true, own as isize);
    }
    // SAFETY: read-only Win32 foreground window and extended style queries.
    let (fg_raw, fg_is_overlay) = unsafe {
        let fg = GetForegroundWindow();
        if fg.is_null() {
            (0isize, false)
        } else {
            let ex = GetWindowLongW(fg, GWL_EXSTYLE) as u32;
            (fg as isize, is_overlay_ex_style(ex))
        }
    };
    let visible = game_window_visible_unminimized();
    let allowed = is_modal_input_focused(false, fg_raw, opened_fg, fg_is_overlay, visible);
    (false, allowed, fg_raw)
}

/// Captures an external foreground window handle if the modal was opened while the game window
/// was visible behind a fullscreen scaling or overlay wrapper.
fn capture_open_external_fg() -> isize {
    if foreground_own_window().is_some() || !game_window_visible_unminimized() {
        return 0;
    }
    // SAFETY: `GetForegroundWindow` returns the current top-level foreground HWND or null.
    unsafe { GetForegroundWindow() as isize }
}

/// Fallback Win32 keyboard poller so keyboard navigation still works on hosts where VISE
/// `register_key` events are suppressed or intercepted.
pub struct KeyboardPoller {
    prev_mask: u16,
    was_ready: bool,
    opened_fg: isize,
    ignore_until: Option<Instant>,
}

impl KeyboardPoller {
    pub const fn new() -> Self {
        Self {
            prev_mask: 0,
            was_ready: false,
            opened_fg: 0,
            ignore_until: None,
        }
    }

    /// Samples tracked virtual keys and reports `(mask, ready)`.
    /// `ready` is `false` when the game window is not effectively focused or while `Ctrl`/`Alt`
    /// is held so shortcuts like `Alt+Enter` (fullscreen toggle) never confirm or navigate the modal.
    fn sample_state(&self) -> (u16, bool) {
        let (_, allowed, _) = modal_input_focus_state(self.opened_fg);
        if !allowed {
            return (0, false);
        }
        // SAFETY: `GetAsyncKeyState` only reads instantaneous virtual-key state.
        unsafe {
            let mods_down = ((GetAsyncKeyState(i32::from(VK_MENU)) as u16 & 0x8000) != 0)
                || ((GetAsyncKeyState(i32::from(VK_CONTROL)) as u16 & 0x8000) != 0);
            let mut mask = 0u16;
            for (i, &vk) in POLLED_VKS.iter().enumerate() {
                if (GetAsyncKeyState(vk as i32) as u16 & 0x8000) != 0 {
                    mask |= 1u16 << i;
                }
            }
            (mask, !mods_down)
        }
    }

    /// Snapshots keyboard state on modal open and returns whether a confirm key
    /// (`Enter` or `Space`) is currently held.
    pub fn reset_on_open(&mut self) -> bool {
        self.opened_fg = capture_open_external_fg();
        let (mask, ready) = self.sample_state();
        self.prev_mask = mask;
        self.was_ready = ready;
        self.ignore_until = Some(Instant::now() + Duration::from_millis(160));
        // SAFETY: `GetAsyncKeyState` only reads instantaneous virtual-key state.
        let confirm_held = unsafe {
            ((GetAsyncKeyState(VK_RETURN as i32) as u16 & 0x8000) != 0)
                || ((GetAsyncKeyState(VK_SPACE as i32) as u16 & 0x8000) != 0)
        };
        ready && confirm_held
    }

    fn step_mask(&mut self, mask: u16, ready: bool, now: Instant) -> Vec<ModalAction> {
        if !ready {
            self.prev_mask = mask;
            self.was_ready = false;
            return Vec::new();
        }
        if !self.was_ready {
            self.prev_mask = mask;
            self.was_ready = true;
            return Vec::new();
        }
        if self.ignore_until.is_some_and(|t| now < t) {
            self.prev_mask = mask;
            return Vec::new();
        }
        self.ignore_until = None;
        let pressed = mask & !self.prev_mask;
        self.prev_mask = mask;

        let mut actions = Vec::new();
        for (i, &vk) in POLLED_VKS.iter().enumerate() {
            if (pressed & (1u16 << i)) != 0 {
                if let Some(act) = action_from_vk(vk) {
                    actions.push(act);
                }
            }
        }
        actions
    }

    pub fn poll(&mut self) -> Vec<ModalAction> {
        let (mask, ready) = self.sample_state();
        self.step_mask(mask, ready, Instant::now())
    }
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct XInputGamepad {
    buttons: u16,
    left_trigger: u8,
    right_trigger: u8,
    thumb_lx: i16,
    thumb_ly: i16,
    thumb_rx: i16,
    thumb_ry: i16,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct XInputState {
    packet_number: u32,
    gamepad: XInputGamepad,
}

type XInputGetStateFn = unsafe extern "system" fn(u32, *mut XInputState) -> u32;

fn resolve_xinput_get_state() -> Option<XInputGetStateFn> {
    static FN: OnceLock<Option<XInputGetStateFn>> = OnceLock::new();
    // SAFETY: resolves `XInputGetState` strictly from Windows System32 XInput DLLs; the function
    // signature matches `XInputGetStateFn`.
    *FN.get_or_init(|| unsafe {
        for dll in ["xinput1_4.dll", "xinput1_3.dll", "xinput9_1_0.dll"] {
            let h = crate::load_system_dll(dll);
            if !h.is_null() {
                if let Some(p) = GetProcAddress(h, c"XInputGetState".as_ptr().cast()) {
                    return Some(std::mem::transmute::<
                        unsafe extern "system" fn() -> isize,
                        XInputGetStateFn,
                    >(p));
                }
            }
        }
        None
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum GamepadKind {
    Xbox = 0,
    PlayStation = 1,
    Nintendo = 2,
}

impl GamepadKind {
    pub fn from_sdl_type(sdl_type: i32) -> Self {
        match sdl_type {
            4..=6 => Self::PlayStation,
            7..=10 => Self::Nintendo,
            _ => Self::Xbox,
        }
    }

    pub fn from_u8(v: u8) -> Self {
        match v {
            1 => Self::PlayStation,
            2 => Self::Nintendo,
            _ => Self::Xbox,
        }
    }
}

static LAST_GAMEPAD_KIND: AtomicU8 = AtomicU8::new(0);

pub fn last_gamepad_kind() -> GamepadKind {
    GamepadKind::from_u8(LAST_GAMEPAD_KIND.load(Ordering::Relaxed))
}

struct Sdl3GamepadApi {
    get_gamepads: unsafe extern "C" fn(*mut i32) -> *mut u32,
    get_gamepad_from_id: unsafe extern "C" fn(u32) -> *mut c_void,
    get_button: unsafe extern "C" fn(*mut c_void, i32) -> bool,
    get_axis: unsafe extern "C" fn(*mut c_void, i32) -> i16,
    get_type: Option<unsafe extern "C" fn(*mut c_void) -> i32>,
    free: unsafe extern "C" fn(*mut c_void),
}

fn resolve_sdl3_api() -> Option<&'static Sdl3GamepadApi> {
    static API: OnceLock<Sdl3GamepadApi> = OnceLock::new();
    if let Some(api) = API.get() {
        return Some(api);
    }
    // SAFETY: resolves standard SDL3 gamepad exports from already-loaded `SDL3.dll`.
    let resolved = unsafe {
        let h = GetModuleHandleA(c"SDL3.dll".as_ptr().cast());
        if h.is_null() {
            return None;
        }
        macro_rules! sym {
            ($name:literal, $ty:ty) => {{
                let p = GetProcAddress(h, concat!($name, "\0").as_ptr())?;
                std::mem::transmute::<unsafe extern "system" fn() -> isize, $ty>(p)
            }};
        }
        let get_type = GetProcAddress(h, c"SDL_GetGamepadType".as_ptr().cast()).map(|p| {
            std::mem::transmute::<
                unsafe extern "system" fn() -> isize,
                unsafe extern "C" fn(*mut c_void) -> i32,
            >(p)
        });
        Some(Sdl3GamepadApi {
            get_gamepads: sym!(
                "SDL_GetGamepads",
                unsafe extern "C" fn(*mut i32) -> *mut u32
            ),
            get_gamepad_from_id: sym!(
                "SDL_GetGamepadFromID",
                unsafe extern "C" fn(u32) -> *mut c_void
            ),
            get_button: sym!(
                "SDL_GetGamepadButton",
                unsafe extern "C" fn(*mut c_void, i32) -> bool
            ),
            get_axis: sym!(
                "SDL_GetGamepadAxis",
                unsafe extern "C" fn(*mut c_void, i32) -> i16
            ),
            get_type,
            free: sym!("SDL_free", unsafe extern "C" fn(*mut c_void)),
        })
    }?;
    Some(API.get_or_init(|| resolved))
}

static LAST_SDL_ACTIVE_ID: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

/// The SDL3 pads already opened by the host, and whether SDL3 lists any.
/// Never calls `SDL_OpenGamepad`/`SDL_CloseGamepad` on the DX12 Present thread (avoids HID/COM
/// churn and respects SDL3 main-thread ownership); hosts that keep pads out of SDL3 are covered
/// by `XInput` and `sony_hid`.
fn sample_sdl3_mask() -> (u16, bool) {
    let Some(sdl) = resolve_sdl3_api() else {
        return (0, false);
    };
    let mut count = 0i32;
    // SAFETY: `SDL_GetGamepads` returns an SDL-owned `u32` array of length `count` freed via
    // `SDL_free` below; we only read already-opened pads via `SDL_GetGamepadFromID`.
    unsafe {
        let ids = (sdl.get_gamepads)(&raw mut count);
        if ids.is_null() || count <= 0 {
            if !ids.is_null() {
                (sdl.free)(ids.cast::<c_void>());
            }
            return (0, false);
        }
        let mut mask = 0u16;
        let mut any_open = false;
        let mut active_kind: Option<GamepadKind> = None;
        let mut fallback_kind: Option<GamepadKind> = None;
        let last_active = LAST_SDL_ACTIVE_ID.load(Ordering::Relaxed);
        let slice = std::slice::from_raw_parts(ids, count as usize);
        for &id in slice {
            let pad = (sdl.get_gamepad_from_id)(id);
            if pad.is_null() {
                continue;
            }
            any_open = true;
            let mut pad_mask = 0u16;
            if (sdl.get_button)(pad, SDL_BUTTON_DPAD_LEFT)
                || (sdl.get_axis)(pad, SDL_AXIS_LEFTX) < -STICK_DEADZONE
            {
                pad_mask |= XINPUT_DPAD_LEFT;
            }
            if (sdl.get_button)(pad, SDL_BUTTON_DPAD_RIGHT)
                || (sdl.get_axis)(pad, SDL_AXIS_LEFTX) > STICK_DEADZONE
            {
                pad_mask |= XINPUT_DPAD_RIGHT;
            }
            if (sdl.get_button)(pad, SDL_BUTTON_SOUTH) {
                pad_mask |= XINPUT_A;
            }
            if (sdl.get_button)(pad, SDL_BUTTON_EAST) {
                pad_mask |= XINPUT_B;
            }
            if (sdl.get_button)(pad, SDL_BUTTON_WEST) {
                pad_mask |= XINPUT_X;
            }
            if let Some(get_type) = sdl.get_type {
                let kind = GamepadKind::from_sdl_type(get_type(pad));
                if pad_mask != 0 {
                    LAST_SDL_ACTIVE_ID.store(id, Ordering::Relaxed);
                    active_kind = Some(kind);
                } else if id == last_active || fallback_kind.is_none() {
                    fallback_kind = Some(kind);
                }
            }
            mask |= pad_mask;
        }
        if let Some(kind) = active_kind.or(fallback_kind) {
            LAST_GAMEPAD_KIND.store(kind as u8, Ordering::Relaxed);
        }
        (sdl.free)(ids.cast::<c_void>());
        (mask, any_open)
    }
}

const XINPUT_EMPTY_RETRY_MS: i64 = 2_000;
static XINPUT_NEXT_PROBE_MS: [AtomicI64; 4] = [
    AtomicI64::new(0),
    AtomicI64::new(0),
    AtomicI64::new(0),
    AtomicI64::new(0),
];
static XINPUT_EPOCH: OnceLock<Instant> = OnceLock::new();

fn xinput_now_ms() -> i64 {
    XINPUT_EPOCH.get_or_init(Instant::now).elapsed().as_millis() as i64
}

fn should_probe_xinput_slot(now_ms: i64, next_probe_ms: i64) -> bool {
    next_probe_ms == 0 || now_ms >= next_probe_ms
}

fn sample_xinput_mask() -> (u16, bool) {
    let Some(get_state) = resolve_xinput_get_state() else {
        return (0, false);
    };
    let now_ms = xinput_now_ms();
    let mut mask = 0u16;
    let mut any_connected = false;
    for idx in 0..4u32 {
        let next = XINPUT_NEXT_PROBE_MS[idx as usize].load(Ordering::Relaxed);
        if !should_probe_xinput_slot(now_ms, next) {
            continue;
        }
        let mut st = XInputState::default();
        // SAFETY: `st` is a valid stack `XInputState` matching the `XInputGetState` ABI.
        if unsafe { get_state(idx, &raw mut st) } != 0 {
            XINPUT_NEXT_PROBE_MS[idx as usize].store(
                now_ms.saturating_add(XINPUT_EMPTY_RETRY_MS),
                Ordering::Relaxed,
            );
            continue;
        }
        XINPUT_NEXT_PROBE_MS[idx as usize].store(0, Ordering::Relaxed);
        any_connected = true;
        let g = st.gamepad;
        mask |= g.buttons & (XINPUT_DPAD_LEFT | XINPUT_DPAD_RIGHT | XINPUT_A | XINPUT_B | XINPUT_X);
        if g.thumb_lx < -STICK_DEADZONE {
            mask |= XINPUT_DPAD_LEFT;
        } else if g.thumb_lx > STICK_DEADZONE {
            mask |= XINPUT_DPAD_RIGHT;
        }
    }
    (mask, any_connected)
}

#[derive(Clone, Copy, Debug)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "diagnostic snapshot of per-backend gamepad connection flags"
)]
pub struct GamepadOpenInfo {
    pub active: bool,
    pub connected: bool,
    pub sdl_connected: bool,
    pub xi_connected: bool,
    pub sony_connected: bool,
    pub gi_connected: bool,
    pub winmm_connected: bool,
    pub fg_own: bool,
    pub fg_allowed: bool,
}

#[expect(
    clippy::struct_excessive_bools,
    reason = "per-backend connection snapshot returned by sample_combined_mask"
)]
struct CombinedPadSample {
    mask: u16,
    sdl_connected: bool,
    xi_connected: bool,
    sony_connected: bool,
    gi_connected: bool,
    winmm_connected: bool,
}

/// Suppresses `GameInput` fallback briefly after a keyboard key or modifier is released so
/// virtual KB-to-gamepad readings cannot flicker prompts to Xbox on key release.
const KB_GAMEINPUT_HOLDOFF_MS: u64 = 250;
static LAST_KB_OR_MOD_DOWN_MS: AtomicU64 = AtomicU64::new(0);

fn modal_mono_ms() -> u64 {
    (XINPUT_EPOCH.get_or_init(Instant::now).elapsed().as_millis() as u64).saturating_add(1)
}

const fn is_kb_or_mod_recently_active(kb_now: bool, last_down_ms: u64, now_ms: u64) -> bool {
    kb_now || (last_down_ms != 0 && now_ms.saturating_sub(last_down_ms) < KB_GAMEINPUT_HOLDOFF_MS)
}

fn any_tracked_key_or_modifier_down() -> bool {
    // SAFETY: `GetAsyncKeyState` only reads instantaneous virtual-key state.
    unsafe {
        if ((GetAsyncKeyState(i32::from(VK_MENU)) as u16 & 0x8000) != 0)
            || ((GetAsyncKeyState(i32::from(VK_CONTROL)) as u16 & 0x8000) != 0)
        {
            return true;
        }
        POLLED_VKS
            .iter()
            .any(|&vk| (GetAsyncKeyState(vk as i32) as u16 & 0x8000) != 0)
    }
}

/// Filters `GameInput` fallback output so a host's permanently-connected virtual keyboard-to-pad
/// device can never inject `Alt+Enter` as Confirm or fire duplicate gamepad navigation while
/// tracked keyboard keys or `Ctrl`/`Alt` modifiers are held.
const fn filter_gameinput_fallback(
    physical_connected: bool,
    mods_or_kb_active: bool,
    gi_mask: u16,
    gi_connected: bool,
) -> (u16, bool) {
    if physical_connected || mods_or_kb_active {
        (0, false)
    } else {
        (gi_mask, gi_connected)
    }
}

fn sample_combined_mask() -> CombinedPadSample {
    let (sdl_mask, sdl_connected) = sample_sdl3_mask();
    // Always merge live XInput alongside SDL3: empty XInput slots are gated by the 2-second
    // cooldown, while connected Xbox pads read live hardware state with zero SDL pump lag.
    let (xi_mask, xi_connected) = sample_xinput_mask();
    // PlayStation pads from HID: neither XInput nor, on some hosts, SDL3 sees them (sony_hid.rs).
    // Always poll lock-free while the modal is open so a PlayStation Bluetooth pad woken up after
    // launch still works even when an Xbox controller or virtual XInput slot is also present.
    let sony_mask = crate::sony_hid::buttons();
    let sony_connected = crate::sony_hid::is_connected();
    let physical_connected = sdl_connected || xi_connected || sony_connected;
    let now_ms = modal_mono_ms();
    let kb_now = any_tracked_key_or_modifier_down();
    if kb_now {
        LAST_KB_OR_MOD_DOWN_MS.store(now_ms, Ordering::Release);
    }
    let last_kb_ms = LAST_KB_OR_MOD_DOWN_MS.load(Ordering::Acquire);
    let mods_or_kb_active = is_kb_or_mod_recently_active(kb_now, last_kb_ms, now_ms);
    // Strict fallback contract: only query the title's `GameInput` bridge when no physical
    // backend (`SDL3`, `XInput`, `sony_hid`) sees a controller AND no tracked keyboard keys or
    // `Ctrl`/`Alt` modifiers are held. Prevents host virtual KB-to-gamepad devices from turning
    // `Alt+Enter` into Quit Confirm, stealing host taps, or flickering KB+M prompts to Xbox.
    let (raw_gi_mask, raw_gi_connected) = if !physical_connected && !mods_or_kb_active {
        crate::game_input::buttons()
    } else {
        (0, false)
    };
    let (gi_mask, gi_connected) = filter_gameinput_fallback(
        physical_connected,
        mods_or_kb_active,
        raw_gi_mask,
        raw_gi_connected,
    );
    if sony_mask != 0 || (sony_connected && !sdl_connected && !xi_connected) {
        LAST_GAMEPAD_KIND.store(GamepadKind::PlayStation as u8, Ordering::Relaxed);
    } else if (xi_mask != 0 && sdl_mask == 0) || (xi_connected && !sdl_connected && !sony_connected)
    {
        LAST_GAMEPAD_KIND.store(GamepadKind::Xbox as u8, Ordering::Relaxed);
    }
    let mut mask = sdl_mask | xi_mask | sony_mask | gi_mask;
    // Do not let a virtual `GameInput`-only connection suppress `winmm` fallback.
    let winmm_connected = if physical_connected {
        false
    } else {
        let (wm_mask, wm_connected) = crate::game_input::winmm_buttons();
        mask |= wm_mask;
        wm_connected
    };
    CombinedPadSample {
        mask,
        sdl_connected,
        xi_connected,
        sony_connected,
        gi_connected,
        winmm_connected,
    }
}

static PREWARM_THREAD: Mutex<Option<JoinHandle<()>>> = Mutex::new(None);
static HELPER_THREADS: Mutex<Vec<JoinHandle<()>>> = Mutex::new(Vec::new());
static HELPER_ABORT: AtomicBool = AtomicBool::new(false);

fn helper_wait(dur: Duration) -> bool {
    let start = Instant::now();
    while !HELPER_ABORT.load(Ordering::Acquire) {
        let remaining = dur.saturating_sub(start.elapsed());
        if remaining.is_zero() {
            return false;
        }
        std::thread::park_timeout(remaining);
    }
    true
}

fn track_helper_thread(handle: JoinHandle<()>) {
    let mut guard = HELPER_THREADS
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    guard.retain(|h| !h.is_finished());
    guard.push(handle);
}

/// Joins short-lived background helper threads (`nq-audio-fade`, `nq-sdl-start`, `nq-esc-release`)
/// on non-quitting plugin unloads / hot-reloads before `FreeLibrary`.
pub fn join_helper_threads(join: bool) {
    HELPER_ABORT.store(true, Ordering::Release);
    let handles: Vec<JoinHandle<()>> = std::mem::take(
        &mut *HELPER_THREADS
            .lock()
            .unwrap_or_else(PoisonError::into_inner),
    );
    for h in handles {
        h.thread().unpark();
        if join {
            let _ = h.join();
        }
    }
    HELPER_ABORT.store(false, Ordering::Release);
}

/// Pre-warms `XInput`, SDL3, `winmm`, and Sony HID handles off the render/UI thread at startup
/// so the first time the user opens the Quit Game modal there is zero DLL-load or enumeration hitch.
pub fn prewarm_input_backends() {
    let mut guard = PREWARM_THREAD
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    if guard.is_some() {
        return;
    }
    *guard = std::thread::Builder::new()
        .name("nq-input-prewarm".into())
        .spawn(|| {
            let _ = resolve_sdl3_api();
            let _ = resolve_xinput_get_state();
            let _ = sample_xinput_mask();
            crate::sony_hid::prewarm_scan_once();
            crate::game_input::prewarm();
        })
        .ok();
}

/// Runs a one-shot live gamepad probe once the overlay is active (well after hosts have
/// finished loading `SDL3.dll`) so `SDL3` exports and `GamepadKind` are cached before the
/// user opens the confirmation modal for the first time.
pub fn prewarm_live_gamepad() -> (bool, GamepadKind) {
    let (_, sdl_connected) = sample_sdl3_mask();
    let (_, xi_connected) = sample_xinput_mask();
    let sony_connected = crate::sony_hid::is_connected();
    if sony_connected && !sdl_connected && !xi_connected {
        LAST_GAMEPAD_KIND.store(GamepadKind::PlayStation as u8, Ordering::Relaxed);
    } else if xi_connected && !sdl_connected && !sony_connected {
        LAST_GAMEPAD_KIND.store(GamepadKind::Xbox as u8, Ordering::Relaxed);
    }
    (
        sdl_connected || xi_connected || sony_connected,
        last_gamepad_kind(),
    )
}

/// Joins the background input-prewarm worker on non-quitting plugin unloads before `FreeLibrary`.
pub fn join_prewarm_thread(join: bool) {
    let handle = PREWARM_THREAD
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .take();
    if join {
        if let Some(h) = handle {
            let _ = h.join();
        }
    }
}

pub struct GamepadPoller {
    prev_mask: u16,
    was_focused: bool,
    opened_fg: isize,
    suppress_confirm_until: Option<Instant>,
}

impl GamepadPoller {
    pub const fn new() -> Self {
        Self {
            prev_mask: 0,
            was_focused: false,
            opened_fg: 0,
            suppress_confirm_until: None,
        }
    }

    /// Snapshots current gamepad state on modal open and returns connection/activity details.
    pub fn reset_on_open(&mut self) -> GamepadOpenInfo {
        self.opened_fg = capture_open_external_fg();
        let (fg_own, fg_allowed, _) = modal_input_focus_state(self.opened_fg);
        let sample = sample_combined_mask();
        // Do not let a host's always-connected virtual `GameInput` keyboard stand-in force
        // Xbox prompts when the user has no physical controller connected.
        let connected = sample.sdl_connected
            || sample.xi_connected
            || sample.sony_connected
            || sample.winmm_connected;
        self.prev_mask = sample.mask | XINPUT_A;
        self.was_focused = fg_allowed;
        self.suppress_confirm_until = Some(Instant::now() + Duration::from_millis(160));
        GamepadOpenInfo {
            active: fg_allowed && sample.mask != 0,
            connected,
            sdl_connected: sample.sdl_connected,
            xi_connected: sample.xi_connected,
            sony_connected: sample.sony_connected,
            gi_connected: sample.gi_connected,
            winmm_connected: sample.winmm_connected,
            fg_own,
            fg_allowed,
        }
    }

    fn step_mask(&mut self, mask: u16, focused: bool, now: Instant) -> Vec<ModalAction> {
        if !focused {
            self.prev_mask = mask;
            self.was_focused = false;
            return Vec::new();
        }
        if !self.was_focused {
            self.prev_mask = mask;
            self.was_focused = true;
            return Vec::new();
        }
        let suppress_confirm = self.suppress_confirm_until.is_some_and(|t| now < t);
        if !suppress_confirm {
            self.suppress_confirm_until = None;
        }

        let pressed = mask & !self.prev_mask;
        self.prev_mask = if suppress_confirm {
            mask | (self.prev_mask & XINPUT_A)
        } else {
            mask
        };

        let mut actions = Vec::new();
        if (pressed & XINPUT_DPAD_LEFT) != 0 {
            actions.push(ModalAction::Left);
        }
        if (pressed & XINPUT_DPAD_RIGHT) != 0 {
            actions.push(ModalAction::Right);
        }
        if !suppress_confirm && (pressed & XINPUT_A) != 0 {
            actions.push(ModalAction::Confirm);
        }
        if !suppress_confirm && (pressed & XINPUT_X) != 0 {
            actions.push(ModalAction::QuitWithoutSaving);
        }
        if (pressed & XINPUT_B) != 0 {
            actions.push(ModalAction::Cancel);
        }
        actions
    }

    pub fn poll(&mut self) -> Vec<ModalAction> {
        let (_, focused, _) = modal_input_focus_state(self.opened_fg);
        let sample = sample_combined_mask();
        self.step_mask(sample.mask, focused, Instant::now())
    }
}

#[derive(Clone, Copy, Debug)]
pub struct MouseSnapshot {
    pub x: f32,
    pub y: f32,
    pub moved: bool,
    pub clicked: bool,
}

fn scale_client_to_viewport(
    client_x: f32,
    client_y: f32,
    client_w: f32,
    client_h: f32,
    viewport_w: f32,
    viewport_h: f32,
) -> (f32, f32) {
    let sx = if client_w > 1.0 && viewport_w > 1.0 {
        viewport_w / client_w
    } else {
        1.0
    };
    let sy = if client_h > 1.0 && viewport_h > 1.0 {
        viewport_h / client_h
    } else {
        1.0
    };
    (client_x * sx, client_y * sy)
}

pub struct MouseTracker {
    prev_down: bool,
    last_pos: Option<(f32, f32)>,
    opened_fg: isize,
}

impl MouseTracker {
    pub const fn new() -> Self {
        Self {
            prev_down: false,
            last_pos: None,
            opened_fg: 0,
        }
    }

    pub fn is_left_button_down_in_foreground() -> bool {
        // SAFETY: `GetAsyncKeyState` only reads instantaneous mouse button state.
        foreground_own_window().is_some()
            && unsafe { (GetAsyncKeyState(i32::from(VK_LBUTTON)) as u16 & 0x8000) != 0 }
    }

    pub fn reset_on_open(&mut self) {
        self.prev_down = true;
        self.last_pos = None;
        self.opened_fg = capture_open_external_fg();
    }

    pub fn poll(&mut self, viewport_w: f32, viewport_h: f32) -> Option<MouseSnapshot> {
        let (own_fg, allowed, _) = modal_input_focus_state(self.opened_fg);
        let hwnd = if own_fg {
            foreground_own_window()
        } else if allowed {
            find_game_window()
        } else {
            None
        };
        let Some(hwnd) = hwnd else {
            // Latch `prev_down = true` while unfocused so clicking back into the game window
            // to activate it cannot immediately trigger a modal button or outside-click cancel.
            self.prev_down = true;
            self.last_pos = None;
            return None;
        };
        let mut pt = POINT { x: 0, y: 0 };
        let mut rc = RECT {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        };
        // SAFETY: `hwnd` is a foreground window of this process, and `pt`/`rc` are valid stack
        // structs passed to Win32 cursor/client-rect queries.
        let (has_rect, down) = unsafe {
            if GetCursorPos(&raw mut pt) == 0 {
                return None;
            }
            ScreenToClient(hwnd, &raw mut pt);
            let has_rect = GetClientRect(hwnd, &raw mut rc) != 0;
            let down = (GetAsyncKeyState(i32::from(VK_LBUTTON)) as u16 & 0x8000) != 0;
            (has_rect, down)
        };
        let (client_w, client_h) = if has_rect {
            ((rc.right - rc.left) as f32, (rc.bottom - rc.top) as f32)
        } else {
            (viewport_w, viewport_h)
        };
        let (vx, vy) = scale_client_to_viewport(
            pt.x as f32,
            pt.y as f32,
            client_w,
            client_h,
            viewport_w,
            viewport_h,
        );
        Some(self.update(vx, vy, down))
    }

    fn update(&mut self, x: f32, y: f32, down: bool) -> MouseSnapshot {
        let moved = match self.last_pos {
            Some((lx, ly)) => (x - lx).abs() > 4.0 || (y - ly).abs() > 4.0,
            None => false,
        };
        if moved || self.last_pos.is_none() {
            self.last_pos = Some((x, y));
        }
        let clicked = down && !self.prev_down;
        self.prev_down = down;
        MouseSnapshot {
            x,
            y,
            moved,
            clicked,
        }
    }
}

const ESCAPE_SCAN_CODE: u16 = 0x01;
const SDL_JOYSTICK_TYPE_GAMEPAD: u16 = 1;
const SDL_GAMEPAD_BUTTON_START: i32 = 6;

#[repr(C)]
struct SdlVirtualJoystickDesc {
    version: u32,
    r#type: u16,
    padding: u16,
    vendor_id: u16,
    product_id: u16,
    naxes: u16,
    nbuttons: u16,
    nballs: u16,
    nhats: u16,
    ntouchpads: u16,
    nsensors: u16,
    padding2: [u16; 2],
    button_mask: u32,
    axis_mask: u32,
    name: *const i8,
    touchpads: *const c_void,
    sensors: *const c_void,
    userdata: *mut c_void,
    update: Option<unsafe extern "C" fn(*mut c_void)>,
    set_player_index: Option<unsafe extern "C" fn(*mut c_void, i32)>,
    rumble: Option<unsafe extern "C" fn(*mut c_void, u16, u16) -> bool>,
    rumble_triggers: Option<unsafe extern "C" fn(*mut c_void, u16, u16) -> bool>,
    set_led: Option<unsafe extern "C" fn(*mut c_void, u8, u8, u8) -> bool>,
    send_effect: Option<unsafe extern "C" fn(*mut c_void, *const c_void, i32) -> bool>,
    set_sensors_enabled: Option<unsafe extern "C" fn(*mut c_void, bool) -> bool>,
    cleanup: Option<unsafe extern "C" fn(*mut c_void)>,
}

struct Sdl3VirtualPadApi {
    attach: unsafe extern "C" fn(*const SdlVirtualJoystickDesc) -> u32,
    detach: unsafe extern "C" fn(u32) -> bool,
    open_joystick: unsafe extern "C" fn(u32) -> *mut c_void,
    close_joystick: unsafe extern "C" fn(*mut c_void),
    set_virtual_button: unsafe extern "C" fn(*mut c_void, i32, bool) -> bool,
}

fn resolve_sdl3_virtual_pad_api() -> Option<&'static Sdl3VirtualPadApi> {
    static API: OnceLock<Sdl3VirtualPadApi> = OnceLock::new();
    if let Some(api) = API.get() {
        return Some(api);
    }
    // SAFETY: resolves standard SDL3 virtual joystick exports from already-loaded `SDL3.dll`.
    let resolved = unsafe {
        let h = GetModuleHandleA(c"SDL3.dll".as_ptr().cast());
        if h.is_null() {
            return None;
        }
        macro_rules! sym {
            ($name:literal, $ty:ty) => {{
                let p = GetProcAddress(h, concat!($name, "\0").as_ptr())?;
                std::mem::transmute::<unsafe extern "system" fn() -> isize, $ty>(p)
            }};
        }
        Some(Sdl3VirtualPadApi {
            attach: sym!(
                "SDL_AttachVirtualJoystick",
                unsafe extern "C" fn(*const SdlVirtualJoystickDesc) -> u32
            ),
            detach: sym!(
                "SDL_DetachVirtualJoystick",
                unsafe extern "C" fn(u32) -> bool
            ),
            open_joystick: sym!("SDL_OpenJoystick", unsafe extern "C" fn(u32) -> *mut c_void),
            close_joystick: sym!("SDL_CloseJoystick", unsafe extern "C" fn(*mut c_void)),
            set_virtual_button: sym!(
                "SDL_SetJoystickVirtualButton",
                unsafe extern "C" fn(*mut c_void, i32, bool) -> bool
            ),
        })
    }?;
    Some(API.get_or_init(|| resolved))
}

/// Pulses the Start/Menu button on a temporary SDL3 virtual gamepad so hosts that read
/// gamepads via SDL3 (e.g. controller-only players where Esc is not mapped
/// to Menu) cleanly close the Pause Menu in one press.
fn press_sdl3_start() -> bool {
    let Some(api) = resolve_sdl3_virtual_pad_api() else {
        return false;
    };
    let desc = SdlVirtualJoystickDesc {
        version: size_of::<SdlVirtualJoystickDesc>() as u32,
        r#type: SDL_JOYSTICK_TYPE_GAMEPAD,
        padding: 0,
        vendor_id: 0,
        product_id: 0,
        naxes: 6,
        nbuttons: 15,
        nballs: 0,
        nhats: 0,
        ntouchpads: 0,
        nsensors: 0,
        padding2: [0, 0],
        button_mask: 0x7FFF,
        axis_mask: 0x3F,
        name: c"NativeQuit".as_ptr(),
        touchpads: std::ptr::null(),
        sensors: std::ptr::null(),
        userdata: std::ptr::null_mut(),
        update: None,
        set_player_index: None,
        rumble: None,
        rumble_triggers: None,
        set_led: None,
        send_effect: None,
        set_sensors_enabled: None,
        cleanup: None,
    };
    // SAFETY: `desc` has `version = size_of::<SdlVirtualJoystickDesc>()` and valid static name;
    // any attached joystick is detached on failure or after the pulse completes.
    let (id, joy) = unsafe {
        let id = (api.attach)(&raw const desc);
        if id == 0 {
            return false;
        }
        let joy = (api.open_joystick)(id);
        if joy.is_null() {
            let _ = (api.detach)(id);
            return false;
        }
        (id, joy)
    };
    let joy_addr = joy as usize;
    let pulse = move || {
        let joy_ptr = joy_addr as *mut c_void;
        // Let the host's SDL polling loop open the virtual pad in its idle state first,
        // so setting Start produces a clean rising edge.
        if !helper_wait(Duration::from_millis(30)) {
            // SAFETY: `joy_ptr` and `id` were opened/attached above and are owned exclusively by
            // this closure until closed and detached below.
            unsafe {
                let _ = (api.set_virtual_button)(joy_ptr, SDL_GAMEPAD_BUTTON_START, true);
            }
            let _ = helper_wait(Duration::from_millis(90));
            // SAFETY: `joy_ptr` and `id` remain live until closed and detached immediately below.
            unsafe {
                let _ = (api.set_virtual_button)(joy_ptr, SDL_GAMEPAD_BUTTON_START, false);
            }
            let _ = helper_wait(Duration::from_millis(30));
        }
        // SAFETY: releases the joystick handle and detaches the virtual device we created above.
        unsafe {
            (api.close_joystick)(joy_ptr);
            let _ = (api.detach)(id);
        }
    };
    match std::thread::Builder::new()
        .name("nq-sdl-start".into())
        .spawn(pulse)
    {
        Ok(h) => track_helper_thread(h),
        Err(_) => pulse(),
    }
    true
}

fn send_escape_key() -> bool {
    // SAFETY: queries foreground window PID to ensure synthetic Escape only targets our process.
    let is_own_foreground = unsafe {
        let mut pid: u32 = 0;
        let foreground = GetForegroundWindow();
        if foreground.is_null() {
            false
        } else {
            GetWindowThreadProcessId(foreground, &raw mut pid);
            pid == GetCurrentProcessId()
        }
    };
    if !is_own_foreground {
        return false;
    }
    let key = |flags| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: VK_ESCAPE as u16,
                wScan: ESCAPE_SCAN_CODE,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    };
    // Held for a few frames: a press and release inside one frame can be missed by a title
    // that samples the keyboard state.
    let down = key(0);
    let size = size_of::<INPUT>() as i32;
    // SAFETY: `down` is a single initialized `INPUT` struct of byte size `size`.
    if unsafe { SendInput(1, &raw const down, size) } != 1 {
        return false;
    }
    let release = move || {
        let _ = helper_wait(Duration::from_millis(60));
        let up = key(KEYEVENTF_KEYUP);
        // SAFETY: `up` is a single initialized `INPUT` struct of byte size `size`.
        unsafe { SendInput(1, &raw const up, size) };
    };
    match std::thread::Builder::new()
        .name("nq-esc-release".into())
        .spawn(release)
    {
        Ok(h) => track_helper_thread(h),
        Err(_) => release(),
    }
    true
}

const VISE_GAMEUI_API_CTX_OFFSET: usize = 16;
const VISE_GAMEUI_API_PAUSE_CLOSE_OFFSET: usize = 768;
const VISE_GAMEUI_API_PAUSE_CLOSE_SIZE: usize = 776;

/// Closes the Pause Menu directly via VISE's `vise_gameui_api_v1::pause_close` (VISE >= 0.9.8).
/// Returns `true` if `pause_close` was invoked and returned `VISE_OK` (0).
fn try_vise_pause_close() -> bool {
    type GetGameUiApiFn = unsafe extern "C" fn(*mut c_void, u32) -> i32;
    type PauseCloseFn = unsafe extern "C" fn(*mut c_void) -> i32;

    // SAFETY: resolves `vise_core_get_gameui_api` from the loaded VISE core module, validates the
    // returned struct size against `VISE_GAMEUI_API_PAUSE_CLOSE_SIZE`, and invokes
    // `pause_close(ctx)` only when both function pointer and context are non-null.
    unsafe {
        let module = crate::native_alert::host_vise_module();
        if module.is_null() {
            return false;
        }
        let proc = GetProcAddress(module, c"vise_core_get_gameui_api".as_ptr().cast());
        let Some(proc) = proc else {
            return false;
        };
        let get_api: GetGameUiApiFn = std::mem::transmute(proc);
        let mut buf = [0u8; VISE_GAMEUI_API_PAUSE_CLOSE_SIZE];
        if get_api(buf.as_mut_ptr().cast(), buf.len() as u32) == 0 {
            return false;
        }
        let copied_size = u32::from_ne_bytes([buf[0], buf[1], buf[2], buf[3]]) as usize;
        let version = u32::from_ne_bytes([buf[4], buf[5], buf[6], buf[7]]);
        let available = u32::from_ne_bytes([buf[8], buf[9], buf[10], buf[11]]);
        if copied_size < VISE_GAMEUI_API_PAUSE_CLOSE_SIZE || version != 1 || available == 0 {
            return false;
        }
        let ctx = std::ptr::read_unaligned(
            buf.as_ptr()
                .add(VISE_GAMEUI_API_CTX_OFFSET)
                .cast::<*mut c_void>(),
        );
        let pause_close = std::ptr::read_unaligned(
            buf.as_ptr()
                .add(VISE_GAMEUI_API_PAUSE_CLOSE_OFFSET)
                .cast::<Option<PauseCloseFn>>(),
        );
        let (Some(pause_close), false) = (pause_close, ctx.is_null()) else {
            return false;
        };
        let status = pause_close(ctx);
        if status == 0 {
            return true;
        }
        log::line(&format!(
            "NativeQuit: vise_gameui_api_v1::pause_close() returned {status}; falling back to input"
        ));
        false
    }
}

/// Closes the Pause Menu via VISE's `pause_close` API when available, falling back to
/// alternating SDL3 virtual Start/Menu and keyboard Esc on older VISE builds or retries.
pub fn press_leave_pause(prefer_gamepad: bool, attempt: u32) -> bool {
    if attempt == 0 && try_vise_pause_close() {
        return true;
    }
    let use_gamepad = if attempt.is_multiple_of(2) {
        prefer_gamepad
    } else {
        !prefer_gamepad
    };
    let order: [fn() -> bool; 2] = if use_gamepad {
        [press_sdl3_start, send_escape_key]
    } else {
        [send_escape_key, press_sdl3_start]
    };
    order[0]() || order[1]()
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Guid {
    d1: u32,
    d2: u16,
    d3: u16,
    d4: [u8; 8],
}

#[link(name = "ole32")]
extern "system" {
    fn CoInitializeEx(pv_reserved: *mut c_void, dw_co_init: u32) -> i32;
    fn CoUninitialize();
    fn CoCreateInstance(
        rclsid: *const Guid,
        p_unk_outer: *mut c_void,
        dw_cls_context: u32,
        riid: *const Guid,
        ppv: *mut *mut c_void,
    ) -> i32;
}

static AUDIO_FADED_BY_US: AtomicBool = AtomicBool::new(false);
static AUDIO_SHUTDOWN: AtomicBool = AtomicBool::new(false);
static GAMEPLAY_READY: AtomicBool = AtomicBool::new(false);
static AUDIO_GEN: AtomicU64 = AtomicU64::new(0);
static AUDIO_OP_LOCK: Mutex<()> = Mutex::new(());
static RESTORE_THREAD: Mutex<Option<JoinHandle<()>>> = Mutex::new(None);
static SAVED_AUDIO_VOL_CAPTURED: AtomicBool = AtomicBool::new(false);
static SAVED_AUDIO_VOL_BITS: std::sync::atomic::AtomicU32 =
    std::sync::atomic::AtomicU32::new(f32::to_bits(1.0));
static AUDIO_RESTORE_PATH: OnceLock<std::path::PathBuf> = OnceLock::new();

unsafe fn com_method(obj: *mut c_void, slot: usize) -> Option<*const c_void> {
    if obj.is_null() {
        return None;
    }
    // SAFETY: caller guarantees `obj` is a valid COM interface pointer whose vtable has at least
    // `slot + 1` entries.
    unsafe {
        let vtable = *obj.cast::<*const *const c_void>();
        if vtable.is_null() {
            return None;
        }
        let method = *vtable.add(slot);
        (!method.is_null()).then_some(method)
    }
}

unsafe fn com_release(obj: *mut c_void) {
    // SAFETY: caller passes a valid `IUnknown`-derived COM pointer (slot 2 is `Release`).
    unsafe {
        if let Some(m) = com_method(obj, 2) {
            let release: unsafe extern "system" fn(*mut c_void) -> u32 = std::mem::transmute(m);
            release(obj);
        }
    }
}

unsafe fn com_query_interface(obj: *mut c_void, iid: &Guid) -> *mut c_void {
    // SAFETY: caller passes a valid `IUnknown`-derived COM pointer (slot 0 is `QueryInterface`).
    unsafe {
        let Some(m) = com_method(obj, 0) else {
            return std::ptr::null_mut();
        };
        let qi: unsafe extern "system" fn(*mut c_void, *const Guid, *mut *mut c_void) -> i32 =
            std::mem::transmute(m);
        let mut out = std::ptr::null_mut();
        if qi(obj, &raw const *iid, &raw mut out) >= 0 {
            out
        } else {
            std::ptr::null_mut()
        }
    }
}

fn write_audio_restore_marker(vol: f32) {
    if let Some(path) = AUDIO_RESTORE_PATH.get() {
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let payload = format!("{vol:.4}\n");
        let tmp = path.with_file_name(format!("audio_restore.txt.tmp.{}", std::process::id()));
        let wrote_atomic = std::fs::File::create(&tmp)
            .and_then(|mut f| {
                f.write_all(payload.as_bytes())?;
                f.sync_all()
            })
            .and_then(|()| std::fs::rename(&tmp, path))
            .is_ok();
        if !wrote_atomic {
            let _ = std::fs::remove_file(&tmp);
            let _ = std::fs::write(path, payload);
        }
    }
}

fn clear_audio_restore_marker() {
    if let Some(path) = AUDIO_RESTORE_PATH.get() {
        let _ = std::fs::remove_file(path);
        let _ = std::fs::remove_file(
            path.with_file_name(format!("audio_restore.txt.tmp.{}", std::process::id())),
        );
        let _ = std::fs::remove_file(path.with_extension("txt.tmp"));
    }
}

fn parse_audio_restore_marker(raw: &str) -> f32 {
    raw.trim()
        .parse::<f32>()
        .ok()
        .filter(|v| v.is_finite() && *v > 0.01)
        .unwrap_or(1.0)
        .clamp(0.05, 1.0)
}

/// Signals that the in-world script tick / Pause Menu UI is active so the startup audio
/// watcher knows the main game audio engine has had a chance to initialize.
pub fn notify_gameplay_ready() {
    GAMEPLAY_READY.store(true, Ordering::Release);
}

/// Picks the pre-fade volume to preserve when fading out multiple WASAPI sessions.
/// Returns `None` if every session is already silent (`muted || vol <= 1%`), so we never
/// write a marker or touch Volume Mixer when the user intentionally muted the process.
fn select_prefade_volume(sessions: &[(f32, bool)]) -> Option<f32> {
    sessions
        .iter()
        .filter(|&&(v, muted)| !muted && v > 0.01)
        .map(|&(v, _)| v.clamp(0.05, 1.0))
        .reduce(f32::max)
}

/// Plans per-session startup volume targets across all active render endpoints.
/// Each entry in `sessions` is `(volume, is_muted)`, and the returned vector has one
/// `Option<f32>` per session (`None` = leave that session untouched):
/// - With `marker = Some(target)`: any session whose volume is below `target - 0.02` is
///   restored to `target` (covers both 0% and mid-fade exits). A session that the user
///   explicitly muted at a normal volume (`vol >= target - 0.02, muted = true`) is left alone.
/// - With `marker = None`: only runs when new sessions appear (`sessions.len() > prev_seen`).
///   Recovers any session stuck at `<= 1%` (e.g. left at 0% by an older build or hard crash)
///   to the highest healthy sibling session's volume (or `100%` if none), without touching
///   healthy sibling endpoints or fighting manual Volume Mixer changes later.
fn plan_startup_audio_restore(
    marker: Option<f32>,
    sessions: &[(f32, bool)],
    prev_seen: usize,
) -> Vec<Option<f32>> {
    if sessions.is_empty() {
        return Vec::new();
    }
    // Once all currently active sessions have already been inspected/restored (`prev_seen`),
    // only react when a new late-created WASAPI session appears so we never fight manual
    // Volume Mixer changes the user makes during boot.
    if sessions.len() <= prev_seen {
        return vec![None; sessions.len()];
    }
    if let Some(target) = marker {
        let clamped = target.clamp(0.05, 1.0);
        return sessions
            .iter()
            .map(|&(v, _)| (v < clamped - 0.02).then_some(clamped))
            .collect();
    }
    let recovery = sessions
        .iter()
        .filter(|&&(v, muted)| !muted && v > 0.05)
        .map(|&(v, _)| v.clamp(0.05, 1.0))
        .reduce(f32::max)
        .unwrap_or(1.0);
    sessions
        .iter()
        .map(|&(v, _)| (v <= 0.01).then_some(recovery))
        .collect()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum StartupAudioOutcome {
    NoSessions,
    Healthy(usize),
    Restored(usize),
    RestoreFailed,
}

fn consume_marker_after_outcome(
    marker_target: &mut Option<f32>,
    outcome: StartupAudioOutcome,
) -> bool {
    if marker_target.is_some()
        && matches!(
            outcome,
            StartupAudioOutcome::Healthy(_) | StartupAudioOutcome::Restored(_)
        )
    {
        *marker_target = None;
        true
    } else {
        false
    }
}

/// Registers `<plugin_dir>/NativeSeries/NativeQuit/audio_restore.txt` and spawns a startup
/// watcher that waits for the game's WASAPI audio sessions (up to 10 minutes, covering long
/// shader rebuilds) and keeps watching until gameplay UI is live + 8s so late-created engine
/// audio sessions cannot slip past an early intro/host audio session.
pub fn init_audio_restore(plugin_dir: Option<&std::path::Path>) {
    AUDIO_SHUTDOWN.store(false, Ordering::Release);
    GAMEPLAY_READY.store(false, Ordering::Release);
    let mut marker_target = if let Some(dir) = plugin_dir {
        let path = dir
            .join("NativeSeries")
            .join("NativeQuit")
            .join("audio_restore.txt");
        let _ = AUDIO_RESTORE_PATH.set(path.clone());
        crate::read_bounded_utf8(&path, crate::MAX_STATE_FILE_BYTES)
            .ok()
            .map(|raw| parse_audio_restore_marker(&raw))
    } else {
        None
    };

    let spawned = std::thread::Builder::new()
        .name("nq-audio-restore".into())
        .spawn(move || {
            let boot = Instant::now();
            let max_wait = Duration::from_secs(600);
            let mut first_session_at: Option<Instant> = None;
            let mut gameplay_ready_at: Option<Instant> = None;
            let mut max_healthy_seen: usize = 0;

            while boot.elapsed() < max_wait {
                if AUDIO_SHUTDOWN.load(Ordering::Acquire)
                    || AUDIO_FADED_BY_US.load(Ordering::Acquire)
                {
                    return;
                }
                if gameplay_ready_at.is_none() && GAMEPLAY_READY.load(Ordering::Acquire) {
                    gameplay_ready_at = Some(Instant::now());
                }

                // SAFETY: runs on this dedicated COM-initialized worker thread.
                let outcome =
                    unsafe { apply_startup_audio_restore(marker_target, max_healthy_seen) };
                match outcome {
                    StartupAudioOutcome::NoSessions => {
                        max_healthy_seen = 0;
                    }
                    StartupAudioOutcome::RestoreFailed => {}
                    StartupAudioOutcome::Healthy(count) | StartupAudioOutcome::Restored(count) => {
                        if consume_marker_after_outcome(&mut marker_target, outcome)
                            && !AUDIO_FADED_BY_US.load(Ordering::Acquire)
                        {
                            clear_audio_restore_marker();
                        }
                        let first = *first_session_at.get_or_insert_with(Instant::now);
                        max_healthy_seen = max_healthy_seen.max(count);

                        let min_settle_done = first.elapsed() >= Duration::from_secs(3);
                        let gameplay_settled = gameplay_ready_at
                            .is_some_and(|t| t.elapsed() >= Duration::from_secs(8));
                        let fallback_settled = first.elapsed() >= Duration::from_secs(90);

                        if min_settle_done && (gameplay_settled || fallback_settled) {
                            return;
                        }
                    }
                }

                let sleep_ms =
                    if first_session_at.is_none() && boot.elapsed() < Duration::from_secs(30) {
                        250
                    } else {
                        1_000
                    };
                std::thread::park_timeout(Duration::from_millis(sleep_ms));
            }
        })
        .ok();

    if let Some(handle) = spawned {
        *RESTORE_THREAD
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = Some(handle);
    }
}

/// Smoothly fades this process's Windows WASAPI audio sessions down to 0% over ~180 ms
/// (or restores the original volume if `fade_out == false`) on a helper thread.
pub fn set_process_audio_faded(fade_out: bool) {
    if fade_out {
        if AUDIO_FADED_BY_US.swap(true, Ordering::AcqRel) {
            return;
        }
        SAVED_AUDIO_VOL_CAPTURED.store(false, Ordering::Release);
    } else if !AUDIO_FADED_BY_US.swap(false, Ordering::AcqRel) {
        return;
    }
    let gen = AUDIO_GEN.fetch_add(1, Ordering::AcqRel).wrapping_add(1);
    if let Ok(h) = std::thread::Builder::new()
        .name("nq-audio-fade".into())
        .spawn(move || {
            // SAFETY: runs COM/WASAPI session fade on its own dedicated worker thread.
            unsafe {
                apply_process_audio_fade(fade_out, gen);
            }
        })
    {
        track_helper_thread(h);
    }
}

/// During an active Save & Quit shutdown we leave the process muted at 0% until termination
/// (relying on `audio_restore.txt` on the next launch) so late host audio teardown cannot blip
/// music back in; on non-quit unloads/hot-reloads we restore the pre-fade level immediately.
pub const fn should_restore_audio_on_shutdown(quitting: bool) -> bool {
    !quitting
}

/// Stops the startup watcher (joining it cleanly on non-quitting plugin unloads / hot-reloads
/// so an unmapped DLL never leaves a parked thread behind) and optionally restores the
/// pre-fade Volume Mixer level synchronously. Serialized against any in-flight fade-out thread
/// so the fade loop can never overwrite the restored volume. Intentionally leaves
/// `audio_restore.txt` intact across process exit so the next launch verifies and clears it.
pub fn shutdown_audio(join_watcher: bool, restore_volume: bool) {
    AUDIO_SHUTDOWN.store(true, Ordering::Release);
    let watcher = RESTORE_THREAD
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .take();
    if let Some(handle) = watcher {
        handle.thread().unpark();
        if join_watcher {
            let _ = handle.join();
        }
    }
    if !restore_volume {
        return;
    }
    AUDIO_GEN.fetch_add(1, Ordering::AcqRel);
    if !AUDIO_FADED_BY_US.swap(false, Ordering::AcqRel) {
        return;
    }
    let _guard = AUDIO_OP_LOCK.lock().unwrap_or_else(PoisonError::into_inner);
    if !SAVED_AUDIO_VOL_CAPTURED.swap(false, Ordering::AcqRel) {
        return;
    }
    let target = f32::from_bits(SAVED_AUDIO_VOL_BITS.load(Ordering::Acquire)).clamp(0.05, 1.0);
    // SAFETY: serialized under `AUDIO_OP_LOCK` and initializes/uninitializes COM locally.
    let _ = unsafe { apply_process_audio_restore(target) };
}

unsafe fn collect_session_volume(
    ctrl: *mut c_void,
    self_pid: u32,
    volumes: &mut Vec<(*mut c_void, f32, bool)>,
) {
    const IID_IAUDIO_SESSION_CONTROL2: Guid = Guid {
        d1: 0xBFB7_FF88,
        d2: 0x7239,
        d3: 0x4FC9,
        d4: [0x8F, 0xA2, 0x07, 0xC9, 0x50, 0xBE, 0x9C, 0x6D],
    };
    const IID_ISIMPLE_AUDIO_VOLUME: Guid = Guid {
        d1: 0x87CE_5498,
        d2: 0x68D6,
        d3: 0x44E5,
        d4: [0x92, 0x15, 0x6D, 0xA4, 0x7E, 0xF8, 0x83, 0xD8],
    };
    // SAFETY: caller passes a valid `IAudioSessionControl` COM pointer on a COM-initialized thread;
    // all temporary interfaces are released and retained `ISimpleAudioVolume` pointers are pushed
    // to `volumes` for caller release.
    unsafe {
        let ctrl2 = com_query_interface(ctrl, &IID_IAUDIO_SESSION_CONTROL2);
        if ctrl2.is_null() {
            return;
        }
        if let Some(mp) = com_method(ctrl2, 14) {
            let get_pid: unsafe extern "system" fn(*mut c_void, *mut u32) -> i32 =
                std::mem::transmute(mp);
            let mut pid = 0u32;
            if get_pid(ctrl2, &raw mut pid) >= 0 && pid == self_pid {
                let vol = com_query_interface(ctrl, &IID_ISIMPLE_AUDIO_VOLUME);
                if !vol.is_null() {
                    if let Some(mv) = com_method(vol, 4) {
                        let get_vol: unsafe extern "system" fn(*mut c_void, *mut f32) -> i32 =
                            std::mem::transmute(mv);
                        let mut cur = 1.0f32;
                        let _ = get_vol(vol, &raw mut cur);
                        let mut muted = 0i32;
                        if let Some(mgm) = com_method(vol, 6) {
                            let get_mute: unsafe extern "system" fn(*mut c_void, *mut i32) -> i32 =
                                std::mem::transmute(mgm);
                            let _ = get_mute(vol, &raw mut muted);
                        }
                        volumes.push((vol, cur.clamp(0.0, 1.0), muted != 0));
                    } else {
                        com_release(vol);
                    }
                }
            }
        }
        com_release(ctrl2);
    }
}

unsafe fn collect_device_audio_volumes(
    device: *mut c_void,
    self_pid: u32,
    volumes: &mut Vec<(*mut c_void, f32, bool)>,
) {
    const CLSCTX_INPROC_SERVER: u32 = 0x1;
    static IID_IAUDIO_SESSION_MANAGER2: Guid = Guid {
        d1: 0x77AA_99A0,
        d2: 0x1BD6,
        d3: 0x484F,
        d4: [0x8B, 0xC7, 0x2C, 0x65, 0x4C, 0x9A, 0x9B, 0x6F],
    };

    // SAFETY: caller passes a valid `IMMDevice` COM pointer on a COM-initialized thread; all
    // intermediate COM pointers are released before returning.
    unsafe {
        let Some(m) = com_method(device, 3) else {
            return;
        };
        let activate: unsafe extern "system" fn(
            *mut c_void,
            *const Guid,
            u32,
            *mut c_void,
            *mut *mut c_void,
        ) -> i32 = std::mem::transmute(m);
        let mut mgr = std::ptr::null_mut();
        if activate(
            device,
            &raw const IID_IAUDIO_SESSION_MANAGER2,
            CLSCTX_INPROC_SERVER,
            std::ptr::null_mut(),
            &raw mut mgr,
        ) < 0
            || mgr.is_null()
        {
            return;
        }

        if let Some(m) = com_method(mgr, 5) {
            let get_enum: unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> i32 =
                std::mem::transmute(m);
            let mut session_enum = std::ptr::null_mut();
            if get_enum(mgr, &raw mut session_enum) >= 0 && !session_enum.is_null() {
                if let (Some(mc), Some(ms)) =
                    (com_method(session_enum, 3), com_method(session_enum, 4))
                {
                    let get_count: unsafe extern "system" fn(*mut c_void, *mut i32) -> i32 =
                        std::mem::transmute(mc);
                    let get_session: unsafe extern "system" fn(
                        *mut c_void,
                        i32,
                        *mut *mut c_void,
                    ) -> i32 = std::mem::transmute(ms);
                    let mut count = 0i32;
                    if get_count(session_enum, &raw mut count) >= 0 {
                        for idx in 0..count {
                            let mut ctrl = std::ptr::null_mut();
                            if get_session(session_enum, idx, &raw mut ctrl) < 0 || ctrl.is_null() {
                                continue;
                            }
                            collect_session_volume(ctrl, self_pid, volumes);
                            com_release(ctrl);
                        }
                    }
                }
                com_release(session_enum);
            }
        }
        com_release(mgr);
    }
}

unsafe fn collect_own_audio_volumes() -> (Vec<(*mut c_void, f32, bool)>, bool) {
    const COINIT_MULTITHREADED: u32 = 0x0;
    const CLSCTX_INPROC_SERVER: u32 = 0x1;
    const E_RENDER: u32 = 0;
    const E_CONSOLE: u32 = 0;
    const DEVICE_STATE_ACTIVE: u32 = 0x1;
    static CLSID_MM_DEVICE_ENUMERATOR: Guid = Guid {
        d1: 0xBCDE_0395,
        d2: 0xE52F,
        d3: 0x467C,
        d4: [0x8E, 0x3D, 0xC4, 0x57, 0x92, 0x91, 0x69, 0x2E],
    };
    static IID_IMM_DEVICE_ENUMERATOR: Guid = Guid {
        d1: 0xA956_64D2,
        d2: 0x9614,
        d3: 0x4F35,
        d4: [0xA7, 0x46, 0xDE, 0x8D, 0xB6, 0x36, 0x17, 0xE6],
    };

    // SAFETY: initializes COM on this thread (returning `should_uninit` so caller balances it) and
    // releases all enumerator/collection/device COM pointers before returning `ISimpleAudioVolume`
    // handles owned by the caller.
    unsafe {
        let hr_init = CoInitializeEx(std::ptr::null_mut(), COINIT_MULTITHREADED);
        let should_uninit = hr_init >= 0;

        let mut volumes: Vec<(*mut c_void, f32, bool)> = Vec::new();
        let self_pid = GetCurrentProcessId();
        let mut enumerator = std::ptr::null_mut();
        if CoCreateInstance(
            &raw const CLSID_MM_DEVICE_ENUMERATOR,
            std::ptr::null_mut(),
            CLSCTX_INPROC_SERVER,
            &raw const IID_IMM_DEVICE_ENUMERATOR,
            &raw mut enumerator,
        ) >= 0
            && !enumerator.is_null()
        {
            let mut enumerated_any = false;
            if let Some(m) = com_method(enumerator, 3) {
                let enum_endpoints: unsafe extern "system" fn(
                    *mut c_void,
                    u32,
                    u32,
                    *mut *mut c_void,
                ) -> i32 = std::mem::transmute(m);
                let mut collection = std::ptr::null_mut();
                if enum_endpoints(
                    enumerator,
                    E_RENDER,
                    DEVICE_STATE_ACTIVE,
                    &raw mut collection,
                ) >= 0
                    && !collection.is_null()
                {
                    if let (Some(mc), Some(mi)) =
                        (com_method(collection, 3), com_method(collection, 4))
                    {
                        let get_count: unsafe extern "system" fn(*mut c_void, *mut u32) -> i32 =
                            std::mem::transmute(mc);
                        let item: unsafe extern "system" fn(
                            *mut c_void,
                            u32,
                            *mut *mut c_void,
                        ) -> i32 = std::mem::transmute(mi);
                        let mut count = 0u32;
                        if get_count(collection, &raw mut count) >= 0 && count > 0 {
                            enumerated_any = true;
                            for idx in 0..count {
                                let mut device = std::ptr::null_mut();
                                if item(collection, idx, &raw mut device) >= 0 && !device.is_null()
                                {
                                    collect_device_audio_volumes(device, self_pid, &mut volumes);
                                    com_release(device);
                                }
                            }
                        }
                    }
                    com_release(collection);
                }
            }
            if !enumerated_any {
                if let Some(m) = com_method(enumerator, 4) {
                    let get_default: unsafe extern "system" fn(
                        *mut c_void,
                        u32,
                        u32,
                        *mut *mut c_void,
                    ) -> i32 = std::mem::transmute(m);
                    let mut device = std::ptr::null_mut();
                    if get_default(enumerator, E_RENDER, E_CONSOLE, &raw mut device) >= 0
                        && !device.is_null()
                    {
                        collect_device_audio_volumes(device, self_pid, &mut volumes);
                        com_release(device);
                    }
                }
            }
            com_release(enumerator);
        }

        (volumes, should_uninit)
    }
}

unsafe fn set_and_verify_session_volume(vol: *mut c_void, prev_vol: f32, level: f32) -> bool {
    let clamped = level.clamp(0.0, 1.0);
    // SAFETY: caller passes a valid `ISimpleAudioVolume` COM pointer on a COM-initialized thread.
    unsafe {
        let Some(mv) = com_method(vol, 3) else {
            return false;
        };
        let set_vol: unsafe extern "system" fn(*mut c_void, f32, *const Guid) -> i32 =
            std::mem::transmute(mv);
        if set_vol(vol, clamped, std::ptr::null()) < 0 {
            return false;
        }
        // Only clear mute when recovering a 0%-volume session (in case Windows auto-flagged
        // mute at 0), never unmuting a session the user manually muted at a normal volume.
        let unmuted_zero = prev_vol <= 0.01;
        if unmuted_zero {
            if let Some(mm) = com_method(vol, 5) {
                let set_mute: unsafe extern "system" fn(*mut c_void, i32, *const Guid) -> i32 =
                    std::mem::transmute(mm);
                if set_mute(vol, 0, std::ptr::null()) < 0 {
                    return false;
                }
            }
        }
        if let Some(mgv) = com_method(vol, 4) {
            let get_vol: unsafe extern "system" fn(*mut c_void, *mut f32) -> i32 =
                std::mem::transmute(mgv);
            let mut cur = 0.0f32;
            if get_vol(vol, &raw mut cur) >= 0 && cur < clamped - 0.02 {
                return false;
            }
        }
        if unmuted_zero {
            if let Some(mgm) = com_method(vol, 6) {
                let get_mute: unsafe extern "system" fn(*mut c_void, *mut i32) -> i32 =
                    std::mem::transmute(mgm);
                let mut muted = 0i32;
                if get_mute(vol, &raw mut muted) >= 0 && muted != 0 {
                    return false;
                }
            }
        }
        true
    }
}

unsafe fn apply_startup_audio_restore(
    marker_target: Option<f32>,
    prev_seen: usize,
) -> StartupAudioOutcome {
    let _guard = AUDIO_OP_LOCK.lock().unwrap_or_else(PoisonError::into_inner);
    if AUDIO_FADED_BY_US.load(Ordering::Acquire) {
        return StartupAudioOutcome::Healthy(prev_seen);
    }
    // SAFETY: enumerates and updates this process's own WASAPI sessions, releasing every COM
    // pointer and matching `CoUninitialize` before returning.
    unsafe {
        let (volumes, should_uninit) = collect_own_audio_volumes();
        let count = volumes.len();
        if count == 0 {
            if should_uninit {
                CoUninitialize();
            }
            return StartupAudioOutcome::NoSessions;
        }
        let states: Vec<(f32, bool)> = volumes.iter().map(|&(_, v, m)| (v, m)).collect();
        let plan = plan_startup_audio_restore(marker_target, &states, prev_seen);
        let mut any_restored = None;
        let mut all_ok = true;
        for ((vol, prev_v, _), target) in volumes.into_iter().zip(plan) {
            if let Some(level) = target {
                if set_and_verify_session_volume(vol, prev_v, level) {
                    any_restored = Some(level);
                } else {
                    all_ok = false;
                }
            }
            com_release(vol);
        }
        if should_uninit {
            CoUninitialize();
        }
        if !all_ok {
            StartupAudioOutcome::RestoreFailed
        } else if let Some(level) = any_restored {
            log::line(&format!(
                "NativeQuit: restored Volume Mixer level to {:.0}% (marker={}, sessions={count})",
                level * 100.0,
                marker_target.is_some()
            ));
            StartupAudioOutcome::Restored(count)
        } else {
            StartupAudioOutcome::Healthy(count)
        }
    }
}

unsafe fn apply_process_audio_restore(target: f32) -> bool {
    // SAFETY: enumerates and restores this process's WASAPI sessions, releasing all COM handles
    // and balancing `CoInitializeEx` before returning.
    unsafe {
        let (volumes, should_uninit) = collect_own_audio_volumes();
        let mut any_ok = false;
        for (vol, prev_v, _) in volumes {
            if prev_v >= target - 0.02 || set_and_verify_session_volume(vol, prev_v, target) {
                any_ok = true;
            }
            com_release(vol);
        }
        if should_uninit {
            CoUninitialize();
        }
        any_ok
    }
}

unsafe fn apply_process_audio_fade(fade_out: bool, gen: u64) {
    if fade_out {
        let (audible, should_uninit) = {
            let _guard = AUDIO_OP_LOCK.lock().unwrap_or_else(PoisonError::into_inner);
            if AUDIO_GEN.load(Ordering::Acquire) != gen
                || !AUDIO_FADED_BY_US.load(Ordering::Acquire)
            {
                return;
            }
            // SAFETY: collects this process's WASAPI session pointers on this COM thread and
            // releases any non-audible handles immediately.
            unsafe {
                let (volumes, should_uninit) = collect_own_audio_volumes();
                let states: Vec<(f32, bool)> = volumes.iter().map(|&(_, v, m)| (v, m)).collect();
                let Some(saved_vol) = select_prefade_volume(&states) else {
                    for (vol, _, _) in volumes {
                        com_release(vol);
                    }
                    if should_uninit {
                        CoUninitialize();
                    }
                    AUDIO_FADED_BY_US.store(false, Ordering::Release);
                    return;
                };
                SAVED_AUDIO_VOL_BITS.store(saved_vol.to_bits(), Ordering::Release);
                SAVED_AUDIO_VOL_CAPTURED.store(true, Ordering::Release);
                write_audio_restore_marker(saved_vol);

                let mut audible = Vec::with_capacity(volumes.len());
                for (vol, start, muted) in volumes {
                    if !muted && start > 0.01 {
                        audible.push((vol, start));
                    } else {
                        com_release(vol);
                    }
                }
                (audible, should_uninit)
            }
        };
        if !audible.is_empty() {
            const STEPS: u32 = 15;
            for step in 1..=STEPS {
                {
                    let _guard = AUDIO_OP_LOCK.lock().unwrap_or_else(PoisonError::into_inner);
                    if AUDIO_GEN.load(Ordering::Acquire) != gen
                        || !AUDIO_FADED_BY_US.load(Ordering::Acquire)
                    {
                        break;
                    }
                    let frac = 1.0 - (step as f32 / STEPS as f32);
                    for &(vol, start) in &audible {
                        // SAFETY: `vol` is a live `ISimpleAudioVolume` handle owned by `audible`.
                        unsafe {
                            if let Some(mv) = com_method(vol, 3) {
                                let set_vol: unsafe extern "system" fn(
                                    *mut c_void,
                                    f32,
                                    *const Guid,
                                )
                                    -> i32 = std::mem::transmute(mv);
                                let _ =
                                    set_vol(vol, (start * frac).clamp(0.0, 1.0), std::ptr::null());
                            }
                        }
                    }
                }
                if step < STEPS {
                    std::thread::park_timeout(Duration::from_millis(12));
                }
            }
            for (vol, _) in audible {
                // SAFETY: releases every remaining `ISimpleAudioVolume` handle collected above.
                unsafe { com_release(vol) };
            }
        }
        if should_uninit {
            // SAFETY: balances the `CoInitializeEx` performed in `collect_own_audio_volumes`.
            unsafe { CoUninitialize() };
        }
    } else {
        let _guard = AUDIO_OP_LOCK.lock().unwrap_or_else(PoisonError::into_inner);
        if AUDIO_GEN.load(Ordering::Acquire) != gen {
            return;
        }
        if !SAVED_AUDIO_VOL_CAPTURED.swap(false, Ordering::AcqRel) {
            return;
        }
        let restore = f32::from_bits(SAVED_AUDIO_VOL_BITS.load(Ordering::Acquire)).clamp(0.05, 1.0);
        // SAFETY: serialized under `AUDIO_OP_LOCK` on this worker thread.
        if unsafe { apply_process_audio_restore(restore) } {
            clear_audio_restore_marker();
        }
    }
}

static EXIT_REQUESTED: AtomicBool = AtomicBool::new(false);
static LAST_GAME_WINDOW: AtomicIsize = AtomicIsize::new(0);
static LAST_GAME_WINDOW_AREA: AtomicI64 = AtomicI64::new(0);

/// How long a host gets to act on the close command before a plain `WM_CLOSE` follows.
const EXIT_CLOSE_FALLBACK_MS: u64 = 3_000;
/// How long the game may keep its window open after being asked to close.
const EXIT_WINDOW_WAIT_MS: u64 = 10_000;
/// How long the game may keep unloading after its window is gone. Past this the
/// process is stuck (it holds its textures and buffers without showing anything),
/// so it is ended instead of left behind.
const EXIT_TEARDOWN_GRACE_MS: u64 = 4_000;

struct WindowSearch {
    pid: u32,
    best_hwnd: HWND,
    best_area: i64,
}

fn candidate_window_area(style: u32, ex_style: u32, width: i64, height: i64) -> Option<i64> {
    // Reject child, tool, transparent, and no-activate overlay windows so HUD overlays never
    // shadow the real game window. Plain `WS_EX_LAYERED` windows without those overlay flags
    // are penalized (`area / 4`) rather than hard-rejected in case a host uses layered swapchains.
    if (style & WS_CHILD) != 0 || is_overlay_ex_style(ex_style) {
        return None;
    }
    // Minimized top-level windows report an iconic ~160x28 rect at (-32000, -32000);
    // accept them with fallback priority 1 so Alt-Tab/minimize during Save & Quit still
    // receives `WM_SYSCOMMAND` `SC_CLOSE` while any full-sized visible window wins.
    if (style & WS_MINIMIZE) != 0 {
        return Some(1);
    }
    if width < 320 || height < 200 {
        return None;
    }
    let area = width.saturating_mul(height);
    if (ex_style & WS_EX_LAYERED) != 0 {
        Some((area / 4).max(2))
    } else {
        Some(area)
    }
}

struct CloseOwnWindowsCtx {
    pid: u32,
    send_msg: Option<(u32, WPARAM)>,
    found_visible: bool,
}

unsafe extern "system" fn close_own_windows(hwnd: HWND, ctx_param: LPARAM) -> BOOL {
    // SAFETY: `EnumWindows` passes valid top-level `hwnd` handles and `ctx_param` points to a
    // stack-allocated `CloseOwnWindowsCtx` alive for the synchronous enumeration.
    unsafe {
        let ctx = &mut *(ctx_param as *mut CloseOwnWindowsCtx);
        let mut win_pid: u32 = 0;
        GetWindowThreadProcessId(hwnd, &raw mut win_pid);
        if win_pid != ctx.pid
            || IsWindowVisible(hwnd) == 0
            || GetAncestor(hwnd, GA_ROOTOWNER) != hwnd
        {
            return 1;
        }
        let style = GetWindowLongW(hwnd, GWL_STYLE) as u32;
        let ex_style = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
        if (style & WS_CHILD) != 0 || is_overlay_ex_style(ex_style) {
            return 1;
        }
        ctx.found_visible = true;
        if let Some((msg, wparam)) = ctx.send_msg {
            PostMessageW(hwnd, msg, wparam, 0);
        }
    }
    1
}

fn post_to_own_top_windows(pid: u32, send_msg: Option<(u32, WPARAM)>) -> bool {
    let mut ctx = CloseOwnWindowsCtx {
        pid,
        send_msg,
        found_visible: false,
    };
    // SAFETY: `ctx` outlives the synchronous `EnumWindows` call.
    unsafe {
        EnumWindows(Some(close_own_windows), (&raw mut ctx) as LPARAM);
    }
    ctx.found_visible
}

/// Remembers the largest visible root-owner top-level window of this process: the game's
/// own window (windowed, borderless fullscreen, or minimized). Child, tool, owned, and
/// overlay windows are skipped so we never target an overlay window instead of the title.
unsafe extern "system" fn pick_game_window(hwnd: HWND, search_param: LPARAM) -> BOOL {
    // SAFETY: `find_game_window` passes a live mutable `WindowSearch` pointer via `search_param`,
    // and `EnumWindows` executes synchronously on the same stack frame.
    unsafe {
        let search = &mut *(search_param as *mut WindowSearch);
        let mut win_pid: u32 = 0;
        GetWindowThreadProcessId(hwnd, &raw mut win_pid);
        if win_pid != search.pid
            || IsWindowVisible(hwnd) == 0
            || GetAncestor(hwnd, GA_ROOTOWNER) != hwnd
        {
            return 1;
        }
        let style = GetWindowLongW(hwnd, GWL_STYLE) as u32;
        let ex_style = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
        let mut rect = RECT {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        };
        if GetWindowRect(hwnd, &raw mut rect) == 0 {
            return 1;
        }
        let width = i64::from(rect.right - rect.left);
        let height = i64::from(rect.bottom - rect.top);
        let Some(area) = candidate_window_area(style, ex_style, width, height) else {
            return 1;
        };
        if area > search.best_area {
            search.best_area = area;
            search.best_hwnd = hwnd;
        }
    }
    1
}

fn validate_own_game_window(hwnd: HWND, pid: u32) -> Option<i64> {
    if hwnd.is_null() {
        return None;
    }
    // SAFETY: read-only Win32 window queries on `hwnd`.
    unsafe {
        if IsWindow(hwnd) == 0
            || IsWindowVisible(hwnd) == 0
            || GetAncestor(hwnd, GA_ROOTOWNER) != hwnd
        {
            return None;
        }
        let mut win_pid: u32 = 0;
        GetWindowThreadProcessId(hwnd, &raw mut win_pid);
        if win_pid != pid {
            return None;
        }
        let style = GetWindowLongW(hwnd, GWL_STYLE) as u32;
        let ex_style = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
        let mut rect = RECT {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        };
        if GetWindowRect(hwnd, &raw mut rect) == 0 {
            return None;
        }
        candidate_window_area(
            style,
            ex_style,
            i64::from(rect.right - rect.left),
            i64::from(rect.bottom - rect.top),
        )
    }
}

fn find_game_window() -> Option<HWND> {
    // SAFETY: `GetCurrentProcessId` takes no pointers and is always safe to call.
    let pid = unsafe { GetCurrentProcessId() };
    // Prefer the process's own visible root foreground window first (exact target of Alt+F4),
    // skipping child/tool/overlay windows.
    if let Some(fg) = foreground_own_window() {
        if let Some(area) = validate_own_game_window(fg, pid) {
            LAST_GAME_WINDOW.store(fg as isize, Ordering::Relaxed);
            LAST_GAME_WINDOW_AREA.store(area, Ordering::Relaxed);
            return Some(fg);
        }
    }
    // Fast path: revalidate our cached game HWND before walking the entire desktop via
    // `EnumWindows` (prevents 2x per-frame desktop enumerations behind click-through overlays).
    let cached = LAST_GAME_WINDOW.load(Ordering::Relaxed);
    if cached != 0 {
        let hwnd = cached as HWND;
        if let Some(area) = validate_own_game_window(hwnd, pid) {
            LAST_GAME_WINDOW_AREA.store(area, Ordering::Relaxed);
            return Some(hwnd);
        }
    }
    let mut search = WindowSearch {
        pid,
        best_hwnd: std::ptr::null_mut(),
        best_area: 0,
    };
    // SAFETY: `search` outlives the synchronous `EnumWindows` call.
    unsafe {
        EnumWindows(Some(pick_game_window), (&raw mut search) as LPARAM);
    }
    if !search.best_hwnd.is_null() {
        LAST_GAME_WINDOW.store(search.best_hwnd as isize, Ordering::Relaxed);
        LAST_GAME_WINDOW_AREA.store(search.best_area, Ordering::Relaxed);
        return Some(search.best_hwnd);
    }
    if cached != 0 {
        let hwnd = cached as HWND;
        // SAFETY: read-only Win32 queries verifying `cached` still belongs to our PID and is
        // neither a child window nor an overlay window.
        let still_own_top = unsafe {
            if IsWindow(hwnd) != 0 {
                let mut win_pid: u32 = 0;
                GetWindowThreadProcessId(hwnd, &raw mut win_pid);
                let style = GetWindowLongW(hwnd, GWL_STYLE) as u32;
                let ex_style = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
                win_pid == pid && (style & WS_CHILD) == 0 && !is_overlay_ex_style(ex_style)
            } else {
                false
            }
        };
        if still_own_top {
            return Some(hwnd);
        }
    }
    None
}

/// Requests a graceful exit through the game window's close command and ends the
/// process if the title does not finish unloading on its own.
///
/// `SC_CLOSE` is what Alt+F4 and the close button send. A host may shut the title down
/// there and leave a bare `WM_CLOSE` to `DefWindowProcW`, which only destroys the window
/// while the title keeps running. Hosts without such a handler get their `WM_CLOSE` from
/// `DefWindowProcW` as before.
pub fn request_clean_exit() {
    if EXIT_REQUESTED.swap(true, Ordering::AcqRel) {
        return;
    }
    // SAFETY: `GetCurrentProcessId` takes no pointers and is always safe to call.
    let pid = unsafe { GetCurrentProcessId() };
    let game_window = find_game_window();
    if let Some(hwnd) = game_window {
        // SAFETY: `hwnd` was resolved as our process's main window; posting `SC_CLOSE` requests
        // a clean shutdown.
        unsafe {
            PostMessageW(hwnd, WM_SYSCOMMAND, SC_CLOSE as WPARAM, 0);
        }
    } else {
        let _ = post_to_own_top_windows(pid, Some((WM_SYSCOMMAND, SC_CLOSE as WPARAM)));
    }
    log::line("NativeQuit: user confirmed quit; closing the game window");
    // A window handle is not `Send`, so the watcher thread carries it as an integer.
    let watched = game_window.map_or(0, |hwnd| hwnd as isize);
    let _ = std::thread::Builder::new()
        .name("nq-exit-fallback".into())
        .spawn(move || {
            let asked = Instant::now();
            let deadline = asked + Duration::from_millis(EXIT_WINDOW_WAIT_MS);
            let mut fell_back = false;
            while Instant::now() < deadline {
                std::thread::sleep(Duration::from_millis(250));
                let gone = if watched == 0 {
                    !post_to_own_top_windows(pid, None)
                } else {
                    let hwnd = watched as HWND;
                    // SAFETY: `IsWindow` and `IsWindowVisible` safely query window validity.
                    unsafe { IsWindow(hwnd) == 0 || IsWindowVisible(hwnd) == 0 }
                };
                if gone {
                    break;
                }
                if !fell_back && asked.elapsed() >= Duration::from_millis(EXIT_CLOSE_FALLBACK_MS) {
                    fell_back = true;
                    if watched != 0 {
                        // SAFETY: fallback `WM_CLOSE` to our own window after `SC_CLOSE` grace period.
                        unsafe { PostMessageW(watched as HWND, WM_CLOSE, 0, 0) };
                    } else {
                        let _ = post_to_own_top_windows(pid, Some((WM_CLOSE, 0)));
                    }
                }
            }
            // Keep audio muted through the teardown grace period so the host's audio threads
            // cannot emit a late music blip while closing. `audio_restore.txt` was written
            // before fading out, so `init_audio_restore` restores Volume Mixer on next launch.
            std::thread::sleep(Duration::from_millis(EXIT_TEARDOWN_GRACE_MS));
            log::line("NativeQuit: the game did not finish unloading; ending the process");
            // `ExitProcess` runs every loaded DLL's process-detach handler, and the
            // title's own threads are usually still inside Direct3D at this point, so
            // it can block there and leave a window-less process holding its memory.
            // `TerminateProcess` does not call those handlers, so it always finishes.
            // SAFETY: user explicitly confirmed quit and teardown grace expired; terminates self.
            unsafe {
                let killed = TerminateProcess(GetCurrentProcess(), 0);
                if killed == 0 {
                    ExitProcess(0);
                }
            }
        });
}

#[cfg(test)]
mod tests {
    use super::{
        action_from_vk, ModalAction, ModalButton, ModalOutcome, MouseTracker, QuitModalState,
        VK_ESCAPE, VK_LEFT, VK_RETURN, VK_RIGHT,
    };

    #[test]
    fn defaults_to_cancel_and_handles_navigation_and_confirm() {
        let mut st = QuitModalState::new();
        st.open(false);
        assert_eq!(st.selected, ModalButton::Cancel);

        // Confirm (A/Cross/B/Enter) immediately quits.
        st.apply(ModalAction::Confirm, 0);
        assert_eq!(st.take_outcome(), ModalOutcome::Quit);

        // Cancel (B/Circle/A/Esc) immediately closes without quitting.
        st.open(false);
        st.apply(ModalAction::Left, 0);
        assert_eq!(st.selected, ModalButton::Quit);
        st.apply(ModalAction::Cancel, 0);
        assert_eq!(st.take_outcome(), ModalOutcome::Close);
    }

    #[test]
    fn choices_save_by_default_and_need_a_move_to_quit_without_saving() {
        let mut st = QuitModalState::new();
        st.open(true);
        st.apply(ModalAction::Confirm, 0);
        assert_eq!(st.take_outcome(), ModalOutcome::Quit);

        st.open(true);
        st.apply(ModalAction::Left, 1_000);
        assert_eq!(st.take_outcome(), ModalOutcome::None);
        st.apply(ModalAction::Confirm, 1_010);
        assert_eq!(st.take_outcome(), ModalOutcome::QuitWithoutSaving);

        // Right never moves focus onto Cancel; it stays on Save and quit.
        st.open(true);
        st.apply(ModalAction::Right, 1_000);
        assert_eq!(st.selected, ModalButton::Quit);
        st.apply(ModalAction::Confirm, 1_010);
        assert_eq!(st.take_outcome(), ModalOutcome::Quit);

        // Moving Left then Right returns to Save and quit.
        st.open(true);
        st.apply(ModalAction::Left, 1_000);
        assert_eq!(st.selected, ModalButton::QuitWithoutSaving);
        st.apply(ModalAction::Right, 1_200);
        assert_eq!(st.selected, ModalButton::Quit);

        // Cancel closes whatever is selected.
        st.open(true);
        st.apply(ModalAction::Left, 1_000);
        st.apply(ModalAction::Cancel, 1_010);
        assert_eq!(st.take_outcome(), ModalOutcome::Close);
    }

    #[test]
    fn one_press_reported_twice_moves_once() {
        let mut st = QuitModalState::new();
        st.open(true);
        st.apply(ModalAction::Left, 1_000);
        st.apply(ModalAction::Left, 1_016);
        assert_eq!(st.selected, ModalButton::QuitWithoutSaving);
        st.apply(ModalAction::Right, 2_000);
        st.apply(ModalAction::Right, 2_016);
        assert_eq!(st.selected, ModalButton::Quit);
    }

    #[test]
    fn vk_mapping_handles_arrows_enter_and_esc() {
        assert_eq!(action_from_vk(VK_LEFT), Some(ModalAction::Left));
        assert_eq!(action_from_vk(VK_RIGHT), Some(ModalAction::Right));
        assert_eq!(action_from_vk(VK_RETURN), Some(ModalAction::Confirm));
        assert_eq!(action_from_vk(VK_ESCAPE), Some(ModalAction::Cancel));
    }

    #[test]
    fn stationary_mouse_does_not_steal_focus() {
        let mut mt = MouseTracker::new();
        mt.reset_on_open();
        let s1 = mt.update(300.0, 200.0, false);
        assert!(!s1.moved);
        assert!(!s1.clicked);
        let s2 = mt.update(300.5, 200.5, false);
        assert!(!s2.moved);
        let s3 = mt.update(310.0, 200.0, true);
        assert!(s3.moved);
        assert!(s3.clicked);
    }

    #[test]
    fn gamepad_kind_classifies_playstation_nintendo_and_xbox() {
        use super::GamepadKind;
        for ps in [4, 5, 6] {
            assert_eq!(GamepadKind::from_sdl_type(ps), GamepadKind::PlayStation);
        }
        for nin in [7, 8, 9, 10] {
            assert_eq!(GamepadKind::from_sdl_type(nin), GamepadKind::Nintendo);
        }
        for xb in [0, 1, 2, 3, 99] {
            assert_eq!(GamepadKind::from_sdl_type(xb), GamepadKind::Xbox);
        }
        assert_eq!(
            GamepadKind::from_u8(GamepadKind::Xbox as u8),
            GamepadKind::Xbox
        );
        assert_eq!(
            GamepadKind::from_u8(GamepadKind::PlayStation as u8),
            GamepadKind::PlayStation
        );
        assert_eq!(
            GamepadKind::from_u8(GamepadKind::Nintendo as u8),
            GamepadKind::Nintendo
        );
        assert_eq!(GamepadKind::from_u8(255), GamepadKind::Xbox);
    }

    #[test]
    fn audio_restore_marker_and_stuck_zero_recovery() {
        use super::{
            parse_audio_restore_marker, plan_startup_audio_restore, select_prefade_volume,
        };
        assert!((parse_audio_restore_marker("0.7500\n") - 0.75).abs() < 1e-4);
        assert!((parse_audio_restore_marker("0.0000") - 1.0).abs() < 1e-4);
        assert!((parse_audio_restore_marker("invalid") - 1.0).abs() < 1e-4);
        assert!((parse_audio_restore_marker("2.5") - 1.0).abs() < 1e-4);

        // Prefade volume picks max audible unmuted session, or None when already silent.
        assert_eq!(select_prefade_volume(&[]), None);
        assert_eq!(select_prefade_volume(&[(0.0, false), (0.8, true)]), None);
        assert_eq!(
            select_prefade_volume(&[(0.15, false), (0.85, false), (1.0, true)]),
            Some(0.85)
        );

        // No sessions yet -> empty plan.
        assert!(plan_startup_audio_restore(Some(0.8), &[], 0).is_empty());
        assert!(plan_startup_audio_restore(None, &[], 0).is_empty());

        // Marker present -> restores any session below target - 0.02, leaves healthy or
        // intentionally user-muted-at-normal-volume sessions untouched.
        assert_eq!(
            plan_startup_audio_restore(Some(0.65), &[(0.0, false)], 0),
            vec![Some(0.65)]
        );
        assert_eq!(
            plan_startup_audio_restore(Some(0.8), &[(0.8, false), (0.3, false)], 1),
            vec![None, Some(0.8)]
        );
        assert_eq!(
            plan_startup_audio_restore(Some(0.8), &[(0.8, true)], 0),
            vec![None]
        );

        // No marker -> recovers stuck <= 1% sessions (even alongside a healthy secondary
        // endpoint!) and catches late-opened sessions when count increases, without
        // re-overwriting once all seen sessions were already inspected.
        assert_eq!(
            plan_startup_audio_restore(None, &[(0.0, false)], 0),
            vec![Some(1.0)]
        );
        assert_eq!(
            plan_startup_audio_restore(None, &[(0.75, false), (0.0, false)], 0),
            vec![None, Some(0.75)]
        );
        assert_eq!(
            plan_startup_audio_restore(None, &[(0.75, false), (0.0, false)], 1),
            vec![None, Some(0.75)]
        );
        assert_eq!(
            plan_startup_audio_restore(None, &[(0.0, false)], 1),
            vec![None]
        );
        assert_eq!(
            plan_startup_audio_restore(None, &[(0.4, false), (0.7, true)], 0),
            vec![None, None]
        );
    }

    #[test]
    fn xinput_empty_slot_cooldown_gates_reprobes() {
        use super::should_probe_xinput_slot;
        assert!(should_probe_xinput_slot(0, 0));
        assert!(should_probe_xinput_slot(500, 0));
        assert!(!should_probe_xinput_slot(500, 2_500));
        assert!(!should_probe_xinput_slot(2_499, 2_500));
        assert!(should_probe_xinput_slot(2_500, 2_500));
        assert!(should_probe_xinput_slot(3_000, 2_500));
    }

    #[test]
    fn keyboard_and_gamepad_pollers_suppress_unfocused_modifier_and_refocus_edges() {
        use super::{
            candidate_window_area, scale_client_to_viewport, GamepadPoller, KeyboardPoller,
            WS_CHILD, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TRANSPARENT,
            WS_MINIMIZE, XINPUT_A, XINPUT_B,
        };
        use std::time::{Duration, Instant};

        let t0 = Instant::now();
        let mut kb = KeyboardPoller::new();
        // Enter (index 8 in POLLED_VKS) pressed while unfocused or with Alt held (ready = false)
        // must not fire, and must stay latched when focus/modifier clears while still held.
        let enter_bit = 1u16 << 8;
        assert!(kb.step_mask(enter_bit, false, t0).is_empty());
        assert!(kb
            .step_mask(enter_bit, true, t0 + Duration::from_millis(200))
            .is_empty());
        // Releasing and pressing cleanly while focused fires Confirm.
        assert!(kb
            .step_mask(0, true, t0 + Duration::from_millis(220))
            .is_empty());
        assert_eq!(
            kb.step_mask(enter_bit, true, t0 + Duration::from_millis(240)),
            vec![ModalAction::Confirm]
        );

        let mut pad = GamepadPoller::new();
        assert!(pad.step_mask(XINPUT_B, false, t0).is_empty());
        assert!(pad
            .step_mask(XINPUT_B, true, t0 + Duration::from_millis(200))
            .is_empty());
        assert!(pad
            .step_mask(0, true, t0 + Duration::from_millis(220))
            .is_empty());
        assert_eq!(
            pad.step_mask(XINPUT_A, true, t0 + Duration::from_millis(240)),
            vec![ModalAction::Confirm]
        );

        // Viewport coordinate scaling maps DPI-scaled client rects onto VISE viewport coords.
        let (vx, vy) = scale_client_to_viewport(1280.0, 720.0, 2560.0, 1440.0, 1920.0, 1080.0);
        assert!((vx - 960.0).abs() < 1e-3 && (vy - 540.0).abs() < 1e-3);

        // Minimized game windows (160x28 iconic rect) are accepted while tool/child windows are rejected.
        assert_eq!(candidate_window_area(WS_MINIMIZE, 0, 160, 28), Some(1));
        assert_eq!(candidate_window_area(0, 0, 1920, 1080), Some(1920 * 1080));
        assert_eq!(candidate_window_area(0, 0, 160, 28), None);
        assert_eq!(candidate_window_area(WS_CHILD, 0, 1920, 1080), None);
        assert_eq!(candidate_window_area(0, WS_EX_TOOLWINDOW, 1920, 1080), None);
        // Full-viewport transparent or no-activate overlays must never shadow the game window;
        // plain WS_EX_LAYERED without overlay flags is penalized (area / 4) instead of rejected.
        assert_eq!(
            candidate_window_area(0, WS_EX_TRANSPARENT, 2560, 1440),
            None
        );
        assert_eq!(candidate_window_area(0, WS_EX_NOACTIVATE, 2560, 1440), None);
        assert_eq!(
            candidate_window_area(0, WS_EX_LAYERED | WS_EX_TRANSPARENT, 2560, 1440),
            None
        );
        assert_eq!(
            candidate_window_area(0, WS_EX_LAYERED, 2560, 1440),
            Some((2560 * 1440) / 4)
        );
    }

    #[test]
    fn marker_consumption_and_post_key_release_gameinput_holdoff() {
        use super::{
            consume_marker_after_outcome, filter_gameinput_fallback, is_kb_or_mod_recently_active,
            plan_startup_audio_restore, StartupAudioOutcome, KB_GAMEINPUT_HOLDOFF_MS, XINPUT_A,
        };

        // Marker is consumed immediately on Restored or Healthy so a late-created 2nd WASAPI
        // session cannot overwrite manual user Volume Mixer changes.
        let mut marker = Some(0.8);
        assert!(!consume_marker_after_outcome(
            &mut marker,
            StartupAudioOutcome::NoSessions
        ));
        assert_eq!(marker, Some(0.8));
        assert!(!consume_marker_after_outcome(
            &mut marker,
            StartupAudioOutcome::RestoreFailed
        ));
        assert_eq!(marker, Some(0.8));
        assert!(consume_marker_after_outcome(
            &mut marker,
            StartupAudioOutcome::Restored(1)
        ));
        assert_eq!(marker, None);
        // With marker cleared, user lowering session 1 to 0.45 and opening session 2 at 0.45 is untouched.
        assert_eq!(
            plan_startup_audio_restore(marker, &[(0.45, false), (0.45, false)], 1),
            vec![None, None]
        );
        // Healthy outcome also consumes an active marker.
        let mut marker2 = Some(0.75);
        assert!(consume_marker_after_outcome(
            &mut marker2,
            StartupAudioOutcome::Healthy(1)
        ));
        assert_eq!(marker2, None);

        // 250ms post-key-release holdoff keeps GameInput suppressed right after key release.
        assert!(is_kb_or_mod_recently_active(true, 0, 1_000));
        assert!(is_kb_or_mod_recently_active(false, 1_000, 1_100));
        assert!(is_kb_or_mod_recently_active(
            false,
            1_000,
            1_000 + KB_GAMEINPUT_HOLDOFF_MS - 1
        ));
        assert!(!is_kb_or_mod_recently_active(
            false,
            1_000,
            1_000 + KB_GAMEINPUT_HOLDOFF_MS
        ));
        assert_eq!(
            filter_gameinput_fallback(
                false,
                is_kb_or_mod_recently_active(false, 1_000, 1_150),
                XINPUT_A,
                true
            ),
            (0, false)
        );
        assert_eq!(
            filter_gameinput_fallback(
                false,
                is_kb_or_mod_recently_active(false, 1_000, 1_250),
                XINPUT_A,
                true
            ),
            (XINPUT_A, true)
        );
    }

    #[test]
    fn pad_x_shortcut_triggers_quit_without_saving_only_in_choices_mode() {
        use super::{GamepadPoller, XINPUT_X};
        use std::time::{Duration, Instant};

        let t0 = Instant::now();
        let mut pad = GamepadPoller::new();
        assert!(pad.step_mask(0, true, t0).is_empty());
        assert_eq!(
            pad.step_mask(XINPUT_X, true, t0 + Duration::from_millis(200)),
            vec![ModalAction::QuitWithoutSaving]
        );
        let mut st = QuitModalState::new();
        st.open(true);
        st.apply(ModalAction::QuitWithoutSaving, 500);
        assert_eq!(st.take_outcome(), ModalOutcome::QuitWithoutSaving);
        st.open(false);
        st.apply(ModalAction::QuitWithoutSaving, 600);
        assert_eq!(st.take_outcome(), ModalOutcome::None);
    }

    #[test]
    fn external_overlay_focus_and_shutdown_audio_policy() {
        use super::{
            is_modal_input_focused, is_overlay_ex_style, should_restore_audio_on_shutdown,
            WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TRANSPARENT,
        };

        // Own foreground window always receives modal input.
        assert!(is_modal_input_focused(true, 100, 0, false, false));
        // Minimized/hidden game window always blocks external foreground input.
        assert!(!is_modal_input_focused(false, 200, 200, true, false));
        assert!(!is_modal_input_focused(false, 0, 0, false, false));
        // Transient null foreground or click-through/tool/no-activate overlay stays allowed.
        assert!(is_modal_input_focused(false, 0, 0, false, true));
        assert!(is_modal_input_focused(false, 200, 0, true, true));
        assert!(is_overlay_ex_style(WS_EX_TRANSPARENT));
        assert!(is_overlay_ex_style(WS_EX_NOACTIVATE));
        assert!(is_overlay_ex_style(WS_EX_TOOLWINDOW));
        assert!(!is_overlay_ex_style(0));
        // External fullscreen scaling wrapper that was already foreground when the modal opened
        // stays allowed, while Alt-Tabbing to any other app (300 != 200) is blocked.
        assert!(is_modal_input_focused(false, 200, 200, false, true));
        assert!(!is_modal_input_focused(false, 300, 200, false, true));
        assert!(!is_modal_input_focused(false, 300, 0, false, true));

        // Audio restores on hot-unload/non-quit shutdown, but stays silent during confirmed quit.
        assert!(should_restore_audio_on_shutdown(false));
        assert!(!should_restore_audio_on_shutdown(true));

        // After initial marker restore succeeded, user lowering Volume Mixer is preserved.
        assert_eq!(
            super::plan_startup_audio_restore(Some(0.8), &[(0.3, false)], 1),
            vec![None]
        );

        // Virtual GameInput fallback is suppressed when physical pads or keyboard/Alt+Enter are active.
        assert_eq!(
            super::filter_gameinput_fallback(false, false, super::XINPUT_A, true),
            (super::XINPUT_A, true)
        );
        assert_eq!(
            super::filter_gameinput_fallback(true, false, super::XINPUT_A, true),
            (0, false)
        );
        assert_eq!(
            super::filter_gameinput_fallback(false, true, super::XINPUT_A, true),
            (0, false)
        );
    }
}
