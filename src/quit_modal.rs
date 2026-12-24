//! State machine, gamepad/mouse/keyboard input, and clean exit logic for the Quit Game modal.

use std::ffi::c_void;
use std::io::Write;
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicIsize, AtomicU64, AtomicU8, Ordering};
use std::sync::{Mutex, OnceLock};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{BOOL, HWND, LPARAM, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::ScreenToClient;
use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleA, GetProcAddress, LoadLibraryA};
use windows_sys::Win32::System::Threading::{
    ExitProcess, GetCurrentProcess, GetCurrentProcessId, TerminateProcess,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP,
    VK_CONTROL, VK_LBUTTON, VK_MENU,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetClientRect, GetCursorPos, GetForegroundWindow, GetWindowLongW, GetWindowRect,
    GetWindowThreadProcessId, IsWindow, IsWindowVisible, PostMessageW, GWL_EXSTYLE, GWL_STYLE,
    SC_CLOSE, WM_CLOSE, WM_SYSCOMMAND, WS_CHILD, WS_EX_TOOLWINDOW, WS_MINIMIZE,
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
const STICK_DEADZONE: i16 = 14_000;

const SDL_BUTTON_SOUTH: i32 = 0;
const SDL_BUTTON_EAST: i32 = 1;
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
    let fg = unsafe { GetForegroundWindow() };
    if fg.is_null() {
        return None;
    }
    let mut win_pid: u32 = 0;
    unsafe { GetWindowThreadProcessId(fg, &mut win_pid) };
    (win_pid == unsafe { GetCurrentProcessId() }).then_some(fg)
}

/// Fallback Win32 keyboard poller so keyboard navigation still works on hosts where VISE
/// `register_key` events are suppressed or intercepted.
pub struct KeyboardPoller {
    prev_mask: u16,
    was_ready: bool,
    ignore_until: Option<Instant>,
}

impl KeyboardPoller {
    pub const fn new() -> Self {
        Self {
            prev_mask: 0,
            was_ready: false,
            ignore_until: None,
        }
    }

    /// Samples tracked virtual keys and reports `(mask, ready)`.
    /// `ready` is `false` when the game window is not foreground (including transient null
    /// foreground during Alt-Tab/taskbar focus shifts) or while `Ctrl`/`Alt` is held so
    /// shortcuts like `Alt+Enter` (fullscreen toggle) never confirm or navigate the modal.
    fn sample_state() -> (u16, bool) {
        if foreground_own_window().is_none() {
            return (0, false);
        }
        let mods_down = unsafe {
            ((GetAsyncKeyState(i32::from(VK_MENU)) as u16 & 0x8000) != 0)
                || ((GetAsyncKeyState(i32::from(VK_CONTROL)) as u16 & 0x8000) != 0)
        };
        let mut mask = 0u16;
        for (i, &vk) in POLLED_VKS.iter().enumerate() {
            if unsafe { (GetAsyncKeyState(vk as i32) as u16 & 0x8000) != 0 } {
                mask |= 1u16 << i;
            }
        }
        (mask, !mods_down)
    }

    /// Snapshots keyboard state on modal open and returns whether a confirm key
    /// (`Enter` or `Space`) is currently held.
    pub fn reset_on_open(&mut self) -> bool {
        let (mask, ready) = Self::sample_state();
        self.prev_mask = mask;
        self.was_ready = ready;
        self.ignore_until = Some(Instant::now() + Duration::from_millis(160));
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
        let (mask, ready) = Self::sample_state();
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
    *FN.get_or_init(|| unsafe {
        for dll in [
            b"C:\\Windows\\System32\\xinput1_4.dll\0".as_slice(),
            b"xinput1_4.dll\0".as_slice(),
            b"xinput1_3.dll\0".as_slice(),
            b"xinput9_1_0.dll\0".as_slice(),
        ] {
            let mut h = GetModuleHandleA(dll.as_ptr());
            if h.is_null() {
                h = LoadLibraryA(dll.as_ptr());
            }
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

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct JoyInfoEx {
    dw_size: u32,
    dw_flags: u32,
    dw_xpos: u32,
    dw_ypos: u32,
    dw_zpos: u32,
    dw_rpos: u32,
    dw_upos: u32,
    dw_vpos: u32,
    dw_buttons: u32,
    dw_button_number: u32,
    dw_pov: u32,
    dw_reserved1: u32,
    dw_reserved2: u32,
}

type JoyGetPosExFn = unsafe extern "system" fn(u32, *mut JoyInfoEx) -> u32;

const JOY_RETURNALL: u32 = 0x00FF;

fn resolve_joy_get_pos_ex() -> Option<JoyGetPosExFn> {
    static FN: OnceLock<Option<JoyGetPosExFn>> = OnceLock::new();
    *FN.get_or_init(|| unsafe {
        let mut h = GetModuleHandleA(c"winmm.dll".as_ptr().cast());
        if h.is_null() {
            h = LoadLibraryA(c"winmm.dll".as_ptr().cast());
        }
        if h.is_null() {
            return None;
        }
        let p = GetProcAddress(h, c"joyGetPosEx".as_ptr().cast())?;
        Some(std::mem::transmute::<
            unsafe extern "system" fn() -> isize,
            JoyGetPosExFn,
        >(p))
    })
}

/// Fallback DirectInput/HID gamepad reader via `winmm.dll` (`joyGetPosEx`) for DualSense,
/// DualShock 4, and generic controllers on non-SDL3 ports.
fn sample_winmm_mask() -> (u16, bool) {
    let Some(joy_get_pos_ex) = resolve_joy_get_pos_ex() else {
        return (0, false);
    };
    let mut mask = 0u16;
    let mut any_connected = false;
    for idx in 0..4u32 {
        let mut info = JoyInfoEx {
            dw_size: std::mem::size_of::<JoyInfoEx>() as u32,
            dw_flags: JOY_RETURNALL,
            ..Default::default()
        };
        if unsafe { joy_get_pos_ex(idx, &mut info) } != 0 {
            continue;
        }
        any_connected = true;
        // Standard HID/DirectInput left stick X (0..=65535, center ~32767)
        if info.dw_xpos < 18_000 {
            mask |= XINPUT_DPAD_LEFT;
        } else if info.dw_xpos > 47_500 {
            mask |= XINPUT_DPAD_RIGHT;
        }
        // D-Pad POV hat in hundredths of a degree (65535 = centered)
        if info.dw_pov < 36_000 {
            if (22_500..=31_500).contains(&info.dw_pov) {
                mask |= XINPUT_DPAD_LEFT;
            } else if (4_500..=13_500).contains(&info.dw_pov) {
                mask |= XINPUT_DPAD_RIGHT;
            }
        }
        // DualShock 4 / DualSense: bit 1 (0x02) = Cross (confirm), bit 2 (0x04) = Circle (cancel).
        // Generic HID pads: bit 0 (0x01) = South/A, bit 1 (0x02) = East/B.
        // Only used when neither SDL3 nor XInput sees a controller.
        if (info.dw_buttons & 0x0002) != 0 {
            mask |= XINPUT_A;
        }
        if (info.dw_buttons & 0x0004) != 0 {
            mask |= XINPUT_B;
        }
    }
    (mask, any_connected)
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
    open_gamepad: unsafe extern "C" fn(u32) -> *mut c_void,
    close_gamepad: unsafe extern "C" fn(*mut c_void),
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
            open_gamepad: sym!("SDL_OpenGamepad", unsafe extern "C" fn(u32) -> *mut c_void),
            close_gamepad: sym!("SDL_CloseGamepad", unsafe extern "C" fn(*mut c_void)),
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

/// The SDL3 pads, and whether SDL3 lists any. A host may load SDL3 and still keep pads out of it
/// (reading PlayStation pads from HID itself and having SDL ignore them), so SDL3 being loaded does
/// not mean it sees the controller.
fn sample_sdl3_mask() -> (u16, bool) {
    let Some(sdl) = resolve_sdl3_api() else {
        return (0, false);
    };
    let mut count = 0i32;
    let ids = unsafe { (sdl.get_gamepads)(&mut count) };
    if ids.is_null() || count <= 0 {
        if !ids.is_null() {
            unsafe { (sdl.free)(ids as *mut c_void) };
        }
        return (0, false);
    }
    let mut mask = 0u16;
    let slice = unsafe { std::slice::from_raw_parts(ids, count as usize) };
    for (idx, &id) in slice.iter().enumerate() {
        let existing = unsafe { (sdl.get_gamepad_from_id)(id) };
        let (pad, owned) = if !existing.is_null() {
            (existing, false)
        } else {
            let opened = unsafe { (sdl.open_gamepad)(id) };
            if opened.is_null() {
                continue;
            }
            (opened, true)
        };
        unsafe {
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
            if let Some(get_type) = sdl.get_type {
                if pad_mask != 0 || idx == 0 {
                    let kind = GamepadKind::from_sdl_type(get_type(pad));
                    LAST_GAMEPAD_KIND.store(kind as u8, Ordering::Relaxed);
                }
            }
            mask |= pad_mask;
            if owned {
                (sdl.close_gamepad)(pad);
            }
        }
    }
    unsafe { (sdl.free)(ids as *mut c_void) };
    (mask, true)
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
        if unsafe { get_state(idx, &mut st) } != 0 {
            XINPUT_NEXT_PROBE_MS[idx as usize].store(
                now_ms.saturating_add(XINPUT_EMPTY_RETRY_MS),
                Ordering::Relaxed,
            );
            continue;
        }
        XINPUT_NEXT_PROBE_MS[idx as usize].store(0, Ordering::Relaxed);
        any_connected = true;
        let g = st.gamepad;
        mask |= g.buttons & (XINPUT_DPAD_LEFT | XINPUT_DPAD_RIGHT | XINPUT_A | XINPUT_B);
        if g.thumb_lx < -STICK_DEADZONE {
            mask |= XINPUT_DPAD_LEFT;
        } else if g.thumb_lx > STICK_DEADZONE {
            mask |= XINPUT_DPAD_RIGHT;
        }
    }
    (mask, any_connected)
}

#[derive(Clone, Copy, Debug)]
pub struct GamepadOpenInfo {
    pub active: bool,
    pub connected: bool,
    pub sdl_connected: bool,
    pub xi_connected: bool,
    pub sony_connected: bool,
    pub winmm_connected: bool,
}

fn sample_combined_mask() -> (u16, bool, bool, bool, bool) {
    let (sdl_mask, sdl_connected) = sample_sdl3_mask();
    // Always merge live XInput alongside SDL3: empty XInput slots are gated by the 2-second
    // cooldown, while connected Xbox pads read live hardware state with zero SDL pump lag.
    let (xi_mask, xi_connected) = sample_xinput_mask();
    // PlayStation pads from HID: neither XInput nor, on some hosts, SDL3 sees them (sony_hid.rs).
    let sony_mask = crate::sony_hid::buttons();
    let sony_connected = crate::sony_hid::is_connected();
    if sony_mask != 0 || (sony_connected && !sdl_connected && !xi_connected) {
        LAST_GAMEPAD_KIND.store(GamepadKind::PlayStation as u8, Ordering::Relaxed);
    } else if (xi_mask != 0 && sdl_mask == 0) || (xi_connected && !sdl_connected && !sony_connected)
    {
        LAST_GAMEPAD_KIND.store(GamepadKind::Xbox as u8, Ordering::Relaxed);
    }
    let mut mask = sdl_mask | xi_mask | sony_mask;
    let primary_connected = sdl_connected || xi_connected || sony_connected;
    // Only fall back to winmm (DirectInput/HID) when neither SDL3, XInput, nor Sony HID sees a controller,
    // avoiding double-mapping Xbox buttons (where bit 1 is B instead of Cross).
    let winmm_connected = if !primary_connected {
        let (wm_mask, wm_connected) = sample_winmm_mask();
        mask |= wm_mask;
        wm_connected
    } else {
        false
    };
    (
        mask,
        sdl_connected,
        xi_connected,
        sony_connected,
        winmm_connected,
    )
}

static PREWARM_THREAD: Mutex<Option<std::thread::JoinHandle<()>>> = Mutex::new(None);

/// Pre-warms XInput, SDL3, and Sony HID handles off the render/UI thread at startup so the
/// first time the user opens the Quit Game modal there is zero DLL-load or HID-enumeration hitch.
pub fn prewarm_input_backends() {
    let mut guard = PREWARM_THREAD.lock().unwrap_or_else(|e| e.into_inner());
    if guard.is_some() {
        return;
    }
    *guard = std::thread::Builder::new()
        .name("nq-input-prewarm".into())
        .spawn(|| {
            let _ = resolve_sdl3_api();
            let _ = resolve_xinput_get_state();
            let _ = sample_xinput_mask();
            let _ = crate::sony_hid::buttons();
        })
        .ok();
}

/// Joins the background input-prewarm worker on non-quitting plugin unloads before `FreeLibrary`.
pub fn join_prewarm_thread(join: bool) {
    let handle = PREWARM_THREAD
        .lock()
        .unwrap_or_else(|e| e.into_inner())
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
    suppress_confirm_until: Option<Instant>,
}

impl GamepadPoller {
    pub const fn new() -> Self {
        Self {
            prev_mask: 0,
            was_focused: false,
            suppress_confirm_until: None,
        }
    }

    /// Snapshots current gamepad state on modal open and returns connection/activity details.
    pub fn reset_on_open(&mut self) -> GamepadOpenInfo {
        let focused = foreground_own_window().is_some();
        let (mask, sdl_connected, xi_connected, sony_connected, winmm_connected) =
            sample_combined_mask();
        let connected = sdl_connected || xi_connected || sony_connected || winmm_connected;
        self.prev_mask = mask | XINPUT_A;
        self.was_focused = focused;
        self.suppress_confirm_until = Some(Instant::now() + Duration::from_millis(160));
        GamepadOpenInfo {
            active: focused && mask != 0,
            connected,
            sdl_connected,
            xi_connected,
            sony_connected,
            winmm_connected,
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
        if (pressed & XINPUT_B) != 0 {
            actions.push(ModalAction::Cancel);
        }
        actions
    }

    pub fn poll(&mut self) -> Vec<ModalAction> {
        let focused = foreground_own_window().is_some();
        let (mask, _, _, _, _) = sample_combined_mask();
        self.step_mask(mask, focused, Instant::now())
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
}

impl MouseTracker {
    pub const fn new() -> Self {
        Self {
            prev_down: false,
            last_pos: None,
        }
    }

    pub fn is_left_button_down_in_foreground() -> bool {
        foreground_own_window().is_some()
            && unsafe { (GetAsyncKeyState(VK_LBUTTON as i32) as u16 & 0x8000) != 0 }
    }

    pub fn reset_on_open(&mut self) {
        self.prev_down = true;
        self.last_pos = None;
    }

    pub fn poll(&mut self, viewport_w: f32, viewport_h: f32) -> Option<MouseSnapshot> {
        let Some(hwnd) = foreground_own_window() else {
            // Latch `prev_down = true` while unfocused so clicking back into the game window
            // to activate it cannot immediately trigger a modal button or outside-click cancel.
            self.prev_down = true;
            self.last_pos = None;
            return None;
        };
        let mut pt = POINT { x: 0, y: 0 };
        if unsafe { GetCursorPos(&mut pt) } == 0 {
            return None;
        }
        unsafe {
            ScreenToClient(hwnd, &mut pt);
        }
        let mut rc = RECT {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        };
        let (client_w, client_h) = if unsafe { GetClientRect(hwnd, &mut rc) } != 0 {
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
        let down = unsafe { (GetAsyncKeyState(VK_LBUTTON as i32) as u16 & 0x8000) != 0 };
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
        version: std::mem::size_of::<SdlVirtualJoystickDesc>() as u32,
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
    let id = unsafe { (api.attach)(&desc) };
    if id == 0 {
        return false;
    }
    let joy = unsafe { (api.open_joystick)(id) };
    if joy.is_null() {
        let _ = unsafe { (api.detach)(id) };
        return false;
    }
    let joy_addr = joy as usize;
    let pulse = move || {
        let joy_ptr = joy_addr as *mut c_void;
        // Let the host's SDL polling loop open the virtual pad in its idle state first,
        // so setting Start produces a clean rising edge.
        std::thread::sleep(Duration::from_millis(30));
        let _ = unsafe { (api.set_virtual_button)(joy_ptr, SDL_GAMEPAD_BUTTON_START, true) };
        std::thread::sleep(Duration::from_millis(90));
        let _ = unsafe { (api.set_virtual_button)(joy_ptr, SDL_GAMEPAD_BUTTON_START, false) };
        std::thread::sleep(Duration::from_millis(30));
        unsafe { (api.close_joystick)(joy_ptr) };
        let _ = unsafe { (api.detach)(id) };
    };
    if std::thread::Builder::new()
        .name("nq-sdl-start".into())
        .spawn(pulse)
        .is_err()
    {
        pulse();
    }
    true
}

fn send_escape_key() -> bool {
    let mut pid: u32 = 0;
    let foreground = unsafe { GetForegroundWindow() };
    if foreground.is_null() {
        return false;
    }
    unsafe { GetWindowThreadProcessId(foreground, &mut pid) };
    if pid != unsafe { GetCurrentProcessId() } {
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
    let size = std::mem::size_of::<INPUT>() as i32;
    if unsafe { SendInput(1, &down, size) } != 1 {
        return false;
    }
    let release = move || {
        std::thread::sleep(Duration::from_millis(60));
        let up = key(KEYEVENTF_KEYUP);
        unsafe { SendInput(1, &up, size) };
    };
    if std::thread::Builder::new()
        .name("nq-esc-release".into())
        .spawn(release)
        .is_err()
    {
        release();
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

    unsafe {
        let module = GetModuleHandleA(c"vise_core.dll".as_ptr().cast());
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
        let copied_size = u32::from_ne_bytes(buf[0..4].try_into().unwrap()) as usize;
        if copied_size < VISE_GAMEUI_API_PAUSE_CLOSE_SIZE {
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
        crate::log::line(&format!(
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
static SAVED_AUDIO_VOL_BITS: std::sync::atomic::AtomicU32 =
    std::sync::atomic::AtomicU32::new(f32::to_bits(1.0));
static AUDIO_RESTORE_PATH: OnceLock<std::path::PathBuf> = OnceLock::new();

unsafe fn com_method(obj: *mut c_void, slot: usize) -> Option<*const c_void> {
    if obj.is_null() {
        return None;
    }
    let vtable = *(obj as *const *const *const c_void);
    if vtable.is_null() {
        return None;
    }
    let method = *vtable.add(slot);
    (!method.is_null()).then_some(method)
}

unsafe fn com_release(obj: *mut c_void) {
    if let Some(m) = com_method(obj, 2) {
        let release: unsafe extern "system" fn(*mut c_void) -> u32 = std::mem::transmute(m);
        release(obj);
    }
}

unsafe fn com_query_interface(obj: *mut c_void, iid: &Guid) -> *mut c_void {
    let Some(m) = com_method(obj, 0) else {
        return std::ptr::null_mut();
    };
    let qi: unsafe extern "system" fn(*mut c_void, *const Guid, *mut *mut c_void) -> i32 =
        std::mem::transmute(m);
    let mut out = std::ptr::null_mut();
    if qi(obj, iid, &mut out) >= 0 {
        out
    } else {
        std::ptr::null_mut()
    }
}

fn write_audio_restore_marker(vol: f32) {
    if let Some(path) = AUDIO_RESTORE_PATH.get() {
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let payload = format!("{vol:.4}\n");
        let tmp = path.with_extension("txt.tmp");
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
    if let Some(target) = marker {
        let clamped = target.clamp(0.05, 1.0);
        return sessions
            .iter()
            .map(|&(v, _)| (v < clamped - 0.02).then_some(clamped))
            .collect();
    }
    if sessions.len() <= prev_seen {
        return vec![None; sessions.len()];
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

/// Registers `<plugin_dir>/NativeSeries/NativeQuit/audio_restore.txt` and spawns a startup
/// watcher that waits for the game's WASAPI audio sessions (up to 10 minutes, covering long
/// shader rebuilds) and keeps watching until gameplay UI is live + 8s so late-created engine
/// audio sessions cannot slip past an early intro/host audio session.
pub fn init_audio_restore(plugin_dir: Option<&std::path::Path>) {
    AUDIO_SHUTDOWN.store(false, Ordering::Release);
    GAMEPLAY_READY.store(false, Ordering::Release);
    let marker_target = if let Some(dir) = plugin_dir {
        let path = dir
            .join("NativeSeries")
            .join("NativeQuit")
            .join("audio_restore.txt");
        let _ = AUDIO_RESTORE_PATH.set(path.clone());
        std::fs::read_to_string(&path)
            .ok()
            .map(|raw| parse_audio_restore_marker(&raw))
    } else {
        None
    };

    let spawned = std::thread::Builder::new()
        .name("nq-audio-restore".into())
        .spawn(move || unsafe {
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

                let outcome = apply_startup_audio_restore(marker_target, max_healthy_seen);
                match outcome {
                    StartupAudioOutcome::NoSessions => {
                        max_healthy_seen = 0;
                    }
                    StartupAudioOutcome::RestoreFailed => {}
                    StartupAudioOutcome::Healthy(count) | StartupAudioOutcome::Restored(count) => {
                        let first = *first_session_at.get_or_insert_with(Instant::now);
                        max_healthy_seen = max_healthy_seen.max(count);

                        let min_settle_done = first.elapsed() >= Duration::from_secs(3);
                        let gameplay_settled = gameplay_ready_at
                            .is_some_and(|t| t.elapsed() >= Duration::from_secs(8));
                        let fallback_settled = first.elapsed() >= Duration::from_secs(90);

                        if min_settle_done && (gameplay_settled || fallback_settled) {
                            if marker_target.is_some() && !AUDIO_FADED_BY_US.load(Ordering::Acquire)
                            {
                                clear_audio_restore_marker();
                            }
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
        *RESTORE_THREAD.lock().unwrap_or_else(|e| e.into_inner()) = Some(handle);
    }
}

/// Smoothly fades this process's Windows WASAPI audio sessions down to 0% over ~180 ms
/// (or restores the original volume if `fade_out == false`) on a helper thread.
pub fn set_process_audio_faded(fade_out: bool) {
    if fade_out {
        if AUDIO_FADED_BY_US.swap(true, Ordering::AcqRel) {
            return;
        }
    } else if !AUDIO_FADED_BY_US.swap(false, Ordering::AcqRel) {
        return;
    }
    let gen = AUDIO_GEN.fetch_add(1, Ordering::AcqRel).wrapping_add(1);
    let _ = std::thread::Builder::new()
        .name("nq-audio-fade".into())
        .spawn(move || unsafe {
            apply_process_audio_fade(fade_out, gen);
        });
}

/// Stops the startup watcher (joining it cleanly on non-quitting plugin unloads / hot-reloads
/// so an unmapped DLL never leaves a parked thread behind) and synchronously restores the
/// pre-fade Volume Mixer level. Serialized against any in-flight fade-out thread so the fade
/// loop can never overwrite the restored volume. Intentionally leaves `audio_restore.txt`
/// intact across process exit so the next launch verifies and clears it once live.
pub fn shutdown_audio_and_restore_sync(join_watcher: bool) {
    AUDIO_SHUTDOWN.store(true, Ordering::Release);
    let watcher = RESTORE_THREAD
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .take();
    if let Some(handle) = watcher {
        handle.thread().unpark();
        if join_watcher {
            let _ = handle.join();
        }
    }
    AUDIO_GEN.fetch_add(1, Ordering::AcqRel);
    if !AUDIO_FADED_BY_US.swap(false, Ordering::AcqRel) {
        return;
    }
    let _guard = AUDIO_OP_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let target = f32::from_bits(SAVED_AUDIO_VOL_BITS.load(Ordering::Acquire)).clamp(0.05, 1.0);
    let _ = unsafe { apply_process_audio_restore(target) };
}

pub fn restore_process_audio_sync() {
    shutdown_audio_and_restore_sync(false);
}

unsafe fn collect_device_audio_volumes(
    device: *mut c_void,
    self_pid: u32,
    volumes: &mut Vec<(*mut c_void, f32, bool)>,
) {
    const CLSCTX_ALL: u32 = 0x17;
    const IID_IAUDIO_SESSION_MANAGER2: Guid = Guid {
        d1: 0x77AA_99A0,
        d2: 0x1BD6,
        d3: 0x484F,
        d4: [0x8B, 0xC7, 0x2C, 0x65, 0x4C, 0x9A, 0x9B, 0x6F],
    };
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
        &IID_IAUDIO_SESSION_MANAGER2,
        CLSCTX_ALL,
        std::ptr::null_mut(),
        &mut mgr,
    ) < 0
        || mgr.is_null()
    {
        return;
    }

    if let Some(m) = com_method(mgr, 5) {
        let get_enum: unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> i32 =
            std::mem::transmute(m);
        let mut session_enum = std::ptr::null_mut();
        if get_enum(mgr, &mut session_enum) >= 0 && !session_enum.is_null() {
            if let (Some(mc), Some(ms)) = (com_method(session_enum, 3), com_method(session_enum, 4))
            {
                let get_count: unsafe extern "system" fn(*mut c_void, *mut i32) -> i32 =
                    std::mem::transmute(mc);
                let get_session: unsafe extern "system" fn(
                    *mut c_void,
                    i32,
                    *mut *mut c_void,
                ) -> i32 = std::mem::transmute(ms);
                let mut count = 0i32;
                if get_count(session_enum, &mut count) >= 0 {
                    for idx in 0..count {
                        let mut ctrl = std::ptr::null_mut();
                        if get_session(session_enum, idx, &mut ctrl) < 0 || ctrl.is_null() {
                            continue;
                        }
                        let ctrl2 = com_query_interface(ctrl, &IID_IAUDIO_SESSION_CONTROL2);
                        if !ctrl2.is_null() {
                            if let Some(mp) = com_method(ctrl2, 14) {
                                let get_pid: unsafe extern "system" fn(
                                    *mut c_void,
                                    *mut u32,
                                )
                                    -> i32 = std::mem::transmute(mp);
                                let mut pid = 0u32;
                                if get_pid(ctrl2, &mut pid) >= 0 && pid == self_pid {
                                    let vol = com_query_interface(ctrl, &IID_ISIMPLE_AUDIO_VOLUME);
                                    if !vol.is_null() {
                                        if let Some(mv) = com_method(vol, 4) {
                                            let get_vol: unsafe extern "system" fn(
                                                *mut c_void,
                                                *mut f32,
                                            )
                                                -> i32 = std::mem::transmute(mv);
                                            let mut cur = 1.0f32;
                                            let _ = get_vol(vol, &mut cur);
                                            let mut muted = 0i32;
                                            if let Some(mgm) = com_method(vol, 6) {
                                                let get_mute: unsafe extern "system" fn(
                                                    *mut c_void,
                                                    *mut i32,
                                                )
                                                    -> i32 = std::mem::transmute(mgm);
                                                let _ = get_mute(vol, &mut muted);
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
                        com_release(ctrl);
                    }
                }
            }
            com_release(session_enum);
        }
    }
    com_release(mgr);
}

unsafe fn collect_own_audio_volumes() -> (Vec<(*mut c_void, f32, bool)>, bool) {
    const COINIT_MULTITHREADED: u32 = 0x0;
    const CLSCTX_ALL: u32 = 0x17;
    const E_RENDER: u32 = 0;
    const E_CONSOLE: u32 = 0;
    const DEVICE_STATE_ACTIVE: u32 = 0x1;
    const CLSID_MM_DEVICE_ENUMERATOR: Guid = Guid {
        d1: 0xBCDE_0395,
        d2: 0xE52F,
        d3: 0x467C,
        d4: [0x8E, 0x3D, 0xC4, 0x57, 0x92, 0x91, 0x69, 0x2E],
    };
    const IID_IMM_DEVICE_ENUMERATOR: Guid = Guid {
        d1: 0xA956_64D2,
        d2: 0x9614,
        d3: 0x4F35,
        d4: [0xA7, 0x46, 0xDE, 0x8D, 0xB6, 0x36, 0x17, 0xE6],
    };

    let hr_init = CoInitializeEx(std::ptr::null_mut(), COINIT_MULTITHREADED);
    let should_uninit = hr_init >= 0;

    let mut volumes: Vec<(*mut c_void, f32, bool)> = Vec::new();
    let self_pid = GetCurrentProcessId();
    let mut enumerator = std::ptr::null_mut();
    if CoCreateInstance(
        &CLSID_MM_DEVICE_ENUMERATOR,
        std::ptr::null_mut(),
        CLSCTX_ALL,
        &IID_IMM_DEVICE_ENUMERATOR,
        &mut enumerator,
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
            if enum_endpoints(enumerator, E_RENDER, DEVICE_STATE_ACTIVE, &mut collection) >= 0
                && !collection.is_null()
            {
                if let (Some(mc), Some(mi)) = (com_method(collection, 3), com_method(collection, 4))
                {
                    let get_count: unsafe extern "system" fn(*mut c_void, *mut u32) -> i32 =
                        std::mem::transmute(mc);
                    let item: unsafe extern "system" fn(*mut c_void, u32, *mut *mut c_void) -> i32 =
                        std::mem::transmute(mi);
                    let mut count = 0u32;
                    if get_count(collection, &mut count) >= 0 && count > 0 {
                        enumerated_any = true;
                        for idx in 0..count {
                            let mut device = std::ptr::null_mut();
                            if item(collection, idx, &mut device) >= 0 && !device.is_null() {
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
                if get_default(enumerator, E_RENDER, E_CONSOLE, &mut device) >= 0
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

unsafe fn set_and_verify_session_volume(vol: *mut c_void, prev_vol: f32, level: f32) -> bool {
    let clamped = level.clamp(0.0, 1.0);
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
        if get_vol(vol, &mut cur) >= 0 && cur < clamped - 0.02 {
            return false;
        }
    }
    if unmuted_zero {
        if let Some(mgm) = com_method(vol, 6) {
            let get_mute: unsafe extern "system" fn(*mut c_void, *mut i32) -> i32 =
                std::mem::transmute(mgm);
            let mut muted = 0i32;
            if get_mute(vol, &mut muted) >= 0 && muted != 0 {
                return false;
            }
        }
    }
    true
}

unsafe fn apply_startup_audio_restore(
    marker_target: Option<f32>,
    prev_seen: usize,
) -> StartupAudioOutcome {
    let _guard = AUDIO_OP_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    if AUDIO_FADED_BY_US.load(Ordering::Acquire) {
        return StartupAudioOutcome::Healthy(prev_seen);
    }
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

unsafe fn apply_process_audio_restore(target: f32) -> bool {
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

unsafe fn apply_process_audio_fade(fade_out: bool, gen: u64) {
    if fade_out {
        let (audible, should_uninit) = {
            let _guard = AUDIO_OP_LOCK.lock().unwrap_or_else(|e| e.into_inner());
            if AUDIO_GEN.load(Ordering::Acquire) != gen
                || !AUDIO_FADED_BY_US.load(Ordering::Acquire)
            {
                return;
            }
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
        };
        if !audible.is_empty() {
            const STEPS: u32 = 15;
            for step in 1..=STEPS {
                {
                    let _guard = AUDIO_OP_LOCK.lock().unwrap_or_else(|e| e.into_inner());
                    if AUDIO_GEN.load(Ordering::Acquire) != gen
                        || !AUDIO_FADED_BY_US.load(Ordering::Acquire)
                    {
                        break;
                    }
                    let frac = 1.0 - (step as f32 / STEPS as f32);
                    for &(vol, start) in &audible {
                        if let Some(mv) = com_method(vol, 3) {
                            let set_vol: unsafe extern "system" fn(
                                *mut c_void,
                                f32,
                                *const Guid,
                            )
                                -> i32 = std::mem::transmute(mv);
                            let _ = set_vol(vol, (start * frac).clamp(0.0, 1.0), std::ptr::null());
                        }
                    }
                }
                if step < STEPS {
                    std::thread::sleep(Duration::from_millis(12));
                }
            }
            for (vol, _) in audible {
                com_release(vol);
            }
        }
        if should_uninit {
            CoUninitialize();
        }
    } else {
        let _guard = AUDIO_OP_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        if AUDIO_GEN.load(Ordering::Acquire) != gen {
            return;
        }
        let restore = f32::from_bits(SAVED_AUDIO_VOL_BITS.load(Ordering::Acquire)).clamp(0.05, 1.0);
        if apply_process_audio_restore(restore) {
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
    if (style & WS_CHILD) != 0 || (ex_style & WS_EX_TOOLWINDOW) != 0 {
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
    Some(width * height)
}

unsafe extern "system" fn close_own_windows(hwnd: HWND, pid_param: LPARAM) -> BOOL {
    let mut win_pid: u32 = 0;
    unsafe {
        GetWindowThreadProcessId(hwnd, &mut win_pid);
        if win_pid == pid_param as u32 && IsWindowVisible(hwnd) != 0 {
            PostMessageW(hwnd, WM_CLOSE, 0, 0);
        }
    }
    1
}

/// Remembers the largest visible top-level window of this process: the game's
/// own window (windowed, borderless fullscreen, or minimized). Tool and child windows
/// are skipped so we do not target helper or overlay windows instead of the title.
unsafe extern "system" fn pick_game_window(hwnd: HWND, search_param: LPARAM) -> BOOL {
    let search = unsafe { &mut *(search_param as *mut WindowSearch) };
    let mut win_pid: u32 = 0;
    unsafe {
        GetWindowThreadProcessId(hwnd, &mut win_pid);
        if win_pid != search.pid || IsWindowVisible(hwnd) == 0 {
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
        if GetWindowRect(hwnd, &mut rect) == 0 {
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

fn find_game_window() -> Option<HWND> {
    let mut search = WindowSearch {
        pid: unsafe { GetCurrentProcessId() },
        best_hwnd: std::ptr::null_mut(),
        best_area: 0,
    };
    unsafe {
        EnumWindows(
            Some(pick_game_window),
            std::ptr::addr_of_mut!(search) as LPARAM,
        );
    }
    if !search.best_hwnd.is_null() {
        LAST_GAME_WINDOW.store(search.best_hwnd as isize, Ordering::Relaxed);
        LAST_GAME_WINDOW_AREA.store(search.best_area, Ordering::Relaxed);
        return Some(search.best_hwnd);
    }
    let cached = LAST_GAME_WINDOW.load(Ordering::Relaxed);
    if cached != 0 && unsafe { IsWindow(cached as HWND) != 0 } {
        return Some(cached as HWND);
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
    let game_window = find_game_window();
    match game_window {
        Some(hwnd) => unsafe {
            PostMessageW(hwnd, WM_SYSCOMMAND, SC_CLOSE as WPARAM, 0);
        },
        None => {
            let pid = unsafe { GetCurrentProcessId() };
            unsafe { EnumWindows(Some(close_own_windows), pid as LPARAM) };
        }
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
                    true
                } else {
                    let hwnd = watched as HWND;
                    unsafe { IsWindow(hwnd) == 0 || IsWindowVisible(hwnd) == 0 }
                };
                if gone {
                    break;
                }
                if watched != 0
                    && !fell_back
                    && asked.elapsed() >= Duration::from_millis(EXIT_CLOSE_FALLBACK_MS)
                {
                    fell_back = true;
                    unsafe { PostMessageW(watched as HWND, WM_CLOSE, 0, 0) };
                }
            }
            // Restore the pre-fade Volume Mixer level once the window is gone so Windows
            // persists the user's real volume instead of 0% for future launches.
            restore_process_audio_sync();
            std::thread::sleep(Duration::from_millis(EXIT_TEARDOWN_GRACE_MS));
            log::line("NativeQuit: the game did not finish unloading; ending the process");
            // `ExitProcess` runs every loaded DLL's process-detach handler, and the
            // title's own threads are usually still inside Direct3D at this point, so
            // it can block there and leave a window-less process holding its memory.
            // `TerminateProcess` does not call those handlers, so it always finishes.
            let killed = unsafe { TerminateProcess(GetCurrentProcess(), 0) };
            if killed == 0 {
                unsafe { ExitProcess(0) };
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
            WS_CHILD, WS_EX_TOOLWINDOW, WS_MINIMIZE, XINPUT_A, XINPUT_B,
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
    }
}
