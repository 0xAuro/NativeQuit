//! VISE plugin entry (ABI 1.5+). Registers the Pause Menu "Quit Game" entry,
//! native-style confirmation modal, and optional startup update toast.

use std::ffi::{c_void, CString};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::Instant;

use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, HANDLE};
use windows_sys::Win32::System::Threading::GetCurrentProcessId;

#[link(name = "kernel32")]
extern "system" {
    fn CreateMutexW(
        lp_mutex_attributes: *const c_void,
        b_initial_owner: i32,
        lp_name: *const u16,
    ) -> HANDLE;
}

use crate::config;
use crate::log;
use crate::quit_modal::{
    self, GamepadPoller, KeyboardPoller, ModalButton, ModalOutcome, MouseTracker, QuitModalState,
};
use crate::update_check;

const VISE_ABI_MAJOR: u16 = 1;
const VISE_OK: i32 = 0;
const VISE_ERR_INVALID_ARG: i32 = 1;
const VISE_ERR_ABI_MISMATCH: i32 = 2;
const VISE_ERR_NOT_SUPPORTED: i32 = 3;
const VISE_ERR_ALREADY_REGISTERED: i32 = 4;
const VISE_LOG_INFO: i32 = 2;
const VISE_LOG_WARN: i32 = 3;
const VISE_TEXT_ALIGN_LEFT: i32 = 0;
const VISE_TEXT_ALIGN_CENTER: i32 = 1;
const VISE_FONT_REGULAR: i32 = 0;
const VISE_FONT_BOLD: i32 = 1;

const VISE_SHOW_HINT_HASH: u64 = 0x5649_5345_484E_5431;
const UPDATE_HINT_SECONDS: f32 = 14.0;
const UPDATE_HINT_INITIAL_DELAY_S: f64 = 4.0;
const UPDATE_HINT_RETRY_INTERVAL_S: f64 = 2.0;
const UPDATE_HINT_MAX_ATTEMPTS: u32 = 10;

const TOAST_TOTAL_S: f32 = 14.0;
const TOAST_FADE_IN_S: f32 = 0.35;
const TOAST_FADE_OUT_S: f32 = 0.60;
const MODAL_FADE_IN_S: f32 = 0.18;
const MODAL_FADE_OUT_S: f32 = 0.16;
const PAUSE_TICK_STALE_MS: u64 = 120;
/// Cooldown after closing the modal so the same A/Enter/click that dismissed Cancel
/// cannot immediately re-trigger `on_pause_select`.
const REOPEN_COOLDOWN_MS: u64 = 350;
/// Defer Pause Menu registration briefly so "Quit Game" appears at the bottom (below other plugins).
const REGISTER_DELAY_TICKS: u32 = 15;

#[repr(C)]
pub struct ViseStrView {
    data: *const u8,
    len: usize,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct ViseHandle {
    id: u32,
    generation: u32,
}

#[repr(C)]
struct ViseNativeCtx {
    size: u32,
    arg_count: u32,
    return_count: u32,
    flags: u32,
    args: [u64; 32],
    returns: [u64; 4],
}

#[repr(C)]
struct ViseDrawApi {
    size: u32,
    reserved: u32,
    ctx: *mut c_void,
    viewport_width: f32,
    viewport_height: f32,
    draw_rect: unsafe extern "C" fn(*mut c_void, f32, f32, f32, f32, f32, f32, f32, f32, f32),
    draw_rect_outline:
        unsafe extern "C" fn(*mut c_void, f32, f32, f32, f32, f32, f32, f32, f32, f32, f32),
    draw_line: unsafe extern "C" fn(*mut c_void, f32, f32, f32, f32, f32, f32, f32, f32, f32),
    draw_text:
        unsafe extern "C" fn(*mut c_void, f32, f32, ViseStrView, f32, f32, f32, f32, f32, i32),
    measure_text: unsafe extern "C" fn(*mut c_void, ViseStrView, f32, *mut f32, *mut f32),
    draw_text_px: Option<
        unsafe extern "C" fn(*mut c_void, f32, f32, ViseStrView, f32, i32, f32, f32, f32, f32, i32),
    >,
    measure_text_px:
        Option<unsafe extern "C" fn(*mut c_void, ViseStrView, f32, i32, *mut f32, *mut f32)>,
}

/// Draws pixel-snapped crisp text using `draw_text_px` when the VISE host provides it,
/// falling back to scaled `draw_text` on older hosts.
#[allow(clippy::too_many_arguments)]
unsafe fn draw_crisp_text(
    draw: &ViseDrawApi,
    x: f32,
    y: f32,
    text: ViseStrView,
    size_px: f32,
    weight: i32,
    r: f32,
    g: f32,
    b: f32,
    a: f32,
    align: i32,
) {
    let sx = x.round();
    let sy = y.round();
    let has_px = (draw.size as usize) >= std::mem::size_of::<ViseDrawApi>();
    if has_px {
        if let Some(f) = draw.draw_text_px {
            unsafe {
                f(
                    draw.ctx,
                    sx,
                    sy,
                    text,
                    size_px.round(),
                    weight,
                    r,
                    g,
                    b,
                    a,
                    align,
                )
            };
            return;
        }
    }
    unsafe { (draw.draw_text)(draw.ctx, sx, sy, text, size_px / 16.0, r, g, b, a, align) };
}

#[repr(C)]
struct VisePauseCommand {
    size: u32,
    kind: u32,
    event_rva: u64,
    router: *mut c_void,
    event: *mut c_void,
}

type VisePauseSelectFn = unsafe extern "C" fn(*mut c_void, ViseHandle) -> i32;
type VisePauseCommandFn =
    unsafe extern "C" fn(*mut c_void, ViseHandle, *const VisePauseCommand) -> i32;

#[repr(C)]
struct VisePauseEntryDesc {
    size: u32,
    flags: u32,
    label: ViseStrView,
    on_select: VisePauseSelectFn,
    on_command: Option<VisePauseCommandFn>,
    user: *mut c_void,
}

type ViseTickFn = unsafe extern "C" fn(*mut c_void, f64);
type ViseHudFn = unsafe extern "C" fn(*mut c_void, *const ViseDrawApi);
type ViseKeyFn = unsafe extern "C" fn(*mut c_void, u32, i32, u32);
type ViseLogFn = unsafe extern "C" fn(*mut c_void, i32, ViseStrView);
type ViseRegisterTickFn =
    unsafe extern "C" fn(*mut c_void, ViseTickFn, *mut c_void, *mut ViseHandle) -> i32;
type ViseUnregisterTickFn = unsafe extern "C" fn(*mut c_void, ViseHandle) -> i32;
type ViseInvokeNativeFn = unsafe extern "C" fn(*mut c_void, u64, *mut ViseNativeCtx) -> i32;
type ViseRegisterHudFn =
    unsafe extern "C" fn(*mut c_void, ViseHudFn, *mut c_void, *mut ViseHandle) -> i32;
type ViseUnregisterHudFn = unsafe extern "C" fn(*mut c_void, ViseHandle) -> i32;
type ViseRegisterKeyFn =
    unsafe extern "C" fn(*mut c_void, ViseKeyFn, *mut c_void, *mut ViseHandle) -> i32;
type ViseUnregisterKeyFn = unsafe extern "C" fn(*mut c_void, ViseHandle) -> i32;
type ViseRegisterPauseEntryFn =
    unsafe extern "C" fn(*mut c_void, *const VisePauseEntryDesc, *mut ViseHandle) -> i32;
type ViseUnregisterPauseEntryFn = unsafe extern "C" fn(*mut c_void, ViseHandle) -> i32;
type ViseSetPausePageActiveFn = unsafe extern "C" fn(*mut c_void, ViseHandle, i32) -> i32;
type ViseReturnToPauseEntryFn = unsafe extern "C" fn(*mut c_void, ViseHandle) -> i32;

#[repr(C)]
pub struct ViseHostHeader {
    size: u32,
    abi_major: u16,
    abi_minor: u16,
    ctx: *mut c_void,
}

#[repr(C)]
pub struct VisePluginInfo {
    pub size: u32,
    pub abi_major: u16,
    pub abi_minor: u16,
    pub name: ViseStrView,
    pub version: ViseStrView,
    pub author: ViseStrView,
}

struct HostSession {
    host: usize,
    invoke_native: Option<ViseInvokeNativeFn>,
    set_pause_page_active: Option<ViseSetPausePageActiveFn>,
    return_to_pause_entry: Option<ViseReturnToPauseEntryFn>,
    tick: ViseHandle,
    hud: Option<ViseHandle>,
    key: Option<ViseHandle>,
    pause_entry: Option<ViseHandle>,
}

struct UpdateHintState {
    elapsed_s: f64,
    next_try_s: f64,
    attempts: u32,
}

#[derive(Clone, Copy)]
enum ModalAnim {
    Hidden,
    FadingIn(Instant),
    FadingOut {
        started: Instant,
        selected: ModalButton,
    },
}

static SESSION: std::sync::OnceLock<Mutex<Option<HostSession>>> = std::sync::OnceLock::new();
static HUD_ACTIVE: AtomicBool = AtomicBool::new(false);
static MODAL_OPEN: AtomicBool = AtomicBool::new(false);
static MODAL_VISIBLE: AtomicBool = AtomicBool::new(false);
static QUITTING: AtomicBool = AtomicBool::new(false);
static TICK_COUNT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
static TICK_EPOCH: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
static LAST_TICK_MS: AtomicU64 = AtomicU64::new(0);
static LAST_CLOSED_MS: AtomicU64 = AtomicU64::new(0);
static MODAL_ANIM: Mutex<ModalAnim> = Mutex::new(ModalAnim::Hidden);
static MODAL_STATE: Mutex<QuitModalState> = Mutex::new(QuitModalState::new());
static PAD_POLLER: Mutex<GamepadPoller> = Mutex::new(GamepadPoller::new());
static KEY_POLLER: Mutex<KeyboardPoller> = Mutex::new(KeyboardPoller::new());
static MOUSE_TRACKER: Mutex<MouseTracker> = Mutex::new(MouseTracker::new());
struct ToastActiveState {
    started: Instant,
    slot: u32,
    mutex: usize,
}

impl ToastActiveState {
    fn acquire() -> Self {
        let pid = unsafe { GetCurrentProcessId() };
        for slot in 0..4u32 {
            let name: Vec<u16> = format!("Local\\AuroViseToastSlot_{pid}_{slot}\0")
                .encode_utf16()
                .collect();
            let h = unsafe { CreateMutexW(std::ptr::null(), 0, name.as_ptr()) };
            if h.is_null() {
                continue;
            }
            if unsafe { GetLastError() } != ERROR_ALREADY_EXISTS {
                return Self {
                    started: Instant::now(),
                    slot,
                    mutex: h as usize,
                };
            }
            unsafe { CloseHandle(h) };
        }
        Self {
            started: Instant::now(),
            slot: 0,
            mutex: 0,
        }
    }
}

impl Drop for ToastActiveState {
    fn drop(&mut self) {
        if self.mutex != 0 {
            unsafe {
                CloseHandle(self.mutex as HANDLE);
            }
        }
    }
}

static TOAST_STATE: Mutex<Option<ToastActiveState>> = Mutex::new(None);
static HINT_STATE: Mutex<UpdateHintState> = Mutex::new(UpdateHintState {
    elapsed_s: 0.0,
    next_try_s: UPDATE_HINT_INITIAL_DELAY_S,
    attempts: 0,
});

fn host_ptr<T>(host: *const ViseHostHeader, byte_off: usize) -> Option<T> {
    if host.is_null() {
        return None;
    }
    let size = unsafe { (*host).size } as usize;
    if size < byte_off + std::mem::size_of::<T>() {
        return None;
    }
    Some(unsafe { ((host as *const u8).add(byte_off) as *const T).read_unaligned() })
}

fn static_view(s: &'static str) -> ViseStrView {
    ViseStrView {
        data: s.as_ptr(),
        len: s.len(),
    }
}

fn view_of(s: &str) -> ViseStrView {
    ViseStrView {
        data: s.as_ptr(),
        len: s.len(),
    }
}

fn monotonic_ms() -> u64 {
    let epoch = TICK_EPOCH.get_or_init(Instant::now);
    (epoch.elapsed().as_millis() as u64).saturating_add(1)
}

fn is_gameplay_paused() -> bool {
    let last = LAST_TICK_MS.load(Ordering::Relaxed);
    last != 0 && monotonic_ms().saturating_sub(last) >= PAUSE_TICK_STALE_MS
}

fn emit_log(host: Option<usize>, level: i32, msg: &str) {
    log::line(msg);
    let Some(host_addr) = host else {
        return;
    };
    let host_ptr_raw = host_addr as *const ViseHostHeader;
    if let Some(log_fn) = host_ptr::<ViseLogFn>(host_ptr_raw, 16) {
        unsafe {
            log_fn((*host_ptr_raw).ctx, level, view_of(msg));
        }
    }
}

fn close_modal_now() {
    MODAL_OPEN.store(false, Ordering::Release);
    LAST_CLOSED_MS.store(monotonic_ms(), Ordering::Release);
    let close_ctx = {
        let guard = SESSION
            .get()
            .map(|m| m.lock().unwrap_or_else(|e| e.into_inner()));
        guard.as_ref().and_then(|g| g.as_ref()).and_then(|s| {
            s.pause_entry.map(|entry| {
                (
                    s.host,
                    entry,
                    s.set_pause_page_active,
                    s.return_to_pause_entry,
                )
            })
        })
    };
    if let Some((host, entry, set_active, return_entry)) = close_ctx {
        let host_ptr_raw = host as *const ViseHostHeader;
        if let Some(f) = set_active {
            let _ = unsafe { f((*host_ptr_raw).ctx, entry, 0) };
        }
        if let Some(f) = return_entry {
            let _ = unsafe { f((*host_ptr_raw).ctx, entry) };
        }
    }
}

fn start_modal_close(selected: ModalButton) {
    close_modal_now();
    *MODAL_ANIM.lock().unwrap_or_else(|e| e.into_inner()) = ModalAnim::FadingOut {
        started: Instant::now(),
        selected,
    };
}

unsafe extern "C" fn on_pause_select(_user: *mut c_void, entry: ViseHandle) -> i32 {
    if QUITTING.load(Ordering::Acquire) {
        return 1;
    }
    let closed_ms = LAST_CLOSED_MS.load(Ordering::Acquire);
    if closed_ms != 0 && monotonic_ms().saturating_sub(closed_ms) < REOPEN_COOLDOWN_MS {
        return 1;
    }
    if !is_gameplay_paused() {
        return 0;
    }
    if config::skip_confirmation_enabled() {
        QUITTING.store(true, Ordering::Release);
        quit_modal::request_clean_exit();
        return 1;
    }
    MODAL_STATE.lock().unwrap_or_else(|e| e.into_inner()).open();
    PAD_POLLER
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .reset_on_open();
    KEY_POLLER
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .reset_on_open();
    MOUSE_TRACKER
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .reset_on_open();
    *MODAL_ANIM.lock().unwrap_or_else(|e| e.into_inner()) = ModalAnim::FadingIn(Instant::now());
    MODAL_VISIBLE.store(true, Ordering::Release);
    MODAL_OPEN.store(true, Ordering::Release);

    let active_fn = {
        let guard = SESSION
            .get()
            .map(|m| m.lock().unwrap_or_else(|e| e.into_inner()));
        guard
            .as_ref()
            .and_then(|g| g.as_ref())
            .and_then(|s| s.set_pause_page_active.map(|f| (s.host, f)))
    };
    if let Some((host, set_active)) = active_fn {
        let host_ptr_raw = host as *const ViseHostHeader;
        let _ = unsafe { set_active((*host_ptr_raw).ctx, entry, 1) };
    }
    1
}

unsafe extern "C" fn on_pause_command(
    _user: *mut c_void,
    _entry: ViseHandle,
    _cmd: *const VisePauseCommand,
) -> i32 {
    if MODAL_OPEN.load(Ordering::Acquire) {
        1
    } else {
        0
    }
}

unsafe extern "C" fn on_key(_user: *mut c_void, vk_code: u32, down: i32, _modifiers: u32) {
    if down == 0 || !MODAL_OPEN.load(Ordering::Acquire) {
        return;
    }
    if let Some(action) = quit_modal::action_from_vk(vk_code) {
        MODAL_STATE
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .apply(action);
    }
}

fn ease_out_cubic(t: f32) -> f32 {
    let inv = 1.0 - t.clamp(0.0, 1.0);
    1.0 - inv * inv * inv
}

fn toast_alpha(elapsed_s: f32) -> f32 {
    if elapsed_s < 0.0 || elapsed_s >= TOAST_TOTAL_S {
        return 0.0;
    }
    let fade_in = (elapsed_s / TOAST_FADE_IN_S).clamp(0.0, 1.0);
    let fade_out = ((TOAST_TOTAL_S - elapsed_s) / TOAST_FADE_OUT_S).clamp(0.0, 1.0);
    fade_in.min(fade_out)
}

fn hit(mx: f32, my: f32, x: f32, y: f32, w: f32, h: f32) -> bool {
    mx >= x && mx <= x + w && my >= y && my <= y + h
}

unsafe fn draw_and_update_modal(draw: &ViseDrawApi) {
    if !MODAL_VISIBLE.load(Ordering::Acquire) {
        return;
    }
    let vw = draw.viewport_width;
    let vh = draw.viewport_height;
    if vw < 320.0 || vh < 240.0 {
        return;
    }

    let interactive = MODAL_OPEN.load(Ordering::Acquire);
    let scale = (vh / 1080.0).clamp(0.75, 1.65);

    let cx = vw * 0.5;
    let rule_w = (vw * 0.56).clamp(480.0 * scale, 960.0 * scale);
    let rule_x1 = cx - rule_w * 0.5;
    let rule_x2 = cx + rule_w * 0.5;
    let base_rule_y = vh * 0.45;

    let btn_w = 210.0 * scale;
    let btn_h = 44.0 * scale;
    let btn_gap = 20.0 * scale;
    let btn_y = base_rule_y + 112.0 * scale;
    let cancel_x = cx - btn_gap * 0.5 - btn_w;
    let quit_x = cx + btn_gap * 0.5;

    let mut selected = ModalButton::Cancel;
    let mut trigger_quit = false;
    let mut trigger_close = false;

    if interactive {
        let pad_actions = PAD_POLLER.lock().unwrap_or_else(|e| e.into_inner()).poll();
        let key_actions = KEY_POLLER.lock().unwrap_or_else(|e| e.into_inner()).poll();
        let mouse = MOUSE_TRACKER
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .poll();

        let mut st = MODAL_STATE.lock().unwrap_or_else(|e| e.into_inner());
        for act in pad_actions.into_iter().chain(key_actions) {
            st.apply(act);
        }
        if let Some(m) = mouse {
            let over_cancel = hit(m.x, m.y, cancel_x, btn_y, btn_w, btn_h);
            let over_quit = hit(m.x, m.y, quit_x, btn_y, btn_w, btn_h);
            if m.moved || m.clicked {
                if over_cancel {
                    st.selected = ModalButton::Cancel;
                } else if over_quit {
                    st.selected = ModalButton::Quit;
                }
            }
            if m.clicked {
                if over_cancel {
                    st.apply(quit_modal::ModalAction::Cancel);
                } else if over_quit {
                    st.selected = ModalButton::Quit;
                    st.apply(quit_modal::ModalAction::Confirm);
                }
            }
        }
        selected = st.selected;
        match st.take_outcome() {
            ModalOutcome::None => {}
            ModalOutcome::Close => trigger_close = true,
            ModalOutcome::Quit => trigger_quit = true,
        }
    }

    if trigger_quit {
        QUITTING.store(true, Ordering::Release);
        MODAL_OPEN.store(false, Ordering::Release);
        *MODAL_ANIM.lock().unwrap_or_else(|e| e.into_inner()) = ModalAnim::FadingOut {
            started: Instant::now(),
            selected: ModalButton::Quit,
        };
        quit_modal::request_clean_exit();
    } else if trigger_close {
        start_modal_close(selected);
    }

    let (alpha, slide_y, render_selected) = {
        let mut anim = MODAL_ANIM.lock().unwrap_or_else(|e| e.into_inner());
        match *anim {
            ModalAnim::Hidden => {
                MODAL_VISIBLE.store(false, Ordering::Release);
                return;
            }
            ModalAnim::FadingIn(started) => {
                let p = ease_out_cubic(started.elapsed().as_secs_f32() / MODAL_FADE_IN_S);
                (p, (1.0 - p) * 10.0 * scale, selected)
            }
            ModalAnim::FadingOut {
                started,
                selected: snap,
            } => {
                let t = started.elapsed().as_secs_f32() / MODAL_FADE_OUT_S;
                if t >= 1.0 {
                    *anim = ModalAnim::Hidden;
                    MODAL_VISIBLE.store(false, Ordering::Release);
                    return;
                }
                let p = 1.0 - ease_out_cubic(t);
                (p, (1.0 - p) * 6.0 * scale, snap)
            }
        }
    };

    let rule_y = base_rule_y + slide_y;
    let draw_btn_y = btn_y + slide_y;

    unsafe {
        // Full-screen native alert dim backdrop (no floating card)
        (draw.draw_rect)(
            draw.ctx,
            0.0,
            0.0,
            vw,
            vh,
            0.02,
            0.025,
            0.035,
            0.88 * alpha,
            0.0,
        );

        // Large uppercase title above a wide thin horizontal rule
        draw_crisp_text(
            draw,
            cx,
            rule_y - 58.0 * scale,
            static_view("QUIT GAME"),
            36.0 * scale,
            VISE_FONT_BOLD,
            0.97,
            0.98,
            1.0,
            alpha,
            VISE_TEXT_ALIGN_CENTER,
        );
        (draw.draw_line)(
            draw.ctx,
            rule_x1.round(),
            rule_y.round(),
            rule_x2.round(),
            rule_y.round(),
            1.0,
            1.0,
            1.0,
            1.0,
            0.28 * alpha,
        );

        // Centered body copy
        draw_crisp_text(
            draw,
            cx,
            rule_y + 24.0 * scale,
            static_view("Are you sure you want to quit to desktop?"),
            19.0 * scale,
            VISE_FONT_REGULAR,
            0.92,
            0.94,
            0.97,
            0.96 * alpha,
            VISE_TEXT_ALIGN_CENTER,
        );
        draw_crisp_text(
            draw,
            cx,
            rule_y + 56.0 * scale,
            static_view("Any unsaved progress will be lost."),
            16.0 * scale,
            VISE_FONT_REGULAR,
            0.66,
            0.70,
            0.78,
            0.90 * alpha,
            VISE_TEXT_ALIGN_CENTER,
        );

        // Flat native-style Cancel button
        let cancel_sel = render_selected == ModalButton::Cancel;
        if cancel_sel {
            (draw.draw_rect)(
                draw.ctx,
                cancel_x.round(),
                draw_btn_y.round(),
                btn_w.round(),
                btn_h.round(),
                0.96,
                0.97,
                1.0,
                0.96 * alpha,
                2.0 * scale,
            );
        } else {
            (draw.draw_rect_outline)(
                draw.ctx,
                cancel_x.round(),
                draw_btn_y.round(),
                btn_w.round(),
                btn_h.round(),
                1.0,
                1.0,
                1.0,
                1.0,
                0.22 * alpha,
                2.0 * scale,
            );
        }
        let (ctr, ctg, ctb) = if cancel_sel {
            (0.05, 0.06, 0.08)
        } else {
            (0.86, 0.88, 0.92)
        };
        draw_crisp_text(
            draw,
            cancel_x + btn_w * 0.5,
            draw_btn_y + (btn_h - 18.0 * scale) * 0.5,
            static_view("Cancel"),
            18.0 * scale,
            VISE_FONT_BOLD,
            ctr,
            ctg,
            ctb,
            alpha,
            VISE_TEXT_ALIGN_CENTER,
        );

        // Flat native-style Quit Game button
        let quit_sel = render_selected == ModalButton::Quit;
        if quit_sel {
            (draw.draw_rect)(
                draw.ctx,
                quit_x.round(),
                draw_btn_y.round(),
                btn_w.round(),
                btn_h.round(),
                0.84,
                0.18,
                0.20,
                0.96 * alpha,
                2.0 * scale,
            );
        } else {
            (draw.draw_rect_outline)(
                draw.ctx,
                quit_x.round(),
                draw_btn_y.round(),
                btn_w.round(),
                btn_h.round(),
                1.0,
                1.0,
                1.0,
                1.0,
                0.22 * alpha,
                2.0 * scale,
            );
        }
        draw_crisp_text(
            draw,
            quit_x + btn_w * 0.5,
            draw_btn_y + (btn_h - 18.0 * scale) * 0.5,
            static_view("Quit Game"),
            18.0 * scale,
            VISE_FONT_BOLD,
            0.98,
            0.98,
            1.0,
            alpha,
            VISE_TEXT_ALIGN_CENTER,
        );

        // Centered control hint below buttons (avoids overlapping GTA VI's bottom-right bar)
        draw_crisp_text(
            draw,
            cx,
            draw_btn_y + btn_h + 26.0 * scale,
            static_view("D-Pad / Arrows / Mouse: Select     A / Enter: Confirm     B / Esc: Back"),
            14.5 * scale,
            VISE_FONT_REGULAR,
            0.64,
            0.69,
            0.77,
            0.88 * alpha,
            VISE_TEXT_ALIGN_CENTER,
        );
    }
}

unsafe extern "C" fn on_hud(_user: *mut c_void, draw: *const ViseDrawApi) {
    if draw.is_null() {
        return;
    }
    let draw = unsafe { &*draw };
    unsafe { draw_and_update_modal(draw) };

    if !update_check::has_pending() {
        return;
    }
    let Some(notice) = update_check::peek_pending() else {
        return;
    };
    let (elapsed_s, slot) = {
        let mut guard = TOAST_STATE.lock().unwrap_or_else(|e| e.into_inner());
        let st = guard.get_or_insert_with(ToastActiveState::acquire);
        (st.started.elapsed().as_secs_f32(), st.slot)
    };
    if elapsed_s >= TOAST_TOTAL_S {
        update_check::clear_pending();
        *TOAST_STATE.lock().unwrap_or_else(|e| e.into_inner()) = None;
        return;
    }
    let alpha = toast_alpha(elapsed_s);
    if alpha <= 0.001 {
        return;
    }

    let vw = draw.viewport_width;
    let vh = draw.viewport_height;
    if vw < 320.0 || vh < 240.0 {
        return;
    }
    let scale = (vh / 1080.0).clamp(0.75, 1.5);
    let box_w = (440.0 * scale).min(vw * 0.42);
    let box_h = 84.0 * scale;
    let x = (28.0 * scale).round();
    let y = ((vh - box_h) * 0.5 + (slot as f32) * (box_h + 12.0 * scale)).round();
    let pad = 16.0 * scale;

    let line1 = format!(
        "v{} available (current: v{})",
        notice.latest, notice.current
    );
    let line2 = "github.com/0xAuro/NativeQuit/releases";

    unsafe {
        (draw.draw_rect)(
            draw.ctx,
            x,
            y,
            box_w.round(),
            box_h.round(),
            0.05,
            0.06,
            0.08,
            0.88 * alpha,
            6.0 * scale,
        );
        (draw.draw_rect)(
            draw.ctx,
            x,
            y,
            (4.0 * scale).round(),
            box_h.round(),
            0.86,
            0.24,
            0.26,
            0.96 * alpha,
            2.0 * scale,
        );
        draw_crisp_text(
            draw,
            x + pad + 4.0 * scale,
            y + 10.0 * scale,
            static_view("NativeQuit Update"),
            16.5 * scale,
            VISE_FONT_BOLD,
            0.98,
            0.98,
            1.0,
            alpha,
            VISE_TEXT_ALIGN_LEFT,
        );
        draw_crisp_text(
            draw,
            x + pad + 4.0 * scale,
            y + 34.0 * scale,
            view_of(&line1),
            14.5 * scale,
            VISE_FONT_REGULAR,
            0.88,
            0.91,
            0.95,
            0.95 * alpha,
            VISE_TEXT_ALIGN_LEFT,
        );
        draw_crisp_text(
            draw,
            x + pad + 4.0 * scale,
            y + 56.0 * scale,
            view_of(line2),
            13.0 * scale,
            VISE_FONT_REGULAR,
            0.66,
            0.72,
            0.82,
            0.90 * alpha,
            VISE_TEXT_ALIGN_LEFT,
        );
    }
}

unsafe fn show_hud_hint(
    host: *const ViseHostHeader,
    invoke: ViseInvokeNativeFn,
    title: &str,
    body: &str,
    seconds: f32,
) -> bool {
    let Ok(title_c) = CString::new(title) else {
        return false;
    };
    let Ok(body_c) = CString::new(body) else {
        return false;
    };
    let mut ctx = ViseNativeCtx {
        size: std::mem::size_of::<ViseNativeCtx>() as u32,
        arg_count: 7,
        return_count: 0,
        flags: 0,
        args: [0; 32],
        returns: [0; 4],
    };
    ctx.args[0] = title_c.as_ptr() as u64;
    ctx.args[1] = body_c.as_ptr() as u64;
    ctx.args[2] = u64::from(seconds.to_bits());
    let status = unsafe { invoke((*host).ctx, VISE_SHOW_HINT_HASH, &mut ctx) };
    status == VISE_OK && ctx.return_count >= 1 && (ctx.returns[0] as u32) != 0
}

fn maybe_show_update_hint(dt: f64) {
    if HUD_ACTIVE.load(Ordering::Acquire) || !update_check::has_pending() {
        return;
    }
    let should_try = {
        let mut st = HINT_STATE.lock().unwrap_or_else(|e| e.into_inner());
        if dt.is_finite() && dt > 0.0 {
            st.elapsed_s += dt.min(0.25);
        }
        if st.elapsed_s < st.next_try_s {
            false
        } else {
            st.attempts += 1;
            st.next_try_s = st.elapsed_s + UPDATE_HINT_RETRY_INTERVAL_S;
            true
        }
    };
    if !should_try {
        return;
    }
    let Some(notice) = update_check::peek_pending() else {
        return;
    };
    let (host, invoke_native) = {
        let guard = SESSION
            .get()
            .map(|m| m.lock().unwrap_or_else(|e| e.into_inner()));
        let Some(session) = guard.as_ref().and_then(|g| g.as_ref()) else {
            return;
        };
        (session.host as *const ViseHostHeader, session.invoke_native)
    };
    let Some(invoke) = invoke_native else {
        update_check::clear_pending();
        return;
    };
    let body = notice.hint_body();
    if unsafe {
        show_hud_hint(
            host,
            invoke,
            notice.hint_title(),
            &body,
            UPDATE_HINT_SECONDS,
        )
    } {
        update_check::clear_pending();
        return;
    }
    if HINT_STATE
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .attempts
        >= UPDATE_HINT_MAX_ATTEMPTS
    {
        update_check::clear_pending();
    }
}

fn ensure_pause_entry_registered() {
    let mut guard = SESSION
        .get_or_init(|| Mutex::new(None))
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let Some(session) = guard.as_mut() else {
        return;
    };
    if session.pause_entry.is_some() {
        return;
    }
    let host_ptr_raw = session.host as *const ViseHostHeader;
    let Some(reg_pause) = host_ptr::<ViseRegisterPauseEntryFn>(host_ptr_raw, 184) else {
        return;
    };
    let desc = VisePauseEntryDesc {
        size: std::mem::size_of::<VisePauseEntryDesc>() as u32,
        flags: 0,
        label: static_view("Quit Game"),
        on_select: on_pause_select,
        on_command: Some(on_pause_command),
        user: std::ptr::null_mut(),
    };
    let mut handle = ViseHandle {
        id: 0,
        generation: 0,
    };
    let st = unsafe { reg_pause((*host_ptr_raw).ctx, &desc, &mut handle) };
    if st == VISE_OK {
        session.pause_entry = Some(handle);
        emit_log(
            Some(session.host),
            VISE_LOG_INFO,
            "NativeQuit: registered Pause Menu entry (Quit Game)",
        );
    } else {
        emit_log(
            Some(session.host),
            VISE_LOG_WARN,
            &format!("NativeQuit: register_pause_entry returned {st}"),
        );
    }
}

unsafe extern "C" fn on_tick(_user: *mut c_void, dt: f64) {
    LAST_TICK_MS.store(monotonic_ms(), Ordering::Relaxed);
    if MODAL_OPEN.load(Ordering::Acquire) {
        *MODAL_ANIM.lock().unwrap_or_else(|e| e.into_inner()) = ModalAnim::Hidden;
        MODAL_VISIBLE.store(false, Ordering::Release);
        close_modal_now();
    }
    let ticks = TICK_COUNT.fetch_add(1, Ordering::Relaxed);
    if ticks >= REGISTER_DELAY_TICKS {
        ensure_pause_entry_registered();
    }
    maybe_show_update_hint(dt);
}

/// VISE plugin initialization entrypoint.
///
/// # Safety
/// `host` and `info` must be valid, aligned pointers provided by the VISE host for ABI 1.5+.
#[no_mangle]
pub unsafe extern "C" fn vise_plugin_init(
    host: *const ViseHostHeader,
    info: *mut VisePluginInfo,
) -> i32 {
    if host.is_null() || info.is_null() {
        return VISE_ERR_INVALID_ARG;
    }
    if unsafe { (*host).abi_major } != VISE_ABI_MAJOR {
        return VISE_ERR_ABI_MISMATCH;
    }
    let Some(_log_fn) = host_ptr::<ViseLogFn>(host, 16) else {
        return VISE_ERR_INVALID_ARG;
    };
    let Some(register_tick) = host_ptr::<ViseRegisterTickFn>(host, 24) else {
        return VISE_ERR_INVALID_ARG;
    };
    let Some(_unregister_tick) = host_ptr::<ViseUnregisterTickFn>(host, 32) else {
        return VISE_ERR_INVALID_ARG;
    };
    let invoke_native = host_ptr::<ViseInvokeNativeFn>(host, 64);
    let register_hud = host_ptr::<ViseRegisterHudFn>(host, 152);
    let register_key = host_ptr::<ViseRegisterKeyFn>(host, 168);
    let set_pause_page_active = host_ptr::<ViseSetPausePageActiveFn>(host, 200);
    let return_to_pause_entry = host_ptr::<ViseReturnToPauseEntryFn>(host, 208);

    crate::ensure_runtime_init();

    unsafe {
        (*info).size = std::mem::size_of::<VisePluginInfo>() as u32;
        (*info).abi_major = VISE_ABI_MAJOR;
        (*info).abi_minor = 5;
        (*info).name = static_view("NativeQuit");
        (*info).version = static_view(env!("CARGO_PKG_VERSION"));
        (*info).author = static_view("0xAuro");
    }

    let mut tick_handle = ViseHandle {
        id: 0,
        generation: 0,
    };
    let st = unsafe { register_tick((*host).ctx, on_tick, std::ptr::null_mut(), &mut tick_handle) };
    if st != VISE_OK && st != VISE_ERR_ALREADY_REGISTERED {
        return VISE_ERR_NOT_SUPPORTED;
    }

    let mut hud_handle = None;
    if let Some(reg_hud) = register_hud {
        let mut h = ViseHandle {
            id: 0,
            generation: 0,
        };
        if unsafe { reg_hud((*host).ctx, on_hud, std::ptr::null_mut(), &mut h) } == VISE_OK {
            hud_handle = Some(h);
            HUD_ACTIVE.store(true, Ordering::Release);
        }
    }

    let mut key_handle = None;
    if let Some(reg_key) = register_key {
        let mut k = ViseHandle {
            id: 0,
            generation: 0,
        };
        if unsafe { reg_key((*host).ctx, on_key, std::ptr::null_mut(), &mut k) } == VISE_OK {
            key_handle = Some(k);
        }
    }

    *SESSION
        .get_or_init(|| Mutex::new(None))
        .lock()
        .unwrap_or_else(|e| e.into_inner()) = Some(HostSession {
        host: host as usize,
        invoke_native,
        set_pause_page_active,
        return_to_pause_entry,
        tick: tick_handle,
        hud: hud_handle,
        key: key_handle,
        pause_entry: None,
    });

    emit_log(Some(host as usize), VISE_LOG_INFO, "NativeQuit: init OK");
    VISE_OK
}

/// VISE plugin shutdown entrypoint.
#[no_mangle]
pub extern "C" fn vise_plugin_shutdown() {
    HUD_ACTIVE.store(false, Ordering::Release);
    MODAL_OPEN.store(false, Ordering::Release);
    MODAL_VISIBLE.store(false, Ordering::Release);
    *MODAL_ANIM.lock().unwrap_or_else(|e| e.into_inner()) = ModalAnim::Hidden;
    *TOAST_STATE.lock().unwrap_or_else(|e| e.into_inner()) = None;
    let session = SESSION
        .get()
        .and_then(|m| m.lock().unwrap_or_else(|e| e.into_inner()).take());
    if let Some(s) = session {
        let host = s.host as *const ViseHostHeader;
        if let Some(entry) = s.pause_entry {
            if let Some(unreg) = host_ptr::<ViseUnregisterPauseEntryFn>(host, 192) {
                let _ = unsafe { unreg((*host).ctx, entry) };
            }
        }
        if let Some(key) = s.key {
            if let Some(unreg) = host_ptr::<ViseUnregisterKeyFn>(host, 176) {
                let _ = unsafe { unreg((*host).ctx, key) };
            }
        }
        if let Some(hud) = s.hud {
            if let Some(unreg) = host_ptr::<ViseUnregisterHudFn>(host, 160) {
                let _ = unsafe { unreg((*host).ctx, hud) };
            }
        }
        if let Some(unreg) = host_ptr::<ViseUnregisterTickFn>(host, 32) {
            let _ = unsafe { unreg((*host).ctx, s.tick) };
        }
    }
}
