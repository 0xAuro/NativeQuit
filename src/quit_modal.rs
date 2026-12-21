//! State machine, gamepad/mouse/keyboard input, and clean exit logic for the Quit Game modal.

use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicIsize, AtomicU8, Ordering};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{BOOL, HWND, LPARAM, POINT, RECT};
use windows_sys::Win32::Graphics::Gdi::ScreenToClient;
use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleA, GetProcAddress, LoadLibraryA};
use windows_sys::Win32::System::Threading::{
    ExitProcess, GetCurrentProcess, GetCurrentProcessId, TerminateProcess,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP,
    VK_LBUTTON,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetCursorPos, GetForegroundWindow, GetWindowLongW, GetWindowRect,
    GetWindowThreadProcessId, IsWindow, IsWindowVisible, PostMessageW, GWL_EXSTYLE, GWL_STYLE,
    WM_CLOSE, WS_CHILD, WS_EX_TOOLWINDOW,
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
    fn step(&mut self, action: ModalAction, now_ms: u64) {
        if let Some((last, at)) = self.last_move {
            if last == action && now_ms.saturating_sub(at) < SAME_MOVE_MS {
                return;
            }
        }
        self.last_move = Some((action, now_ms));
        self.selected = match (action, self.selected) {
            (ModalAction::Left, ModalButton::Cancel) => ModalButton::Quit,
            (ModalAction::Left, _) => ModalButton::QuitWithoutSaving,
            (_, ModalButton::QuitWithoutSaving) => ModalButton::Quit,
            _ => ModalButton::Cancel,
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

/// Fallback Win32 keyboard poller so keyboard navigation still works on hosts where VISE
/// `register_key` events are suppressed or intercepted.
pub struct KeyboardPoller {
    prev_mask: u16,
    ignore_until: Option<Instant>,
}

impl KeyboardPoller {
    pub const fn new() -> Self {
        Self {
            prev_mask: 0,
            ignore_until: None,
        }
    }

    fn sample_mask() -> u16 {
        let mut win_pid: u32 = 0;
        let fg = unsafe { GetForegroundWindow() };
        if !fg.is_null() {
            unsafe { GetWindowThreadProcessId(fg, &mut win_pid) };
            if win_pid != unsafe { GetCurrentProcessId() } {
                return 0;
            }
        }
        let mut mask = 0u16;
        for (i, &vk) in POLLED_VKS.iter().enumerate() {
            if unsafe { (GetAsyncKeyState(vk as i32) as u16 & 0x8000) != 0 } {
                mask |= 1u16 << i;
            }
        }
        mask
    }

    pub fn reset_on_open(&mut self) {
        self.prev_mask = Self::sample_mask();
        self.ignore_until = Some(Instant::now() + Duration::from_millis(160));
    }

    pub fn poll(&mut self) -> Vec<ModalAction> {
        let mask = Self::sample_mask();
        if self.ignore_until.is_some_and(|t| Instant::now() < t) {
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

fn resolve_xinput_get_states() -> &'static [XInputGetStateFn] {
    static FNS: OnceLock<Vec<XInputGetStateFn>> = OnceLock::new();
    FNS.get_or_init(|| unsafe {
        let mut out = Vec::new();
        let mut seen_ptrs = Vec::new();
        for dll in [
            b"xinput1_4.dll\0".as_slice(),
            b"C:\\Windows\\System32\\xinput1_4.dll\0".as_slice(),
            b"xinput1_3.dll\0".as_slice(),
            b"xinput9_1_0.dll\0".as_slice(),
        ] {
            let mut h = GetModuleHandleA(dll.as_ptr());
            if h.is_null() {
                h = LoadLibraryA(dll.as_ptr());
            }
            if !h.is_null() {
                if let Some(p) = GetProcAddress(h, c"XInputGetState".as_ptr().cast()) {
                    let addr = p as usize;
                    if !seen_ptrs.contains(&addr) {
                        seen_ptrs.push(addr);
                        out.push(std::mem::transmute::<
                            unsafe extern "system" fn() -> isize,
                            XInputGetStateFn,
                        >(p));
                    }
                }
            }
        }
        out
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
fn sample_winmm_mask() -> u16 {
    let Some(joy_get_pos_ex) = resolve_joy_get_pos_ex() else {
        return 0;
    };
    let mut mask = 0u16;
    for idx in 0..4u32 {
        let mut info = JoyInfoEx {
            dw_size: std::mem::size_of::<JoyInfoEx>() as u32,
            dw_flags: JOY_RETURNALL,
            ..Default::default()
        };
        if unsafe { joy_get_pos_ex(idx, &mut info) } != 0 {
            continue;
        }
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
    mask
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

pub fn any_gamepad_connected() -> bool {
    if sample_sdl3_mask().1 {
        return true;
    }
    let _ = crate::sony_hid::buttons();
    if crate::sony_hid::is_connected() {
        LAST_GAMEPAD_KIND.store(GamepadKind::PlayStation as u8, Ordering::Relaxed);
        return true;
    }
    if sample_xinput_mask().1 {
        LAST_GAMEPAD_KIND.store(GamepadKind::Xbox as u8, Ordering::Relaxed);
        return true;
    }
    false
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
    static API: OnceLock<Option<Sdl3GamepadApi>> = OnceLock::new();
    API.get_or_init(|| unsafe {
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
    })
    .as_ref()
}

/// The SDL3 pads, and whether SDL3 lists any. A host may load SDL3 and still keep pads out of it
/// (VODKA reads PlayStation pads from HID itself and has SDL ignore them), so SDL3 being loaded does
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

fn sample_xinput_mask() -> (u16, bool) {
    let mut mask = 0u16;
    let mut any_connected = false;
    for &get_state in resolve_xinput_get_states() {
        for idx in 0..4u32 {
            let mut st = XInputState::default();
            if unsafe { get_state(idx, &mut st) } != 0 {
                continue;
            }
            any_connected = true;
            let g = st.gamepad;
            mask |= g.buttons & (XINPUT_DPAD_LEFT | XINPUT_DPAD_RIGHT | XINPUT_A | XINPUT_B);
            if g.thumb_lx < -STICK_DEADZONE {
                mask |= XINPUT_DPAD_LEFT;
            } else if g.thumb_lx > STICK_DEADZONE {
                mask |= XINPUT_DPAD_RIGHT;
            }
        }
    }
    (mask, any_connected)
}

fn sample_combined_mask() -> u16 {
    let (sdl_mask, sdl_connected) = sample_sdl3_mask();
    let (xi_mask, xi_connected) = sample_xinput_mask();
    // PlayStation pads from HID: neither XInput nor, on some hosts, SDL3 sees them (sony_hid.rs).
    let sony_mask = crate::sony_hid::buttons();
    let sony_connected = crate::sony_hid::is_connected();
    if sony_mask != 0 || (sony_connected && !sdl_connected && !xi_connected) {
        LAST_GAMEPAD_KIND.store(GamepadKind::PlayStation as u8, Ordering::Relaxed);
    } else if xi_mask != 0 && sdl_mask == 0 {
        LAST_GAMEPAD_KIND.store(GamepadKind::Xbox as u8, Ordering::Relaxed);
    }
    let mut mask = sdl_mask | xi_mask | sony_mask;
    // Only fall back to winmm (DirectInput/HID) when neither SDL3, XInput, nor Sony HID sees a controller,
    // avoiding double-mapping Xbox buttons (where bit 1 is B instead of Cross).
    if !sdl_connected && !xi_connected && !sony_connected {
        mask |= sample_winmm_mask();
    }
    mask
}

pub struct GamepadPoller {
    prev_mask: u16,
    suppress_confirm_until: Option<Instant>,
}

impl GamepadPoller {
    pub const fn new() -> Self {
        Self {
            prev_mask: 0,
            suppress_confirm_until: None,
        }
    }

    pub fn reset_on_open(&mut self) {
        self.prev_mask = sample_combined_mask() | XINPUT_A;
        self.suppress_confirm_until = Some(Instant::now() + Duration::from_millis(160));
    }

    pub fn poll(&mut self) -> Vec<ModalAction> {
        let now = Instant::now();
        let mask = sample_combined_mask();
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
}

#[derive(Clone, Copy, Debug)]
pub struct MouseSnapshot {
    pub x: f32,
    pub y: f32,
    pub moved: bool,
    pub clicked: bool,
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

    pub fn reset_on_open(&mut self) {
        self.prev_down = true;
        self.last_pos = None;
    }

    pub fn poll(&mut self) -> Option<MouseSnapshot> {
        let hwnd = unsafe { GetForegroundWindow() };
        if hwnd.is_null() {
            return None;
        }
        let mut win_pid: u32 = 0;
        unsafe { GetWindowThreadProcessId(hwnd, &mut win_pid) };
        if win_pid != unsafe { GetCurrentProcessId() } {
            return None;
        }
        let mut pt = POINT { x: 0, y: 0 };
        if unsafe { GetCursorPos(&mut pt) } == 0 {
            return None;
        }
        unsafe {
            ScreenToClient(hwnd, &mut pt);
        }
        let down = unsafe { (GetAsyncKeyState(VK_LBUTTON as i32) as u16 & 0x8000) != 0 };
        Some(self.update(pt.x as f32, pt.y as f32, down))
    }

    fn update(&mut self, x: f32, y: f32, down: bool) -> MouseSnapshot {
        let moved = match self.last_pos {
            Some((lx, ly)) => (x - lx).abs() > 1.5 || (y - ly).abs() > 1.5,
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

/// Presses Esc once to close the Pause Menu. Does nothing when another program is in the
/// foreground, which would receive the key instead.
pub fn press_escape() -> bool {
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

static EXIT_REQUESTED: AtomicBool = AtomicBool::new(false);
static GAME_WINDOW: AtomicIsize = AtomicIsize::new(0);
static GAME_WINDOW_AREA: AtomicI64 = AtomicI64::new(0);

/// How long the game may keep its window open after `WM_CLOSE`.
const EXIT_WINDOW_WAIT_MS: u64 = 10_000;
/// How long the game may keep unloading after its window is gone. Past this the
/// process is stuck (it holds its textures and buffers without showing anything),
/// so it is ended instead of left behind.
const EXIT_TEARDOWN_GRACE_MS: u64 = 4_000;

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
/// own window (both windowed and borderless fullscreen). Tool and child windows
/// are skipped so we do not target helper or overlay windows instead of the title.
unsafe extern "system" fn pick_game_window(hwnd: HWND, pid_param: LPARAM) -> BOOL {
    let mut win_pid: u32 = 0;
    unsafe {
        GetWindowThreadProcessId(hwnd, &mut win_pid);
        if win_pid != pid_param as u32 || IsWindowVisible(hwnd) == 0 {
            return 1;
        }
        let style = GetWindowLongW(hwnd, GWL_STYLE) as u32;
        let ex_style = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
        if (style & WS_CHILD) != 0 || (ex_style & WS_EX_TOOLWINDOW) != 0 {
            return 1;
        }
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
        if width < 320 || height < 200 {
            return 1;
        }
        let area = width * height;
        if area > GAME_WINDOW_AREA.load(Ordering::Relaxed) {
            GAME_WINDOW_AREA.store(area, Ordering::Relaxed);
            GAME_WINDOW.store(hwnd as isize, Ordering::Relaxed);
        }
    }
    1
}

fn find_game_window() -> Option<HWND> {
    GAME_WINDOW.store(0, Ordering::Relaxed);
    GAME_WINDOW_AREA.store(0, Ordering::Relaxed);
    let pid = unsafe { GetCurrentProcessId() };
    unsafe { EnumWindows(Some(pick_game_window), pid as LPARAM) };
    let hwnd = GAME_WINDOW.load(Ordering::Relaxed);
    (hwnd != 0).then_some(hwnd as HWND)
}

/// Requests a graceful exit through `WM_CLOSE` on the game window and ends the
/// process if the title does not finish unloading on its own.
pub fn request_clean_exit() {
    if EXIT_REQUESTED.swap(true, Ordering::AcqRel) {
        return;
    }
    let game_window = find_game_window();
    match game_window {
        Some(hwnd) => unsafe {
            PostMessageW(hwnd, WM_CLOSE, 0, 0);
        },
        None => {
            let pid = unsafe { GetCurrentProcessId() };
            unsafe { EnumWindows(Some(close_own_windows), pid as LPARAM) };
        }
    }
    log::line("NativeQuit: user confirmed quit; posting WM_CLOSE to the game window");
    // A window handle is not `Send`, so the watcher thread carries it as an integer.
    let watched = game_window.map_or(0, |hwnd| hwnd as isize);
    let _ = std::thread::Builder::new()
        .name("nq-exit-fallback".into())
        .spawn(move || {
            let deadline = Instant::now() + Duration::from_millis(EXIT_WINDOW_WAIT_MS);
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
            }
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

        st.open(true);
        st.apply(ModalAction::Right, 1_000);
        st.apply(ModalAction::Confirm, 1_010);
        assert_eq!(st.take_outcome(), ModalOutcome::Close);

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
        st.apply(ModalAction::Right, 1_000);
        assert_eq!(st.selected, ModalButton::Cancel);
        st.apply(ModalAction::Left, 2_000);
        st.apply(ModalAction::Left, 2_016);
        assert_eq!(st.selected, ModalButton::Quit);
        st.apply(ModalAction::Left, 2_200);
        st.apply(ModalAction::Left, 2_400);
        assert_eq!(st.selected, ModalButton::QuitWithoutSaving);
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
}
