//! VISE plugin entry (ABI 1.5+). Registers the Pause Menu "Quit Game" entry,
//! native-style confirmation modal, and optional startup update toast.

use std::ffi::{c_void, CString};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicU8, AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock, PoisonError};
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
use windows_sys::Win32::System::Threading::GetCurrentProcessId;

#[link(name = "kernel32")]
extern "system" {
    fn CreateMutexW(
        lp_mutex_attributes: *const c_void,
        b_initial_owner: i32,
        lp_name: *const u16,
    ) -> HANDLE;
    fn WaitForSingleObject(handle: HANDLE, milliseconds: u32) -> u32;
    fn ReleaseMutex(handle: HANDLE) -> i32;
    fn CreateFileMappingW(
        file: HANDLE,
        attrs: *const c_void,
        protect: u32,
        max_size_high: u32,
        max_size_low: u32,
        name: *const u16,
    ) -> HANDLE;
    fn MapViewOfFile(
        mapping: HANDLE,
        desired_access: u32,
        offset_high: u32,
        offset_low: u32,
        bytes_to_map: usize,
    ) -> *mut c_void;
    fn UnmapViewOfFile(base_address: *const c_void) -> i32;
    fn GetTickCount64() -> u64;
    fn CreateEventW(
        attrs: *const c_void,
        manual_reset: i32,
        initial_state: i32,
        name: *const u16,
    ) -> HANDLE;
    fn SetEvent(handle: HANDLE) -> i32;
    fn ResetEvent(handle: HANDLE) -> i32;
}

use crate::busy_ring;
use crate::button_icons::{self, IconId};
use crate::config;
use crate::feature_alert;
use crate::log;
use crate::native_alert::{self, AlertChoice};
use crate::quit_modal::{
    self, GamepadPoller, KeyboardPoller, ModalButton, ModalOutcome, MouseTracker, QuitModalState,
};
use crate::save_flow::{
    FrameAction, SaveAttempt, SaveFlow, IS_MISSION_ACTIVE_HASH, IS_SAVE_IN_PROGRESS_HASH,
    REQUEST_SAVE_HASH, SAVEGAME_IS_AUTOSAVE_ENABLED_HASH, SAVE_WRITE_COUNT_HASH,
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
const VISE_TEXT_ALIGN_RIGHT: i32 = 2;
const VISE_KEY_MOD_CTRL: u32 = 1 << 1;
const VISE_KEY_MOD_ALT: u32 = 1 << 2;
const VISE_KEY_MOD_REPEAT: u32 = 1 << 3;
const VISE_FONT_REGULAR: i32 = 0;
const VISE_FONT_BOLD: i32 = 2;
const VISE_GRADIENT_HORIZONTAL: i32 = 0;
const VISE_GRADIENT_VERTICAL: i32 = 1;
const VISE_PAUSE_ICON_STOCK: u32 = 2;
/// Stock Pause Menu "Game" icon index (ABI 1.9 fallback).
const VISE_PAUSE_ICON_GAME: u32 = 1;
/// Stock Pause Menu "Quit" door/exit icon index (preferred when supported by VISE).
const VISE_PAUSE_ICON_QUIT: u32 = 6;
/// Pause Menu entry flag requesting a top-level row instead of the VISE Plugins list.
const VISE_PAUSE_ENTRY_FLAG_TOP_LEVEL: u32 = 1 << 0;
/// Pause Menu entry flag forcing placement strictly inside the nested VISE Plugins list.
/// Rejected with `VISE_ERR_INVALID_ARG` on older VISE builds that lack bundled-entry support.
const VISE_PAUSE_ENTRY_FLAG_BUNDLED: u32 = 1 << 1;

const VISE_SHOW_HINT_HASH: u64 = 0x5649_5345_484E_5431;
const UPDATE_HINT_SECONDS: f32 = 15.0;
const UPDATE_HINT_INITIAL_DELAY_S: f64 = 4.0;
const UPDATE_HINT_RETRY_INTERVAL_S: f64 = 2.0;
const UPDATE_HINT_MAX_ATTEMPTS: u32 = 10;

const TOAST_TOTAL_S: f32 = 15.0;
const FEATURE_TOAST_TOTAL_S: f32 = 15.0;
const MAX_VISIBLE_TOASTS: usize = 4;
const TOAST_GAP_PX: f32 = 12.0;
const TOAST_STALE_MS: u64 = 2000;
const FEATURE_GRACE_S: f32 = 1.5;
const TOAST_MOD_ID: u64 = 1; // 1 = NativeQuit, 2 = NativeFirstPerson, 3 = NativeTransmission
const TOAST_PRIO_VISE: u32 = 0;
const TOAST_PRIO_MOD: u32 = 1;
const TOAST_PRIO_FEATURE: u32 = 2;
const TOAST_FADE_IN_S: f32 = 0.35;
const TOAST_FADE_OUT_S: f32 = 0.60;
const MODAL_FADE_IN_S: f32 = 0.18;
/// Floor applied to the fade-in curve on the very first rendered frame so the modal
/// appears immediately on click instead of waiting through an invisible alpha = 0 frame.
const MODAL_FADE_IN_MIN_T: f32 = 0.12;
const MODAL_FADE_OUT_S: f32 = 0.16;
/// Prompts out, black in. Shorter than `SAVE_RELEASE_DELAY_MS`, so the screen is covered
/// before the Pause Menu is asked to close.
const CLOSING_FADE_S: f32 = 0.20;
const BUSY_RING_SIZE: f32 = 44.0;
const PAUSE_TICK_STALE_MS: u64 = 120;
/// Cooldown after closing the modal so the same A/Enter/click that dismissed Cancel
/// cannot immediately re-trigger `on_pause_select`.
const REOPEN_COOLDOWN_MS: u64 = 350;
/// Window after a keyboard key press during which opening the Pause Menu entry
/// is treated as keyboard-initiated even if a controller is connected.
const RECENT_KB_OPEN_WINDOW_MS: u64 = 600;

#[expect(
    clippy::fn_params_excessive_bools,
    reason = "pure truth-table helper over independent input detection flags"
)]
fn resolve_opening_gamepad_mode(
    already_init: bool,
    prev_is_pad: bool,
    pad_active: bool,
    pad_connected: bool,
    kb_or_mouse_active: bool,
    recent_kb: bool,
) -> bool {
    if pad_active && !kb_or_mouse_active {
        true
    } else if (kb_or_mouse_active && !pad_active) || recent_kb {
        false
    } else if pad_connected {
        true
    } else if !already_init {
        false
    } else {
        prev_is_pad
    }
}

fn should_handle_key_event(down: i32, modifiers: u32, modal_open: bool) -> bool {
    down != 0
        && (modifiers & (VISE_KEY_MOD_REPEAT | VISE_KEY_MOD_CTRL | VISE_KEY_MOD_ALT)) == 0
        && modal_open
}

fn should_ignore_pause_select(
    quitting: bool,
    modal_open: bool,
    modal_visible: bool,
    closed_ms: u64,
    now_ms: u64,
) -> bool {
    quitting
        || modal_open
        || modal_visible
        || (closed_ms != 0 && now_ms.saturating_sub(closed_ms) < REOPEN_COOLDOWN_MS)
}

fn modal_fade_in_progress(elapsed_s: f32) -> f32 {
    let raw_t = (elapsed_s / MODAL_FADE_IN_S).clamp(0.0, 1.0);
    ease_out_cubic(raw_t.max(MODAL_FADE_IN_MIN_T))
}

fn prompt_icons_for_device(
    is_pad: bool,
    kind: quit_modal::GamepadKind,
) -> (IconId, &'static str, IconId, &'static str) {
    if is_pad {
        match kind {
            quit_modal::GamepadKind::PlayStation => (IconId::PsCross, "X", IconId::PsCircle, "O"),
            quit_modal::GamepadKind::Nintendo => (IconId::SwitchB, "B", IconId::SwitchA, "A"),
            quit_modal::GamepadKind::Xbox => (IconId::XboxA, "A", IconId::XboxB, "B"),
        }
    } else {
        (IconId::KeyEnter, "Enter", IconId::KeyEsc, "Esc")
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum HudPrewarmStage {
    WaitInitial,
    WarmBoldFont,
    WaitAfterFont,
    WarmInput,
    WarmPrimaryIcon,
    WarmSecondaryIcon,
    Done,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum HudPrewarmAction {
    BoldFont,
    Input,
    Icon(IconId),
}

struct HudPrewarmState {
    stage: HudPrewarmStage,
    wait_frames: u8,
    is_pad: bool,
    kind: quit_modal::GamepadKind,
}

impl HudPrewarmState {
    const fn new() -> Self {
        Self {
            stage: HudPrewarmStage::WaitInitial,
            wait_frames: 2,
            is_pad: false,
            kind: quit_modal::GamepadKind::Xbox,
        }
    }

    fn reset(&mut self) {
        *self = Self::new();
    }

    fn is_done(&self) -> bool {
        self.stage == HudPrewarmStage::Done
    }

    fn set_device(&mut self, is_pad: bool, kind: quit_modal::GamepadKind) {
        self.is_pad = is_pad;
        self.kind = kind;
    }

    fn next_action(&mut self, modal_visible: bool, quitting: bool) -> Option<HudPrewarmAction> {
        if modal_visible || quitting || self.stage == HudPrewarmStage::Done {
            return None;
        }
        match self.stage {
            HudPrewarmStage::WaitInitial => {
                if self.wait_frames > 0 {
                    self.wait_frames -= 1;
                    None
                } else {
                    self.stage = HudPrewarmStage::WarmBoldFont;
                    self.next_action(modal_visible, quitting)
                }
            }
            HudPrewarmStage::WarmBoldFont => {
                self.stage = HudPrewarmStage::WaitAfterFont;
                self.wait_frames = 2;
                Some(HudPrewarmAction::BoldFont)
            }
            HudPrewarmStage::WaitAfterFont => {
                if self.wait_frames > 0 {
                    self.wait_frames -= 1;
                    None
                } else {
                    self.stage = HudPrewarmStage::WarmInput;
                    self.next_action(modal_visible, quitting)
                }
            }
            HudPrewarmStage::WarmInput => {
                self.stage = HudPrewarmStage::WarmPrimaryIcon;
                Some(HudPrewarmAction::Input)
            }
            HudPrewarmStage::WarmPrimaryIcon => {
                let (yes_icon, _, _, _) = prompt_icons_for_device(self.is_pad, self.kind);
                self.stage = HudPrewarmStage::WarmSecondaryIcon;
                Some(HudPrewarmAction::Icon(yes_icon))
            }
            HudPrewarmStage::WarmSecondaryIcon => {
                let (_, _, no_icon, _) = prompt_icons_for_device(self.is_pad, self.kind);
                self.stage = HudPrewarmStage::Done;
                Some(HudPrewarmAction::Icon(no_icon))
            }
            HudPrewarmStage::Done => None,
        }
    }
}
/// Debounce after opening the modal so the key press that opened it cannot immediately
/// confirm or dismiss via `on_key`.
const KEY_OPEN_DEBOUNCE_MS: u64 = 160;
/// Defer Pause Menu registration briefly so "Quit Game" appears at the bottom (below other plugins).
const REGISTER_DELAY_TICKS: u32 = 30;
/// Host API slot of the ABI 1.2 `target_image` entry inside `vise_host_api_v1`.
const TARGET_IMAGE_OFF: usize = 96;
/// Host API slots of the ABI 1.4 script fiber entries inside `vise_host_api_v1`.
const REGISTER_SCRIPT_OFF: usize = 128;
const UNREGISTER_SCRIPT_OFF: usize = 136;
const SCRIPT_WAIT_OFF: usize = 144;
/// Host API slots of the ABI 1.6 hook entries inside `vise_host_api_v1`.
const REGISTER_HOOK_OFF: usize = 216;
const UNREGISTER_HOOK_OFF: usize = 224;
/// Host API slot of the ABI 1.12 `host_info` entry inside `vise_host_api_v1`.
const HOST_INFO_OFF: usize = 240;

#[repr(C)]
struct ViseHookDesc {
    size: u32,
    flags: u32,
    target_rva: u64,
    detour: *mut c_void,
    original: *mut *mut c_void,
    expected: *const u8,
    expected_len: u32,
    reserved: u32,
}

type ViseRegisterHookFn =
    unsafe extern "C" fn(*mut c_void, *const ViseHookDesc, *mut ViseHandle) -> i32;
type ViseUnregisterHookFn = unsafe extern "C" fn(*mut c_void, ViseHandle) -> i32;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct ViseStrView {
    data: *const u8,
    len: usize,
}

#[repr(C)]
struct ViseHostInfoV1 {
    size: u32,
    reserved: u32,
    version: ViseStrView,
    runner_root: ViseStrView,
    game_dir: ViseStrView,
    config_file: ViseStrView,
    plugins_dir: ViseStrView,
    scripts_dir: ViseStrView,
    packages_dir: ViseStrView,
    mods_dir: ViseStrView,
    profiles_dir: ViseStrView,
    features: *const ViseStrView,
    feature_count: usize,
}

type ViseHostInfoFn = unsafe extern "C" fn(*mut c_void, *mut ViseHostInfoV1) -> i32;
type ViseCoreGetHostInfoFn = unsafe extern "C" fn(*mut ViseHostInfoV1) -> i32;

/// Owned snapshot of host paths and release version reported via VISE ABI 1.12 `host_info`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct HostInfoSnapshot {
    pub(crate) version: Option<String>,
    pub(crate) runner_root: Option<PathBuf>,
    pub(crate) game_dir: Option<PathBuf>,
}

fn str_view_to_string(view: ViseStrView) -> Option<String> {
    if view.data.is_null() || view.len == 0 || view.len > 4096 {
        return None;
    }
    // SAFETY: `view` is a borrowed UTF-8 view filled by the VISE host for this session.
    let bytes = unsafe { std::slice::from_raw_parts(view.data, view.len) };
    let text = std::str::from_utf8(bytes).ok()?.trim();
    (!text.is_empty()).then(|| text.to_string())
}

fn snapshot_from_raw_host_info(raw: &ViseHostInfoV1) -> Option<HostInfoSnapshot> {
    let min_size = std::mem::offset_of!(ViseHostInfoV1, game_dir) + size_of::<ViseStrView>();
    if (raw.size as usize) < min_size {
        return None;
    }
    let snap = HostInfoSnapshot {
        version: str_view_to_string(raw.version),
        runner_root: str_view_to_string(raw.runner_root).map(PathBuf::from),
        game_dir: str_view_to_string(raw.game_dir).map(PathBuf::from),
    };
    if snap.version.is_none() && snap.runner_root.is_none() && snap.game_dir.is_none() {
        return None;
    }
    Some(snap)
}

unsafe fn query_host_info(host: *const ViseHostHeader) -> Option<HostInfoSnapshot> {
    const VISE_CORE_W: &[u16] = &[
        b'v' as u16,
        b'i' as u16,
        b's' as u16,
        b'e' as u16,
        b'_' as u16,
        b'c' as u16,
        b'o' as u16,
        b'r' as u16,
        b'e' as u16,
        b'.' as u16,
        b'd' as u16,
        b'l' as u16,
        b'l' as u16,
        0,
    ];
    // SAFETY: `ViseHostInfoV1` is a plain C ABI POD struct; caller sets `size` and `reserved = 0`.
    let mut raw: ViseHostInfoV1 = unsafe { std::mem::zeroed() };
    raw.size = size_of::<ViseHostInfoV1>() as u32;
    if let Some(host_info_fn) = host_ptr::<ViseHostInfoFn>(host, HOST_INFO_OFF) {
        // SAFETY: `host` is non-null (`host_ptr` checked it) and `raw` is properly initialized.
        if unsafe { host_info_fn((*host).ctx, &raw mut raw) } == VISE_OK {
            if let Some(snap) = snapshot_from_raw_host_info(&raw) {
                return Some(snap);
            }
        }
    }

    // SAFETY: queries an already-loaded `vise_core.dll` module without loading new DLLs and
    // invokes the documented `vise_core_get_host_info_v1` ABI 1.12 export if present.
    unsafe {
        let h = GetModuleHandleW(VISE_CORE_W.as_ptr());
        if h.is_null() {
            return None;
        }
        let raw_fn = GetProcAddress(h, c"vise_core_get_host_info_v1".as_ptr().cast())?;
        let get_info: ViseCoreGetHostInfoFn = std::mem::transmute(raw_fn);
        raw = std::mem::zeroed();
        raw.size = size_of::<ViseHostInfoV1>() as u32;
        if get_info(&raw mut raw) == VISE_OK {
            return snapshot_from_raw_host_info(&raw);
        }
    }
    None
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

type ViseDrawRectGradientFn = unsafe extern "C" fn(
    *mut c_void,
    f32,
    f32,
    f32,
    f32,
    f32,
    f32,
    f32,
    f32,
    f32,
    f32,
    f32,
    f32,
    i32,
);

#[repr(C)]
struct ViseDrawApi {
    size: u32,
    reserved: u32,
    ctx: *mut c_void,
    viewport_width: f32,
    viewport_height: f32,
    draw_rect:
        Option<unsafe extern "C" fn(*mut c_void, f32, f32, f32, f32, f32, f32, f32, f32, f32)>,
    draw_rect_outline:
        Option<unsafe extern "C" fn(*mut c_void, f32, f32, f32, f32, f32, f32, f32, f32, f32, f32)>,
    draw_line:
        Option<unsafe extern "C" fn(*mut c_void, f32, f32, f32, f32, f32, f32, f32, f32, f32)>,
    draw_text: Option<
        unsafe extern "C" fn(*mut c_void, f32, f32, ViseStrView, f32, f32, f32, f32, f32, i32),
    >,
    measure_text: Option<unsafe extern "C" fn(*mut c_void, ViseStrView, f32, *mut f32, *mut f32)>,
    draw_text_px: Option<
        unsafe extern "C" fn(*mut c_void, f32, f32, ViseStrView, f32, i32, f32, f32, f32, f32, i32),
    >,
    measure_text_px:
        Option<unsafe extern "C" fn(*mut c_void, ViseStrView, f32, i32, *mut f32, *mut f32)>,
    // ABI 1.10: present when size >= offset_of!(ViseDrawApi, destroy_canvas) + 8.
    draw_rect_gradient: Option<ViseDrawRectGradientFn>,
    push_clip_rect: Option<unsafe extern "C" fn(*mut c_void, f32, f32, f32, f32)>,
    pop_clip_rect: Option<unsafe extern "C" fn(*mut c_void)>,
    create_canvas: Option<button_icons::CreateCanvasFn>,
    update_canvas: Option<button_icons::UpdateCanvasFn>,
    draw_canvas: Option<button_icons::DrawCanvasFn>,
    destroy_canvas: Option<button_icons::DestroyCanvasFn>,
}

type DrawRectFn = unsafe extern "C" fn(*mut c_void, f32, f32, f32, f32, f32, f32, f32, f32, f32);
type DrawRectOutlineFn =
    unsafe extern "C" fn(*mut c_void, f32, f32, f32, f32, f32, f32, f32, f32, f32, f32);
type DrawTextFn =
    unsafe extern "C" fn(*mut c_void, f32, f32, ViseStrView, f32, f32, f32, f32, f32, i32);
type MeasureTextFn = unsafe extern "C" fn(*mut c_void, ViseStrView, f32, *mut f32, *mut f32);
type DrawTextPxFn =
    unsafe extern "C" fn(*mut c_void, f32, f32, ViseStrView, f32, i32, f32, f32, f32, f32, i32);
type MeasureTextPxFn = unsafe extern "C" fn(*mut c_void, ViseStrView, f32, i32, *mut f32, *mut f32);
type PushClipRectFn = unsafe extern "C" fn(*mut c_void, f32, f32, f32, f32);
type PopClipRectFn = unsafe extern "C" fn(*mut c_void);

/// Size-checked view copied from `*const ViseDrawApi` without creating an oversized `&ViseDrawApi`
/// reference over smaller ABI 1.4-1.9 host stack structs.
#[derive(Clone, Copy)]
struct DrawView {
    size: usize,
    ctx: *mut c_void,
    viewport_width: f32,
    viewport_height: f32,
    draw_rect: DrawRectFn,
    draw_rect_outline: DrawRectOutlineFn,
    draw_text: DrawTextFn,
    measure_text: MeasureTextFn,
    draw_text_px: Option<DrawTextPxFn>,
    measure_text_px: Option<MeasureTextPxFn>,
    draw_rect_gradient: Option<ViseDrawRectGradientFn>,
    push_clip_rect: Option<PushClipRectFn>,
    pop_clip_rect: Option<PopClipRectFn>,
    create_canvas: Option<button_icons::CreateCanvasFn>,
    update_canvas: Option<button_icons::UpdateCanvasFn>,
    draw_canvas: Option<button_icons::DrawCanvasFn>,
    destroy_canvas: Option<button_icons::DestroyCanvasFn>,
}

impl DrawView {
    unsafe fn read_opt<T: Copy>(raw: *const ViseDrawApi, size: usize, offset: usize) -> Option<T> {
        if size < offset + size_of::<Option<T>>() {
            return None;
        }
        // SAFETY: caller guarantees `raw` points to at least `size` readable bytes.
        unsafe {
            raw.cast::<u8>()
                .add(offset)
                .cast::<Option<T>>()
                .read_unaligned()
        }
    }

    unsafe fn from_raw(raw: *const ViseDrawApi) -> Option<Self> {
        if raw.is_null() {
            return None;
        }
        let base_min = std::mem::offset_of!(ViseDrawApi, measure_text) + size_of::<usize>();
        // SAFETY: VISE guarantees `raw` begins with the `u32 size` field.
        let size = unsafe { raw.cast::<u32>().read_unaligned() as usize };
        if size < base_min {
            return None;
        }
        // SAFETY: `size >= base_min` covers all base ABI 1.4 fields up through `measure_text`.
        let (ctx, viewport_width, viewport_height) = unsafe {
            let base = raw.cast::<u8>();
            let ctx = base
                .add(std::mem::offset_of!(ViseDrawApi, ctx))
                .cast::<*mut c_void>()
                .read_unaligned();
            let vw = base
                .add(std::mem::offset_of!(ViseDrawApi, viewport_width))
                .cast::<f32>()
                .read_unaligned();
            let vh = base
                .add(std::mem::offset_of!(ViseDrawApi, viewport_height))
                .cast::<f32>()
                .read_unaligned();
            (ctx, vw, vh)
        };
        if !viewport_width.is_finite()
            || !viewport_height.is_finite()
            || viewport_width <= 0.0
            || viewport_height <= 0.0
        {
            return None;
        }
        // SAFETY: each optional slot is bounds-checked against `size` by `read_opt`.
        unsafe {
            let draw_rect =
                Self::read_opt(raw, size, std::mem::offset_of!(ViseDrawApi, draw_rect))?;
            let draw_rect_outline = Self::read_opt(
                raw,
                size,
                std::mem::offset_of!(ViseDrawApi, draw_rect_outline),
            )?;
            let draw_text =
                Self::read_opt(raw, size, std::mem::offset_of!(ViseDrawApi, draw_text))?;
            let measure_text =
                Self::read_opt(raw, size, std::mem::offset_of!(ViseDrawApi, measure_text))?;
            Some(Self {
                size,
                ctx,
                viewport_width,
                viewport_height,
                draw_rect,
                draw_rect_outline,
                draw_text,
                measure_text,
                draw_text_px: Self::read_opt(
                    raw,
                    size,
                    std::mem::offset_of!(ViseDrawApi, draw_text_px),
                ),
                measure_text_px: Self::read_opt(
                    raw,
                    size,
                    std::mem::offset_of!(ViseDrawApi, measure_text_px),
                ),
                draw_rect_gradient: Self::read_opt(
                    raw,
                    size,
                    std::mem::offset_of!(ViseDrawApi, draw_rect_gradient),
                ),
                push_clip_rect: Self::read_opt(
                    raw,
                    size,
                    std::mem::offset_of!(ViseDrawApi, push_clip_rect),
                ),
                pop_clip_rect: Self::read_opt(
                    raw,
                    size,
                    std::mem::offset_of!(ViseDrawApi, pop_clip_rect),
                ),
                create_canvas: Self::read_opt(
                    raw,
                    size,
                    std::mem::offset_of!(ViseDrawApi, create_canvas),
                ),
                update_canvas: Self::read_opt(
                    raw,
                    size,
                    std::mem::offset_of!(ViseDrawApi, update_canvas),
                ),
                draw_canvas: Self::read_opt(
                    raw,
                    size,
                    std::mem::offset_of!(ViseDrawApi, draw_canvas),
                ),
                destroy_canvas: Self::read_opt(
                    raw,
                    size,
                    std::mem::offset_of!(ViseDrawApi, destroy_canvas),
                ),
            })
        }
    }
}

static INPUT_IS_GAMEPAD: AtomicBool = AtomicBool::new(false);
static INPUT_DEVICE_INIT: AtomicBool = AtomicBool::new(false);
static LAST_KB_INPUT_MS: AtomicU64 = AtomicU64::new(0);
static CANVAS_ABI_WARN_LOGGED: AtomicBool = AtomicBool::new(false);
static HOST_ABI_MINOR: std::sync::atomic::AtomicU16 = std::sync::atomic::AtomicU16::new(0);
static LAST_CANVAS_DESTROY: Mutex<Option<(usize, button_icons::DestroyCanvasFn)>> =
    Mutex::new(None);

fn has_abi_110_canvas(draw: &DrawView) -> bool {
    let min_size = std::mem::offset_of!(ViseDrawApi, destroy_canvas) + size_of::<usize>();
    let ok = draw.size >= min_size
        && draw.create_canvas.is_some()
        && draw.update_canvas.is_some()
        && draw.draw_canvas.is_some();
    if !ok && !CANVAS_ABI_WARN_LOGGED.swap(true, Ordering::AcqRel) {
        log::line_nonblocking(&format!(
            "NativeQuit: VISE canvas API unavailable (draw.size={}, min={}, create={}, update={}, draw={})",
            draw.size,
            min_size,
            draw.create_canvas.is_some(),
            draw.update_canvas.is_some(),
            draw.draw_canvas.is_some(),
        ));
    }
    ok
}

fn has_abi_110_clip(draw: &DrawView) -> bool {
    draw.push_clip_rect.is_some() && draw.pop_clip_rect.is_some()
}

fn canvas_api(d: &DrawView) -> Option<button_icons::CanvasApi> {
    if !has_abi_110_canvas(d) {
        return None;
    }
    Some(button_icons::CanvasApi {
        ctx: d.ctx,
        create_canvas: d.create_canvas?,
        update_canvas: d.update_canvas?,
        draw_canvas: d.draw_canvas?,
        destroy_canvas: d.destroy_canvas,
    })
}

unsafe fn try_draw_icon(
    d: &DrawView,
    id: IconId,
    x: f32,
    y: f32,
    size: f32,
    rgba: [f32; 4],
) -> bool {
    let Some(api) = canvas_api(d) else {
        return false;
    };
    // SAFETY: `api` holds validated ABI 1.10 canvas callbacks for the active draw frame.
    unsafe { button_icons::draw_icon(api, id, x, y, size, rgba) }
}

/// Draws a hardware linear gradient when the VISE host exposes ABI 1.10 `draw_rect_gradient`.
#[expect(
    clippy::too_many_arguments,
    reason = "mirrors VISE ABI 1.10 draw_rect_gradient signature"
)]
unsafe fn try_draw_gradient(
    draw: &DrawView,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    r0: f32,
    g0: f32,
    b0: f32,
    a0: f32,
    r1: f32,
    g1: f32,
    b1: f32,
    a1: f32,
    direction: i32,
) -> bool {
    if let Some(f) = draw.draw_rect_gradient {
        // SAFETY: `draw_rect_gradient` was validated present within `draw.size`.
        unsafe {
            f(
                draw.ctx, x, y, w, h, r0, g0, b0, a0, r1, g1, b1, a1, direction,
            );
        }
        return true;
    }
    false
}

/// Draws pixel-snapped crisp text using `draw_text_px` when the VISE host provides it,
/// falling back to scaled `draw_text` on older hosts.
unsafe fn draw_crisp_text_impl(
    draw: &DrawView,
    text: ViseStrView,
    paint: crate::cjk_text::TextPaint,
    dynamic_cjk: bool,
) {
    let sx = paint.x.round();
    let sy = paint.y.round();
    let snapped = crate::cjk_text::TextPaint {
        x: sx,
        y: sy,
        ..paint
    };
    let [r, g, b, a] = snapped.rgba;
    if !text.data.is_null() && text.len > 0 {
        // SAFETY: `text` is a valid `ViseStrView` borrowed from a live Rust `&str`.
        let slice = unsafe { std::slice::from_raw_parts(text.data, text.len) };
        if let Ok(s) = std::str::from_utf8(slice) {
            if crate::cjk_text::uses_canvas(s, snapped.weight) {
                if let Some(api) = canvas_api(draw) {
                    let now_ms = monotonic_ms();
                    // SAFETY: `api` holds validated ABI 1.10 canvas callbacks for the active frame.
                    let ok = unsafe {
                        if dynamic_cjk {
                            crate::cjk_text::draw_dynamic_text(api, s, snapped, now_ms)
                        } else {
                            crate::cjk_text::draw_text(api, s, snapped, now_ms)
                        }
                    };
                    if ok {
                        return;
                    }
                }
            }
        }
    }
    // Without a canvas, game-style text falls back to VISE's bold font, placed by its top.
    let weight = host_weight(snapped.weight);
    let sy = if crate::cjk_text::is_game_style(snapped.weight) {
        (sy - snapped.size_px * 0.5).round()
    } else {
        sy
    };
    if let Some(f) = draw.draw_text_px {
        // SAFETY: `draw_text_px` was validated present within `draw.size`.
        unsafe {
            f(
                draw.ctx,
                sx,
                sy,
                text,
                snapped.size_px.round(),
                weight,
                r,
                g,
                b,
                a,
                snapped.align,
            );
        }
        return;
    }
    // SAFETY: `draw.draw_text` is part of the base VISE draw ABI and `text` is valid UTF-8.
    unsafe {
        (draw.draw_text)(
            draw.ctx,
            sx,
            sy,
            text,
            snapped.size_px / 16.0,
            r,
            g,
            b,
            a,
            snapped.align,
        );
    };
}

unsafe fn draw_crisp_text(draw: &DrawView, text: ViseStrView, paint: crate::cjk_text::TextPaint) {
    // SAFETY: forwards to `draw_crisp_text_impl` with the active draw context.
    unsafe { draw_crisp_text_impl(draw, text, paint, false) };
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
    // ABI 1.9 icon tail (ignored safely by ABI 1.5-1.8 hosts).
    icon_kind: u32,
    icon_index: u32,
    icon_key: u64,
}

type ViseTickFn = unsafe extern "C" fn(*mut c_void, f64);
type ViseHudFn = unsafe extern "C" fn(*mut c_void, *const ViseDrawApi);
type ViseKeyFn = unsafe extern "C" fn(*mut c_void, u32, i32, u32);
type ViseLogFn = unsafe extern "C" fn(*mut c_void, i32, ViseStrView);
#[repr(C)]
struct ViseTargetImageInfo {
    size: u32,
    coff_timestamp: u32,
    base_address: u64,
    image_size: u64,
    build: ViseStrView,
}

type ViseTargetImageFn = unsafe extern "C" fn(*mut c_void, *mut ViseTargetImageInfo) -> i32;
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
type ViseScriptFn = unsafe extern "C" fn(*mut c_void);
type ViseRegisterScriptFn =
    unsafe extern "C" fn(*mut c_void, ViseScriptFn, *mut c_void, *mut ViseHandle) -> i32;
type ViseUnregisterScriptFn = unsafe extern "C" fn(*mut c_void, ViseHandle) -> i32;
type ViseScriptWaitFn = unsafe extern "C" fn(*mut c_void, f64) -> i32;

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
    target_image: Option<ViseTargetImageFn>,
    set_pause_page_active: Option<ViseSetPausePageActiveFn>,
    return_to_pause_entry: Option<ViseReturnToPauseEntryFn>,
    tick: ViseHandle,
    hud: Option<ViseHandle>,
    key: Option<ViseHandle>,
    pause_entry: Option<ViseHandle>,
    settings_entry: Option<ViseHandle>,
    script: Option<ViseHandle>,
    push_alert_hook: Option<ViseHandle>,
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
    /// The panel stays up, without its prompts, while `save_flow` runs behind it.
    Saving(Instant),
    Exiting {
        started: Instant,
        selected: ModalButton,
    },
}

static SESSION: OnceLock<Mutex<Option<HostSession>>> = OnceLock::new();
static HUD_ACTIVE: AtomicBool = AtomicBool::new(false);
static MODAL_OPEN: AtomicBool = AtomicBool::new(false);
static MODAL_VISIBLE: AtomicBool = AtomicBool::new(false);
static QUITTING: AtomicBool = AtomicBool::new(false);
static TARGET_IMAGE_RESOLVED: AtomicBool = AtomicBool::new(false);
static PAUSE_ENTRY_DONE: AtomicBool = AtomicBool::new(false);
static SETTINGS_ENTRY_REGISTERED: AtomicBool = AtomicBool::new(false);

pub(crate) fn settings_entry_registered() -> bool {
    SETTINGS_ENTRY_REGISTERED.load(Ordering::Acquire)
}
static TICK_COUNT: AtomicU32 = AtomicU32::new(0);
static TICK_EPOCH: OnceLock<Instant> = OnceLock::new();
static LAST_TICK_MS: AtomicU64 = AtomicU64::new(0);
static LAST_INI_POLL_MS: AtomicU64 = AtomicU64::new(0);
const INI_POLL_INTERVAL_MS: u64 = 500;
/// When the host last drew our HUD callback. A host can accept the registration and still
/// never draw it (VISE with `frame_gen_compat = safe` keeps its overlay off).
static LAST_HUD_MS: AtomicU64 = AtomicU64::new(0);
const HUD_STALE_MS: u64 = 1_000;
const SAVE_DRIVER_INTERVAL_MS: u64 = 50;
static LAST_CLOSED_MS: AtomicU64 = AtomicU64::new(0);
static LAST_OPENED_MS: AtomicU64 = AtomicU64::new(0);
static SAVE_FLOW: Mutex<SaveFlow> = Mutex::new(SaveFlow::new());
static SAVE_FLOW_ACTIVE: AtomicBool = AtomicBool::new(false);
/// The panel on screen saves before it quits.
static MODAL_SAVES: AtomicBool = AtomicBool::new(false);
/// Holds pause-page ownership and swallows the confirming A/Enter press for a brief window
/// after choosing "Save and quit" so it cannot leak into the Pause Menu behind the overlay.
static SAVE_PENDING_RELEASE_MS: AtomicU64 = AtomicU64::new(0);
const SAVE_RELEASE_DELAY_MS: u64 = 240;
/// The question was asked on the game's alert, or not at all: nothing of the panel is drawn on
/// the way out, only the ring or the fade to black.
static CLOSING_WITHOUT_PANEL: AtomicBool = AtomicBool::new(false);
/// The bottom confirmation modal is drawn over a dimmed, buttonless native alert.
static MODAL_OVER_NATIVE_ALERT: AtomicBool = AtomicBool::new(false);
/// The bottom confirmation modal is specifically confirming "Quit Without Saving".
static MODAL_CONFIRMING_UNSAVED: AtomicBool = AtomicBool::new(false);
/// When the bottom confirmation modal finishes fading out after pressing No, restore the
/// 3-button native Exit Game alert instead of returning straight to the Pause Menu.
static MODAL_RESTORE_ALERT_ON_CLOSE: AtomicBool = AtomicBool::new(false);
/// How long the save may wait for the game to run under the alert before the alert gives way.
const ALERT_RESUME_GRACE_MS: u64 = 2_000;
/// The script thread is stopped, not just late.
const ALERT_TICK_STOPPED_MS: u64 = 1_000;
static MODAL_ANIM: Mutex<ModalAnim> = Mutex::new(ModalAnim::Hidden);
/// When the last save could not be confirmed; the notice about it is on screen since then.
static SAVE_FAILED: Mutex<Option<Instant>> = Mutex::new(None);
static SAVE_FAILED_VISIBLE: AtomicBool = AtomicBool::new(false);
/// Set by a failed save so the next "Quit Game" shows the panel even with
/// `skip_confirmation`: it is the only way to reach "Quit without saving".
static SAVE_FAILED_ONCE: AtomicBool = AtomicBool::new(false);
const SAVE_FAILED_NOTICE_S: f32 = 9.0;
static MODAL_STATE: Mutex<QuitModalState> = Mutex::new(QuitModalState::new());
static PAD_POLLER: Mutex<GamepadPoller> = Mutex::new(GamepadPoller::new());
static KEY_POLLER: Mutex<KeyboardPoller> = Mutex::new(KeyboardPoller::new());
static MOUSE_TRACKER: Mutex<MouseTracker> = Mutex::new(MouseTracker::new());
#[repr(C)]
#[derive(Clone, Copy)]
struct ToastBoardEntry {
    active: u32,
    priority: u32,
    owner_key: u64,
    started_ms: u64,
    heartbeat_ms: u64,
    height_px: f32,
    _pad: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct ToastBoard {
    version: u32,
    _pad: u32,
    high_prio_wait_until_ms: u64,
    entries: [ToastBoardEntry; MAX_VISIBLE_TOASTS],
}

struct ToastBoardHandle {
    mutex: usize,
    mapping: usize,
    board: usize,
}

static TOAST_BOARD: Mutex<Option<ToastBoardHandle>> = Mutex::new(None);
static TOAST_BOARD_INIT: AtomicBool = AtomicBool::new(false);
static SAVE_DRIVER_THREAD: Mutex<Option<std::thread::JoinHandle<()>>> = Mutex::new(None);
static CLOSING_EVENT: AtomicUsize = AtomicUsize::new(0);
static HUD_FIRST_SEEN: OnceLock<Instant> = OnceLock::new();
static HUD_PREWARM_DONE: AtomicBool = AtomicBool::new(false);
static HUD_PREWARM: Mutex<HudPrewarmState> = Mutex::new(HudPrewarmState::new());

/// Signals a manual-reset named event (`Local\AuroNativeQuitClosing_<pid>`) while
/// saving/quitting so companion overlays (e.g. `NativeTransmission`'s gauge) stay hidden
/// behind the black saving screen instead of popping back in when the Pause Menu closes.
fn set_closing_event(active: bool) {
    let mut handle = CLOSING_EVENT.load(Ordering::Acquire);
    if handle == 0 {
        if !active {
            return;
        }
        // SAFETY: `GetCurrentProcessId` is always safe and `name` is NUL-terminated UTF-16.
        let created = unsafe {
            let pid = GetCurrentProcessId();
            let name: Vec<u16> = format!("Local\\AuroNativeQuitClosing_{pid}\0")
                .encode_utf16()
                .collect();
            CreateEventW(std::ptr::null(), 1, 0, name.as_ptr()) as usize
        };
        if created == 0 {
            return;
        }
        match CLOSING_EVENT.compare_exchange(0, created, Ordering::AcqRel, Ordering::Acquire) {
            Ok(_) => handle = created,
            Err(existing) => {
                // SAFETY: `created` lost the CAS race and is exclusively owned here.
                unsafe { CloseHandle(created as HANDLE) };
                handle = existing;
            }
        }
    }
    if handle != 0 {
        // SAFETY: `handle` is a live manual-reset event stored in `CLOSING_EVENT`.
        unsafe {
            if active {
                SetEvent(handle as HANDLE);
            } else {
                ResetEvent(handle as HANDLE);
            }
        }
    }
}

fn close_closing_event() {
    let handle = CLOSING_EVENT.swap(0, Ordering::AcqRel);
    if handle != 0 {
        // SAFETY: ownership of `handle` was transferred via `swap(0)`.
        unsafe {
            ResetEvent(handle as HANDLE);
            CloseHandle(handle as HANDLE);
        }
    }
}

fn open_toast_board() -> Option<ToastBoardHandle> {
    const PAGE_READWRITE: u32 = 0x04;
    const FILE_MAP_ALL_ACCESS: u32 = 0x000F_001F;
    let size = size_of::<ToastBoard>() as u32;
    let invalid = -1isize as HANDLE;
    // SAFETY: creates a process-scoped named mutex + pagefile mapping sized to `ToastBoard`,
    // cleaning up partial handles on any failure path.
    unsafe {
        let pid = GetCurrentProcessId();
        let lock_name: Vec<u16> = format!("Local\\AuroViseToastBoardLock_{pid}\0")
            .encode_utf16()
            .collect();
        let mutex = CreateMutexW(std::ptr::null(), 0, lock_name.as_ptr());
        if mutex.is_null() {
            return None;
        }
        let map_name: Vec<u16> = format!("Local\\AuroViseToastBoard_{pid}\0")
            .encode_utf16()
            .collect();
        let mapping = CreateFileMappingW(
            invalid,
            std::ptr::null(),
            PAGE_READWRITE,
            0,
            size,
            map_name.as_ptr(),
        );
        if mapping.is_null() {
            CloseHandle(mutex);
            return None;
        }
        let ptr = MapViewOfFile(mapping, FILE_MAP_ALL_ACCESS, 0, 0, size as usize);
        if ptr.is_null() {
            CloseHandle(mapping);
            CloseHandle(mutex);
            return None;
        }
        Some(ToastBoardHandle {
            mutex: mutex as usize,
            mapping: mapping as usize,
            board: ptr as usize,
        })
    }
}

fn close_toast_board() {
    TOAST_BOARD_INIT.store(false, Ordering::Release);
    let prev = TOAST_BOARD
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .take();
    if let Some(h) = prev {
        // SAFETY: `h` holds the exclusively owned view, mapping, and mutex handles created by
        // `open_toast_board`.
        unsafe {
            if h.board != 0 {
                UnmapViewOfFile(h.board as *const c_void);
            }
            if h.mapping != 0 {
                CloseHandle(h.mapping as HANDLE);
            }
            if h.mutex != 0 {
                CloseHandle(h.mutex as HANDLE);
            }
        }
    }
}

const TOAST_FUTURE_HEARTBEAT_SLOP_MS: u64 = 1_000;

fn sanitize_toast_height(height_px: f32) -> f32 {
    if height_px.is_finite() {
        height_px.clamp(40.0, 600.0)
    } else {
        85.0
    }
}

fn board_expire_stale(board: &mut ToastBoard, now_ms: u64) -> bool {
    if board.version == 0 {
        board.version = 1;
    } else if board.version != 1 {
        return false;
    }
    for e in &mut board.entries {
        if e.active != 0
            && (e.heartbeat_ms > now_ms.saturating_add(TOAST_FUTURE_HEARTBEAT_SLOP_MS)
                || now_ms.saturating_sub(e.heartbeat_ms) > TOAST_STALE_MS)
        {
            e.active = 0;
        }
    }
    true
}

fn board_try_acquire_in(
    board: &mut ToastBoard,
    now_ms: u64,
    owner_key: u64,
    priority: u32,
    initial_height: f32,
) -> bool {
    if let Some(existing) = board
        .entries
        .iter_mut()
        .find(|e| e.active != 0 && e.owner_key == owner_key)
    {
        existing.heartbeat_ms = now_ms;
        return true;
    }
    // Feature alerts yield open slots while a higher-priority update alert is waiting.
    if priority >= TOAST_PRIO_FEATURE && now_ms < board.high_prio_wait_until_ms {
        return false;
    }
    if let Some(free) = board.entries.iter_mut().find(|e| e.active == 0) {
        *free = ToastBoardEntry {
            active: 1,
            priority,
            owner_key,
            started_ms: now_ms,
            heartbeat_ms: now_ms,
            height_px: sanitize_toast_height(initial_height),
            _pad: 0,
        };
        return true;
    }
    if priority < TOAST_PRIO_FEATURE {
        board.high_prio_wait_until_ms = now_ms.saturating_add(500);
    }
    false
}

fn board_target_y_in(
    board: &mut ToastBoard,
    now_ms: u64,
    owner_key: u64,
    height_px: f32,
    base_y: f32,
    gap_px: f32,
) -> f32 {
    let clamped_height = sanitize_toast_height(height_px);
    for e in &mut board.entries {
        if e.active != 0 && e.owner_key == owner_key {
            e.heartbeat_ms = now_ms;
            e.height_px = clamped_height;
        }
    }
    let mut active = [ToastBoardEntry {
        active: 0,
        priority: 0,
        owner_key: 0,
        started_ms: 0,
        heartbeat_ms: 0,
        height_px: 0.0,
        _pad: 0,
    }; MAX_VISIBLE_TOASTS];
    let mut count = 0usize;
    for &e in &board.entries {
        if e.active != 0 && count < MAX_VISIBLE_TOASTS {
            active[count] = e;
            count += 1;
        }
    }
    active[..count].sort_by_key(|e| (e.priority, e.started_ms, e.owner_key));
    let mut y = base_y;
    for e in &active[..count] {
        if e.owner_key == owner_key {
            break;
        }
        y += sanitize_toast_height(e.height_px) + gap_px;
    }
    y
}

fn board_release_in(board: &mut ToastBoard, owner_key: u64) {
    for e in &mut board.entries {
        if e.active != 0 && e.owner_key == owner_key {
            e.active = 0;
        }
    }
}

enum ToastBoardResult<R> {
    Ok(R),
    Unavailable,
    Contended,
}

fn with_toast_board<R>(
    wait_ms: u32,
    f: impl FnOnce(&mut ToastBoard, u64) -> R,
) -> ToastBoardResult<R> {
    const WAIT_OBJECT_0: u32 = 0;
    const WAIT_ABANDONED: u32 = 0x0000_0080;
    let mut guard = TOAST_BOARD.lock().unwrap_or_else(PoisonError::into_inner);
    if !TOAST_BOARD_INIT.swap(true, Ordering::AcqRel) {
        *guard = open_toast_board();
    }
    let Some(h) = guard.as_ref() else {
        return ToastBoardResult::Unavailable;
    };
    // SAFETY: `h.mutex` serializes cross-plugin access to the `ToastBoard` shared memory view
    // `h.board` (sized to `size_of::<ToastBoard>()`). We snapshot by value via `read_volatile`
    // and commit back via `write_volatile` instead of holding a Rust `&mut` reference into
    // process-shared memory, and always release `h.mutex` before returning.
    unsafe {
        let wait = WaitForSingleObject(h.mutex as HANDLE, wait_ms);
        if wait != WAIT_OBJECT_0 && wait != WAIT_ABANDONED {
            return ToastBoardResult::Contended;
        }
        let now_ms = GetTickCount64();
        let board_ptr = h.board as *mut ToastBoard;
        let mut board = board_ptr.read_volatile();
        if !board_expire_stale(&mut board, now_ms) {
            ReleaseMutex(h.mutex as HANDLE);
            return ToastBoardResult::Unavailable;
        }
        let result = f(&mut board, now_ms);
        board_ptr.write_volatile(board);
        ReleaseMutex(h.mutex as HANDLE);
        ToastBoardResult::Ok(result)
    }
}

fn board_try_acquire(owner_key: u64, priority: u32, initial_height: f32) -> bool {
    match with_toast_board(0, |board, now_ms| {
        board_try_acquire_in(board, now_ms, owner_key, priority, initial_height)
    }) {
        ToastBoardResult::Ok(acquired) => acquired,
        // If shared ToastBoard is unavailable (sandbox/version mismatch), fall back locally so
        // toasts still display instead of blacking out permanently.
        ToastBoardResult::Unavailable => true,
        ToastBoardResult::Contended => false,
    }
}

fn board_update_and_target_y(
    owner_key: u64,
    height_px: f32,
    base_y: f32,
    gap_px: f32,
    fallback_y: f32,
) -> f32 {
    match with_toast_board(0, |board, now_ms| {
        board_target_y_in(board, now_ms, owner_key, height_px, base_y, gap_px)
    }) {
        ToastBoardResult::Ok(y) => y,
        ToastBoardResult::Unavailable => base_y,
        ToastBoardResult::Contended => fallback_y,
    }
}

fn board_release(owner_key: u64) {
    // Pass `wait_ms = 0` so `ToastActiveState::drop` on Present never stalls waiting on a sibling
    // plugin's mutex; any un-released slot expires automatically via heartbeat timeout.
    let _ = with_toast_board(0, |board, _now| board_release_in(board, owner_key));
}

struct ToastActiveState {
    started: Instant,
    last_frame: Instant,
    owner_key: u64,
    smooth_y: Option<f32>,
    cached_requesters: Option<(Instant, String)>,
}

impl ToastActiveState {
    fn try_acquire(owner_key: u64, priority: u32, initial_height: f32) -> Option<Self> {
        if !board_try_acquire(owner_key, priority, initial_height) {
            return None;
        }
        let now = Instant::now();
        Some(Self {
            started: now,
            last_frame: now,
            owner_key,
            smooth_y: None,
            cached_requesters: None,
        })
    }

    fn requesters_line(&mut self) -> String {
        let now = Instant::now();
        if let Some((at, ref line)) = self.cached_requesters {
            if now.duration_since(at) < Duration::from_secs(1) {
                return line.clone();
            }
        }
        let line = update_check::vise_requesters_line();
        self.cached_requesters = Some((now, line.clone()));
        line
    }

    fn advance_y(&mut self, card_h: f32, base_y: f32, gap_px: f32) -> f32 {
        let fallback_y = self.smooth_y.unwrap_or(base_y);
        let target_y =
            board_update_and_target_y(self.owner_key, card_h, base_y, gap_px, fallback_y);
        let now = Instant::now();
        let dt = now.duration_since(self.last_frame).as_secs_f32().min(0.1);
        self.last_frame = now;
        let y = match self.smooth_y {
            Some(cur) => {
                let k = 1.0 - (-14.0 * dt).exp();
                let next = cur + (target_y - cur) * k;
                if (target_y - next).abs() < 0.5 {
                    target_y
                } else {
                    next
                }
            }
            None => target_y,
        };
        self.smooth_y = Some(y);
        y
    }
}

impl Drop for ToastActiveState {
    fn drop(&mut self) {
        board_release(self.owner_key);
    }
}

static TOAST_STATE: Mutex<Option<ToastActiveState>> = Mutex::new(None);
static VISE_TOAST_STATE: Mutex<Option<ToastActiveState>> = Mutex::new(None);
static FEATURE_TOAST_STATE: Mutex<Option<ToastActiveState>> = Mutex::new(None);
static HINT_STATE: Mutex<UpdateHintState> = Mutex::new(UpdateHintState {
    elapsed_s: 0.0,
    next_try_s: UPDATE_HINT_INITIAL_DELAY_S,
    attempts: 0,
});

fn host_ptr<T: Copy>(host: *const ViseHostHeader, byte_off: usize) -> Option<T> {
    if host.is_null() {
        return None;
    }
    // SAFETY: `host` is a valid VISE host API table header; we check `size` and read the slot as
    // `Option<T>` so a NULL optional vtable entry safely returns `None` without violating Rust's
    // non-null function-pointer validity invariant.
    unsafe {
        let size = (*host).size as usize;
        if size < byte_off + size_of::<Option<T>>() {
            return None;
        }
        host.cast::<u8>()
            .add(byte_off)
            .cast::<Option<T>>()
            .read_unaligned()
    }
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

fn is_hud_drawing_at(last_hud_ms: u64, now_ms: u64) -> bool {
    last_hud_ms != 0 && now_ms.saturating_sub(last_hud_ms) < HUD_STALE_MS
}

/// Whether anything drawn from `on_hud` can be on screen right now.
fn is_hud_drawing() -> bool {
    is_hud_drawing_at(LAST_HUD_MS.load(Ordering::Acquire), monotonic_ms())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PauseSelectAction {
    ShowModal,
    SaveAndQuit,
    QuitWithoutSaving,
}

#[expect(
    clippy::fn_params_excessive_bools,
    reason = "pure decision matrix over four independent pause-selection flags"
)]
fn select_pause_action(
    hud_drawing: bool,
    skip_confirmation: bool,
    saves: bool,
    save_failed_before: bool,
) -> PauseSelectAction {
    if !hud_drawing {
        // Without an overlay the panel would open unseen and hold Pause Menu input.
        // If a save was just refused, let the second press quit without saving so
        // the user is not trapped in a failing retry loop.
        if saves && !save_failed_before {
            PauseSelectAction::SaveAndQuit
        } else {
            PauseSelectAction::QuitWithoutSaving
        }
    } else if skip_confirmation && !(saves && save_failed_before) {
        if saves {
            PauseSelectAction::SaveAndQuit
        } else {
            PauseSelectAction::QuitWithoutSaving
        }
    } else {
        PauseSelectAction::ShowModal
    }
}

fn emit_log(host: Option<usize>, level: i32, msg: &str) {
    log::line(msg);
    let Some(host_addr) = host else {
        return;
    };
    let host_ptr_raw = host_addr as *const ViseHostHeader;
    if let Some(log_fn) = host_ptr::<ViseLogFn>(host_ptr_raw, 16) {
        // SAFETY: `host_ptr_raw` is the active VISE host table and `msg` outlives the call.
        unsafe {
            log_fn((*host_ptr_raw).ctx, level, view_of(msg));
        }
    }
}

fn release_pause_page_to_host(restore_focus: bool) {
    LAST_CLOSED_MS.store(monotonic_ms(), Ordering::Release);
    let close_ctx = {
        let guard = SESSION
            .get()
            .map(|m| m.lock().unwrap_or_else(PoisonError::into_inner));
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
        // SAFETY: `host_ptr_raw` and `entry` belong to the active VISE session.
        unsafe {
            if restore_focus {
                let returned =
                    return_entry.is_some_and(|f| f((*host_ptr_raw).ctx, entry) == VISE_OK);
                if !returned {
                    if let Some(f) = set_active {
                        let _ = f((*host_ptr_raw).ctx, entry, 0);
                    }
                }
            } else if let Some(f) = set_active {
                let _ = f((*host_ptr_raw).ctx, entry, 0);
            }
        }
    }
}

fn close_modal_now() {
    // The picture behind the panel has no button: nothing else would take it down.
    native_alert::close_on_title_thread();
    MODAL_OVER_NATIVE_ALERT.store(false, Ordering::Release);
    MODAL_CONFIRMING_UNSAVED.store(false, Ordering::Release);
    MODAL_RESTORE_ALERT_ON_CLOSE.store(false, Ordering::Release);
    MODAL_OPEN.store(false, Ordering::Release);
    MODAL_VISIBLE.store(false, Ordering::Release);
    release_pause_page_to_host(false);
}

const fn should_restore_alert_on_modal_cancel(
    over_native_alert: bool,
    confirming_unsaved: bool,
    hud_can_close_alert: bool,
) -> bool {
    over_native_alert && confirming_unsaved && hud_can_close_alert
}

fn start_modal_close(selected: ModalButton) {
    let over_native = MODAL_OVER_NATIVE_ALERT.load(Ordering::Acquire);
    let restore = should_restore_alert_on_modal_cancel(
        over_native,
        MODAL_CONFIRMING_UNSAVED.load(Ordering::Acquire),
        native_alert::hud_can_close_alert(),
    );
    MODAL_RESTORE_ALERT_ON_CLOSE.store(restore, Ordering::Release);
    // Keep any buttonless native alert up during the 160ms fade-out so the Esc press
    // that closed our prompt is absorbed by the alert and cannot leak out to unpause the game.
    if !over_native && !restore {
        let _ = native_alert::try_close_off_thread(monotonic_ms());
    }
    MODAL_OPEN.store(false, Ordering::Release);
    LAST_CLOSED_MS.store(monotonic_ms(), Ordering::Release);
    *MODAL_ANIM.lock().unwrap_or_else(PoisonError::into_inner) = ModalAnim::FadingOut {
        started: Instant::now(),
        selected,
    };
}

/// Switches the panel to its saving state, defers releasing the pause page until the
/// confirming A/Enter press has passed so it cannot leak into Pause Menu submenus, and
/// starts the save sequence.
fn start_save_then_quit(release_page: bool) {
    let now = monotonic_ms();
    set_closing_event(true);
    *MODAL_ANIM.lock().unwrap_or_else(PoisonError::into_inner) = ModalAnim::Saving(Instant::now());
    MODAL_OPEN.store(false, Ordering::Release);
    MODAL_VISIBLE.store(true, Ordering::Release);
    if release_page {
        SAVE_PENDING_RELEASE_MS.store(now.saturating_add(SAVE_RELEASE_DELAY_MS), Ordering::Release);
    } else {
        SAVE_PENDING_RELEASE_MS.store(0, Ordering::Release);
    }
    let hud_drawing = is_hud_drawing();
    // The fade goes with the panel. Without one it would only sound like a fault, and a host
    // that ends the process at once would leave the muted level in the Volume Mixer.
    if hud_drawing {
        quit_modal::set_process_audio_faded(true);
    }
    log::line_nonblocking("NativeQuit: saving before quitting");
    SAVE_FLOW
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .start(now);
    SAVE_FLOW_ACTIVE.store(true, Ordering::Release);
    ensure_save_driver_running(hud_drawing);
}

/// Stands in for `on_hud` whenever the overlay stops drawing (hosts without an overlay or a
/// player who `Alt+Tab`/minimizes right after choosing Save & Quit while paused). Yields while
/// `is_hud_drawing()` stays fresh and automatically takes over if Present pauses.
fn ensure_save_driver_running(hud_drawing: bool) {
    if !hud_drawing {
        log::line_nonblocking("NativeQuit: the host draws no overlay, saving without the panel");
    }
    let mut slot = SAVE_DRIVER_THREAD
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    if let Some(existing) = slot.as_ref() {
        if !existing.is_finished() {
            existing.thread().unpark();
            return;
        }
    }
    if let Some(finished) = slot.take() {
        let _ = finished.join();
    }
    *slot = std::thread::Builder::new()
        .name("nq-save-driver".into())
        .spawn(|| {
            while !QUITTING.load(Ordering::Acquire) && !SHUTTING_DOWN.load(Ordering::Acquire) {
                if !is_hud_drawing() {
                    draw_and_update_save();
                }
                // Checked after the update, so that an abort is always handled above.
                if !is_saving_panel() && !SAVE_FLOW_ACTIVE.load(Ordering::Acquire) {
                    break;
                }
                std::thread::park_timeout(Duration::from_millis(SAVE_DRIVER_INTERVAL_MS));
            }
        })
        .ok();
}

fn join_save_driver_thread(join: bool) {
    let handle = SAVE_DRIVER_THREAD
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .take();
    if let Some(h) = handle {
        h.thread().unpark();
        if join {
            let _ = h.join();
        }
    }
}

/// Calls a native without arguments and returns its first result. Script thread only.
fn call_native(hash: u64) -> Option<u64> {
    let (host, invoke) = {
        let guard = SESSION
            .get()
            .map(|m| m.lock().unwrap_or_else(PoisonError::into_inner));
        let session = guard.as_ref().and_then(|g| g.as_ref())?;
        (
            session.host as *const ViseHostHeader,
            session.invoke_native?,
        )
    };
    let mut call = ViseNativeCtx {
        size: size_of::<ViseNativeCtx>() as u32,
        arg_count: 0,
        return_count: 0,
        flags: 0,
        args: [0; 32],
        returns: [0; 4],
    };
    // SAFETY: invoked on the VISE script thread with a valid `ViseNativeCtx` struct.
    let status = unsafe { invoke((*host).ctx, hash, &raw mut call) };
    (status == VISE_OK && call.return_count >= 1).then_some(call.returns[0])
}

/// The panel is only showing the progress of a save: it takes no input.
fn is_saving_panel() -> bool {
    matches!(
        *MODAL_ANIM.lock().unwrap_or_else(PoisonError::into_inner),
        ModalAnim::Saving(_)
    )
}

/// Script-thread side of the save sequence.
fn tick_save_flow() {
    if !SAVE_FLOW_ACTIVE.load(Ordering::Acquire) {
        return;
    }
    let mut flow = SAVE_FLOW.lock().unwrap_or_else(PoisonError::into_inner);
    if !flow.is_busy() {
        SAVE_FLOW_ACTIVE.store(false, Ordering::Release);
        return;
    }
    flow.on_script_tick(
        monotonic_ms(),
        || call_native(SAVE_WRITE_COUNT_HASH),
        || {
            if call_native(IS_MISSION_ACTIVE_HASH).is_some_and(|v| v as u8 != 0) {
                log::line("NativeQuit: active mission blocks autosave");
                return SaveAttempt::Blocked;
            }
            if call_native(SAVEGAME_IS_AUTOSAVE_ENABLED_HASH).is_some_and(|v| v as u8 == 0) {
                log::line("NativeQuit: autosave is disabled by the game");
                return SaveAttempt::Blocked;
            }
            if call_native(IS_SAVE_IN_PROGRESS_HASH).is_some_and(|v| v as u8 != 0) {
                log::line("NativeQuit: save already in progress, waiting");
                return SaveAttempt::BusyInProgress;
            }
            let accepted = call_native(REQUEST_SAVE_HASH).is_some_and(|r| r as u32 != 0);
            if accepted {
                log::line("NativeQuit: save requested");
                SaveAttempt::Accepted
            } else {
                log::line("NativeQuit: the game refused the save request");
                SaveAttempt::Refused
            }
        },
        || call_native(IS_SAVE_IN_PROGRESS_HASH).is_some_and(|v| v as u8 != 0),
    );
}

fn alert_holds_the_game(saving_ms: u64, last_tick_ms: u64, now_ms: u64) -> bool {
    saving_ms >= ALERT_RESUME_GRACE_MS
        && now_ms.saturating_sub(last_tick_ms) >= ALERT_TICK_STOPPED_MS
}

/// The save needs the game to run. If it stays stopped under the alert, ask the host to take
/// the alert down safely (never invoking raw game functions from off-thread drivers).
fn give_way_if_alert_holds_the_game(now: u64) {
    if !native_alert::is_open() {
        return;
    }
    let saving_ms = match *MODAL_ANIM.lock().unwrap_or_else(PoisonError::into_inner) {
        ModalAnim::Saving(started) => started.elapsed().as_millis() as u64,
        _ => return,
    };
    if alert_holds_the_game(saving_ms, LAST_TICK_MS.load(Ordering::Relaxed), now) {
        log::line("NativeQuit: alert: the game does not run under it, going on without");
        let _ = native_alert::try_close_off_thread(now);
    }
}

/// Frame side of the save sequence: leaves the Pause Menu and quits once the save is written.
fn draw_and_update_save() {
    let release_at = SAVE_PENDING_RELEASE_MS.load(Ordering::Acquire);
    let flow_active = SAVE_FLOW_ACTIVE.load(Ordering::Acquire);
    if release_at == 0 && !flow_active {
        return;
    }
    let now = monotonic_ms();
    if release_at != 0 && now >= release_at {
        SAVE_PENDING_RELEASE_MS.store(0, Ordering::Release);
        release_pause_page_to_host(false);
    }
    if !flow_active {
        return;
    }
    give_way_if_alert_holds_the_game(now);
    let action = {
        let mut flow = SAVE_FLOW.lock().unwrap_or_else(PoisonError::into_inner);
        let act = flow.on_frame(now, is_gameplay_paused());
        if !flow.is_busy() {
            SAVE_FLOW_ACTIVE.store(false, Ordering::Release);
        }
        act
    };
    match action {
        FrameAction::None => {}
        FrameAction::LeavePause { attempt } => {
            let prefer_gamepad = INPUT_IS_GAMEPAD.load(Ordering::Acquire);
            quit_modal::press_leave_pause(prefer_gamepad, attempt);
        }
        FrameAction::Quit => {
            log::line_nonblocking("NativeQuit: save written");
            QUITTING.store(true, Ordering::Release);
            set_closing_event(true);
            *MODAL_ANIM.lock().unwrap_or_else(PoisonError::into_inner) = ModalAnim::Exiting {
                started: Instant::now(),
                selected: ModalButton::Quit,
            };
            MODAL_VISIBLE.store(true, Ordering::Release);
            quit_modal::request_clean_exit();
        }
        FrameAction::Abort => {
            log::line_nonblocking(
                "NativeQuit: the save could not be confirmed, the game stays open",
            );
            native_alert::request_close(now);
            CLOSING_WITHOUT_PANEL.store(false, Ordering::Release);
            quit_modal::set_process_audio_faded(false);
            set_closing_event(false);
            if SAVE_PENDING_RELEASE_MS.swap(0, Ordering::AcqRel) != 0 {
                release_pause_page_to_host(false);
            }
            *SAVE_FAILED.lock().unwrap_or_else(PoisonError::into_inner) = Some(Instant::now());
            SAVE_FAILED_VISIBLE.store(true, Ordering::Release);
            SAVE_FAILED_ONCE.store(true, Ordering::Release);
            if is_saving_panel() {
                *MODAL_ANIM.lock().unwrap_or_else(PoisonError::into_inner) = ModalAnim::Hidden;
                MODAL_VISIBLE.store(false, Ordering::Release);
            }
        }
    }
}

fn initialize_modal_open_input(saves: bool) -> String {
    MODAL_STATE
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .open(saves);
    let pad_info = PAD_POLLER
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .reset_on_open();
    let kb_active = KEY_POLLER
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .reset_on_open();
    MOUSE_TRACKER
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .reset_on_open();
    let mouse_active = MouseTracker::is_left_button_down_in_foreground();
    let now_open = monotonic_ms();
    let last_kb = LAST_KB_INPUT_MS.load(Ordering::Acquire);
    let recent_kb = last_kb != 0 && now_open.saturating_sub(last_kb) < RECENT_KB_OPEN_WINDOW_MS;
    let already_init = INPUT_DEVICE_INIT.swap(true, Ordering::AcqRel);
    let prev_is_pad = INPUT_IS_GAMEPAD.load(Ordering::Acquire);
    let open_is_pad = resolve_opening_gamepad_mode(
        already_init,
        prev_is_pad,
        pad_info.active,
        pad_info.connected,
        kb_active || mouse_active,
        recent_kb,
    );
    INPUT_IS_GAMEPAD.store(open_is_pad, Ordering::Release);
    *MODAL_ANIM.lock().unwrap_or_else(PoisonError::into_inner) =
        ModalAnim::FadingIn(Instant::now());
    LAST_OPENED_MS.store(now_open, Ordering::Release);
    MODAL_VISIBLE.store(true, Ordering::Release);
    MODAL_OPEN.store(true, Ordering::Release);
    format!(
        "NativeQuit: modal open input: is_pad={open_is_pad} (sdl={} xi={} sony={} gi={} winmm={} fg_own={} fg_allowed={} pad_active={} kb_active={} mouse_active={} recent_kb={} kind={:?})",
        pad_info.sdl_connected,
        pad_info.xi_connected,
        pad_info.sony_connected,
        pad_info.gi_connected,
        pad_info.winmm_connected,
        pad_info.fg_own,
        pad_info.fg_allowed,
        pad_info.active,
        kb_active,
        mouse_active,
        recent_kb,
        quit_modal::last_gamepad_kind(),
    )
}

fn quit_without_saving() {
    QUITTING.store(true, Ordering::Release);
    MODAL_SAVES.store(false, Ordering::Release); // no save to show on the way out
    set_closing_event(true);
    MODAL_OPEN.store(false, Ordering::Release);
    *MODAL_ANIM.lock().unwrap_or_else(PoisonError::into_inner) = ModalAnim::Exiting {
        started: Instant::now(),
        selected: ModalButton::Quit,
    };
    MODAL_VISIBLE.store(true, Ordering::Release);
    quit_modal::request_clean_exit();
}

/// Opens the drawn panel over the Pause Menu (or over a dimmed buttonless native alert),
/// holding pause-page input ownership until it closes.
fn open_panel(saves: bool, over_native_alert: bool, confirming_unsaved: bool) {
    MODAL_OVER_NATIVE_ALERT.store(over_native_alert, Ordering::Release);
    MODAL_CONFIRMING_UNSAVED.store(confirming_unsaved, Ordering::Release);
    MODAL_RESTORE_ALERT_ON_CLOSE.store(false, Ordering::Release);
    let open_log = initialize_modal_open_input(saves);
    let active_fn = {
        let guard = SESSION
            .get()
            .map(|m| m.lock().unwrap_or_else(PoisonError::into_inner));
        guard
            .as_ref()
            .and_then(|g| g.as_ref())
            .and_then(|s| Some((s.host, s.pause_entry?, s.set_pause_page_active?)))
    };
    if let Some((host, entry, set_active)) = active_fn {
        let host_ptr_raw = host as *const ViseHostHeader;
        // SAFETY: `host_ptr_raw` and `entry` belong to the active VISE host session.
        let _ = unsafe { set_active((*host_ptr_raw).ctx, entry, 1) };
    }
    log::line_nonblocking(&open_log);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum UnsavedConfirmAction {
    /// Keep the native alert background + text dimmed behind the bottom YES/NO modal.
    ModalOverDimmedAlert,
    /// HUD cannot close a buttonless native alert (e.g. external D3D11 Frame Gen overlay):
    /// close the alert on the title thread first, then show the bottom YES/NO modal.
    ModalOverPauseMenu,
    /// No overlay is drawing: ask YES/NO directly on the native alert.
    NativeTwoButtonAlert,
}

const fn select_unsaved_confirm_action(
    hud_drawing: bool,
    hud_can_close_alert: bool,
) -> UnsavedConfirmAction {
    if !hud_drawing {
        UnsavedConfirmAction::NativeTwoButtonAlert
    } else if hud_can_close_alert {
        UnsavedConfirmAction::ModalOverDimmedAlert
    } else {
        UnsavedConfirmAction::ModalOverPauseMenu
    }
}

/// Snapshots controller, keyboard, and mouse activity so `INPUT_IS_GAMEPAD` stays accurate
/// even when the native alert handled the prompt without opening the drawn panel.
fn refresh_input_device_state() {
    let pad_info = PAD_POLLER
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .reset_on_open();
    let kb_active = KEY_POLLER
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .reset_on_open();
    MOUSE_TRACKER
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .reset_on_open();
    let mouse_active = MouseTracker::is_left_button_down_in_foreground();
    let now = monotonic_ms();
    let last_kb = LAST_KB_INPUT_MS.load(Ordering::Acquire);
    let recent_kb = last_kb != 0 && now.saturating_sub(last_kb) < RECENT_KB_OPEN_WINDOW_MS;
    let already_init = INPUT_DEVICE_INIT.swap(true, Ordering::AcqRel);
    let prev_is_pad = INPUT_IS_GAMEPAD.load(Ordering::Acquire);
    let open_is_pad = resolve_opening_gamepad_mode(
        already_init,
        prev_is_pad,
        pad_info.active,
        pad_info.connected,
        kb_active || mouse_active,
        recent_kb,
    );
    INPUT_IS_GAMEPAD.store(open_is_pad, Ordering::Release);
}

/// Handles an answer from the buttoned native alert fallback (polled via VISE `page_poll`).
/// Safe to invoke from both title threads and render/HUD threads.
fn on_alert_choice(choice: AlertChoice) {
    let now = monotonic_ms();
    // The press that answered must not select the row again.
    LAST_CLOSED_MS.store(now, Ordering::Release);
    match choice {
        AlertChoice::Cancel => {
            let _ = native_alert::try_close_off_thread(now);
        }
        AlertChoice::BackToThree => {
            LAST_OPENED_MS.store(now, Ordering::Release);
            if !native_alert::hud_can_close_alert() || !native_alert::restore_three_button_alert() {
                let _ = native_alert::try_close_off_thread(now);
            }
        }
        AlertChoice::ConfirmUnsaved => {
            // Stamp open time before transitioning so `on_tick` cannot race and close it.
            LAST_OPENED_MS.store(now, Ordering::Release);
            match select_unsaved_confirm_action(
                is_hud_drawing(),
                native_alert::hud_can_close_alert(),
            ) {
                UnsavedConfirmAction::ModalOverDimmedAlert => {
                    let over_alert = native_alert::show_backdrop_with_text();
                    if !over_alert {
                        let _ = native_alert::try_close_off_thread(now);
                    }
                    MODAL_SAVES.store(false, Ordering::Release);
                    open_panel(false, over_alert, true);
                }
                UnsavedConfirmAction::ModalOverPauseMenu => {
                    let _ = native_alert::try_close_off_thread(now);
                    MODAL_SAVES.store(false, Ordering::Release);
                    open_panel(false, false, true);
                }
                UnsavedConfirmAction::NativeTwoButtonAlert => {
                    if !native_alert::show_confirm_unsaved() {
                        let _ = native_alert::try_close_off_thread(now);
                    }
                }
            }
        }
        AlertChoice::QuitWithoutSaving => {
            if !is_hud_drawing() {
                let _ = native_alert::try_close_off_thread(now);
            }
            CLOSING_WITHOUT_PANEL.store(true, Ordering::Release);
            quit_without_saving();
        }
        AlertChoice::SaveAndQuit => {
            refresh_input_device_state();
            let keep_alert = is_hud_drawing()
                && native_alert::hud_can_close_alert()
                && native_alert::show_saving(None);
            if !keep_alert {
                let _ = native_alert::try_close_off_thread(now);
            }
            CLOSING_WITHOUT_PANEL.store(keep_alert, Ordering::Release);
            start_save_then_quit(false);
        }
    }
}

const fn should_use_unified_backdrop(hud_drawing: bool, hud_can_close_alert: bool) -> bool {
    hud_drawing && hud_can_close_alert
}

unsafe extern "C" fn on_pause_select(_user: *mut c_void, _entry: ViseHandle) -> i32 {
    native_alert::drain_pending_close_on_title_thread();
    if should_ignore_pause_select(
        QUITTING.load(Ordering::Acquire),
        MODAL_OPEN.load(Ordering::Acquire) || native_alert::is_open(),
        MODAL_VISIBLE.load(Ordering::Acquire),
        LAST_CLOSED_MS.load(Ordering::Acquire),
        monotonic_ms(),
    ) {
        return 1;
    }
    if HOST_ABI_MINOR.load(Ordering::Acquire) < 9 && !is_gameplay_paused() {
        return 0;
    }
    if SAVE_FLOW_ACTIVE.load(Ordering::Acquire) {
        let flow = SAVE_FLOW.lock().unwrap_or_else(PoisonError::into_inner);
        if flow.is_busy() {
            return 1;
        }
    }
    config::reload_if_changed();
    let (skip_confirmation, saves) = config::modal_open_flags();
    let (native, background, random_background) = config::native_alert_flags();
    let background = if native && random_background {
        config::random_alert_background()
    } else {
        background
    };
    CLOSING_WITHOUT_PANEL.store(false, Ordering::Release);
    MODAL_SAVES.store(saves, Ordering::Release);
    *SAVE_FAILED.lock().unwrap_or_else(PoisonError::into_inner) = None;
    SAVE_FAILED_VISIBLE.store(false, Ordering::Release);
    let save_failed_before = SAVE_FAILED_ONCE.swap(false, Ordering::AcqRel);
    match select_pause_action(
        is_hud_drawing(),
        skip_confirmation,
        saves,
        save_failed_before,
    ) {
        PauseSelectAction::SaveAndQuit => {
            refresh_input_device_state();
            if native
                && is_hud_drawing()
                && native_alert::hud_can_close_alert()
                && native_alert::show_saving(Some(background))
            {
                CLOSING_WITHOUT_PANEL.store(true, Ordering::Release);
            }
            start_save_then_quit(false);
            return 1;
        }
        PauseSelectAction::QuitWithoutSaving => {
            quit_without_saving();
            return 1;
        }
        PauseSelectAction::ShowModal => {}
    }

    if native {
        refresh_input_device_state();
        // Stamp open time before publishing `ALERT` so `on_tick` cannot race and auto-close it.
        LAST_OPENED_MS.store(monotonic_ms(), Ordering::Release);
        if should_use_unified_backdrop(is_hud_drawing(), native_alert::hud_can_close_alert()) {
            let over_alert = native_alert::show_backdrop_only(saves, background);
            open_panel(saves, over_alert, false);
            return 1;
        }
        if native_alert::show(saves, background) {
            return 1;
        }
    }

    open_panel(saves, false, false);
    1
}

unsafe extern "C" fn on_pause_command(
    _user: *mut c_void,
    _entry: ViseHandle,
    _cmd: *const VisePauseCommand,
) -> i32 {
    native_alert::drain_pending_close_on_title_thread();
    // Swallow Pause Menu commands while the modal is visible, and also during the brief
    // post-confirm window of "Save and quit" so the confirming A/Enter press cannot leak
    // into a Pause Menu submenu before we release the page and send Esc.
    i32::from(
        MODAL_VISIBLE.load(Ordering::Acquire)
            && (!is_saving_panel() || SAVE_PENDING_RELEASE_MS.load(Ordering::Acquire) != 0),
    )
}

unsafe extern "C" fn on_key(_user: *mut c_void, vk_code: u32, down: i32, modifiers: u32) {
    if down != 0 && (modifiers & (VISE_KEY_MOD_REPEAT | VISE_KEY_MOD_CTRL | VISE_KEY_MOD_ALT)) == 0
    {
        LAST_KB_INPUT_MS.store(monotonic_ms(), Ordering::Release);
    }
    if !should_handle_key_event(down, modifiers, MODAL_OPEN.load(Ordering::Acquire)) {
        return;
    }
    if INPUT_IS_GAMEPAD.swap(false, Ordering::AcqRel) {
        log::line_nonblocking(&format!(
            "NativeQuit: modal input switched to keyboard via on_key (vk=0x{vk_code:02X})"
        ));
    }
    let opened_ms = LAST_OPENED_MS.load(Ordering::Acquire);
    if opened_ms != 0 && monotonic_ms().saturating_sub(opened_ms) < KEY_OPEN_DEBOUNCE_MS {
        return;
    }
    if let Some(action) = quit_modal::action_from_vk(vk_code) {
        MODAL_STATE
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .apply(action, monotonic_ms());
    }
}

fn ease_out_cubic(t: f32) -> f32 {
    let inv = 1.0 - t.clamp(0.0, 1.0);
    1.0 - inv * inv * inv
}

fn toast_alpha(elapsed_s: f32, total_s: f32) -> f32 {
    if elapsed_s < 0.0 || elapsed_s >= total_s {
        return 0.0;
    }
    let fade_in = (elapsed_s / TOAST_FADE_IN_S).clamp(0.0, 1.0);
    let fade_out = ((total_s - elapsed_s) / TOAST_FADE_OUT_S).clamp(0.0, 1.0);
    fade_in.min(fade_out)
}

fn hit(mx: f32, my: f32, x: f32, y: f32, w: f32, h: f32) -> bool {
    mx >= x && mx <= x + w && my >= y && my <= y + h
}

/// Draws a horizontal rule that fades smoothly from left to right using ABI 1.10
/// `draw_rect_gradient` when available, with a multi-slice fallback on older hosts.
unsafe fn draw_fading_rule(draw: &DrawView, rect: [f32; 4], color: [f32; 4]) {
    const SEGMENTS: usize = 24;
    let [x, y, w, h] = rect;
    let [r, g, b, max_alpha] = color;
    let sy = y.round();
    let sh = h.max(1.0).round();
    // SAFETY: `draw` is the active VISE draw context for this frame.
    if unsafe {
        try_draw_gradient(
            draw,
            x.round(),
            sy,
            w.round(),
            sh,
            r,
            g,
            b,
            max_alpha,
            r,
            g,
            b,
            0.0,
            VISE_GRADIENT_HORIZONTAL,
        )
    } {
        return;
    }
    let seg_w = w / (SEGMENTS as f32);
    for i in 0..SEGMENTS {
        let t = (i as f32 + 0.5) / (SEGMENTS as f32);
        let a = max_alpha * (1.0 - t) * (1.0 - t * 0.35);
        if a <= 0.002 {
            continue;
        }
        let sx = (x + (i as f32) * seg_w).round();
        let next_x = (x + ((i + 1) as f32) * seg_w).round();
        let sw = (next_x - sx).max(1.0);
        // SAFETY: `draw` is the active VISE draw context for this frame.
        unsafe {
            (draw.draw_rect)(draw.ctx, sx, sy, sw, sh, r, g, b, a, 0.0);
        }
    }
}

#[derive(Clone, Copy)]
struct Choice {
    button: ModalButton,
    label: &'static str,
    x: f32,
    w: f32,
}

/// Width of a button, from the left of its label to the right of its icon, with its side room.
unsafe fn prompt_width(draw: &DrawView, label: &'static str, scale: f32) -> f32 {
    // SAFETY: `draw` is the active VISE draw context for this frame.
    let text = unsafe { prompt_label_width(draw, label, PROMPT_LABEL_PX * scale) };
    text + (PROMPT_ICON_GAP + PROMPT_ICON_PX + PROMPT_PAD_X * 2.0) * scale
}

/// Places the buttons from left to right against the right edge of the screen, shrinking them
/// on narrow aspect ratios so the leftmost one never clips off-screen.
unsafe fn layout_choices(
    draw: &DrawView,
    geom: &ModalGeometry,
    offers_choices: bool,
) -> ([Choice; 3], usize, f32) {
    let strings = crate::lang::strings();
    let three = [
        (ModalButton::QuitWithoutSaving, strings.quit_without_saving),
        (ModalButton::Quit, strings.save_and_quit),
        (ModalButton::Cancel, strings.cancel),
    ];
    let two = [
        (ModalButton::Quit, strings.yes),
        (ModalButton::Cancel, strings.no),
    ];
    let buttons: &[(ModalButton, &'static str)] = if offers_choices { &three } else { &two };
    let count = buttons.len();
    let scale = geom.prompt_scale;
    let gaps = PROMPT_GAP * count.saturating_sub(1) as f32;
    // SAFETY: `draw` is the active VISE draw context for this frame.
    let total = buttons
        .iter()
        .map(|&(_, label)| unsafe { prompt_width(draw, label, scale) })
        .sum::<f32>()
        + gaps * scale;
    let avail_w = geom.vw - PROMPT_MARGIN_X * 2.0 * scale;
    let fit = if total > avail_w && total > 1.0 {
        (avail_w / total).clamp(0.55, 1.0)
    } else {
        1.0
    };
    let ps = scale * fit;
    let mut end = geom.vw - (PROMPT_MARGIN_X - PROMPT_PAD_X) * scale;
    let mut placed = [Choice {
        button: ModalButton::Cancel,
        label: "",
        x: 0.0,
        w: 0.0,
    }; 3];
    for (idx, &(button, label)) in buttons.iter().enumerate().rev() {
        // SAFETY: `draw` is the active VISE draw context for this frame.
        let w = unsafe { prompt_width(draw, label, ps) };
        let x = end - w;
        end = x - PROMPT_GAP * ps;
        placed[idx] = Choice {
            button,
            label,
            x,
            w,
        };
    }
    (placed, count, ps)
}

/// The weight VISE's own font uses for one of our text weights.
fn host_weight(weight: i32) -> i32 {
    if crate::cjk_text::is_game_style(weight) {
        VISE_FONT_BOLD
    } else {
        weight
    }
}

unsafe fn fit_text_px(
    draw: &DrawView,
    text: &str,
    target_px: f32,
    min_px: f32,
    max_w: f32,
    weight: i32,
) -> f32 {
    if text.is_empty() || max_w <= 1.0 {
        return target_px;
    }
    let is_cjk_canvas = crate::cjk_text::uses_canvas(text, weight)
        && has_abi_110_canvas(draw)
        && crate::cjk_text::canvas_available(draw.ctx, monotonic_ms());
    let effective_max_w = if is_cjk_canvas {
        max_w.min((crate::cjk_text::MAX_CANVAS_DIM - 4) as f32)
    } else {
        max_w
    };
    let w = if is_cjk_canvas {
        crate::cjk_text::measure_text(text, target_px, weight).0
    } else {
        let (mut mw, mut mh) = (0.0f32, 0.0f32);
        // SAFETY: `draw` is the active VISE draw context and `mw`/`mh` are valid stack outputs.
        unsafe {
            match draw.measure_text_px {
                Some(f) => f(
                    draw.ctx,
                    view_of(text),
                    target_px.round(),
                    host_weight(weight),
                    &raw mut mw,
                    &raw mut mh,
                ),
                None => (draw.measure_text)(
                    draw.ctx,
                    view_of(text),
                    target_px / 16.0,
                    &raw mut mw,
                    &raw mut mh,
                ),
            }
        }
        mw
    };
    if w > effective_max_w {
        (target_px * (effective_max_w / w)).max(min_px)
    } else {
        target_px
    }
}

unsafe fn prompt_label_width(draw: &DrawView, label: &'static str, size_px: f32) -> f32 {
    if has_abi_110_canvas(draw) && crate::cjk_text::canvas_available(draw.ctx, monotonic_ms()) {
        return crate::cjk_text::measure_text(label, size_px, crate::cjk_text::STYLE_PROMPT).0;
    }
    let (mut w, mut h) = (0.0f32, 0.0f32);
    // SAFETY: `draw` is the active VISE draw context and `w`/`h` are valid stack outputs.
    unsafe {
        match draw.measure_text_px {
            Some(f) => f(
                draw.ctx,
                static_view(label),
                size_px.round(),
                VISE_FONT_BOLD,
                &raw mut w,
                &raw mut h,
            ),
            None => (draw.measure_text)(
                draw.ctx,
                static_view(label),
                size_px / 16.0,
                &raw mut w,
                &raw mut h,
            ),
        }
    }
    w
}

// The bottom-right buttons, in 1080p pixels, measured on the game's own save screen.
/// Font size giving 18 px capitals.
const PROMPT_LABEL_PX: f32 = 18.0 / crate::cjk_text::CAP_SHARE;
/// Size of an icon mask; the disc inside is one pixel smaller on each side, 27 px wide.
const PROMPT_ICON_PX: f32 = 28.2;
const PROMPT_ICON_GAP: f32 = 11.5;
/// Room on each side of a button inside its clickable area.
const PROMPT_PAD_X: f32 = 8.0;
const PROMPT_GAP: f32 = 4.5;
const PROMPT_H: f32 = 38.0;
/// Distance from the right edge of the screen to the last button.
const PROMPT_MARGIN_X: f32 = 40.0;
/// Distance from the bottom of the screen to the middle of the buttons.
const PROMPT_MIDDLE_Y: f32 = 43.0;
/// The game's own light grey, and the brighter one of a pointed-at button.
const PROMPT_SHADE: f32 = 0.88;
const PROMPT_SHADE_HOVER: f32 = 1.0;

#[expect(
    clippy::too_many_arguments,
    reason = "draws a fallback keycap/button badge using modal prompt geometry"
)]
unsafe fn draw_modal_prompt_fallback_badge(
    draw: &DrawView,
    rx: f32,
    ry: f32,
    rw: f32,
    rh: f32,
    fallback_key: &'static str,
    is_circle: bool,
    scale: f32,
    alpha: f32,
) {
    let cap_h = (28.0 * scale).round();
    let cap_w = if is_circle {
        cap_h
    } else {
        (42.0 * scale).round()
    };
    // The wide key keeps clear of the label, which ends where the icon's room begins.
    let side = if is_circle { 6.0 } else { 2.0 };
    let cap_x = (rx + rw - cap_w - side * scale).round();
    let cap_y = (ry + (rh - cap_h) * 0.5).round();
    let radius = if is_circle { cap_h * 0.5 } else { 5.0 * scale };
    // SAFETY: `draw` is the active VISE draw context for this frame.
    unsafe {
        if is_circle {
            (draw.draw_rect)(
                draw.ctx,
                cap_x,
                cap_y,
                cap_w,
                cap_h,
                0.98,
                0.97,
                1.0,
                0.96 * alpha,
                radius,
            );
        } else {
            (draw.draw_rect_outline)(
                draw.ctx,
                cap_x,
                cap_y,
                cap_w,
                cap_h,
                0.96,
                0.95,
                0.99,
                0.85 * alpha,
                radius,
                (1.5 * scale).max(1.0),
            );
        }
        let (kr, kg, kb) = if is_circle {
            (0.10, 0.08, 0.14)
        } else {
            (0.96, 0.96, 0.99)
        };
        let ksz = (if is_circle { 15.0 } else { 13.0 }) * scale;
        draw_crisp_text(
            draw,
            static_view(fallback_key),
            crate::cjk_text::TextPaint {
                x: cap_x + cap_w * 0.5,
                y: cap_y + (cap_h - ksz) * 0.5 - 0.5 * scale,
                size_px: ksz,
                weight: VISE_FONT_BOLD,
                rgba: [kr, kg, kb, alpha],
                align: VISE_TEXT_ALIGN_CENTER,
            },
        );
    }
}

/// Draws a native bottom-sheet confirmation prompt (`LABEL [ICON]`) using real embedded
/// Kenney/@thyaguster button icons (falling back to a crisp badge on VISE < ABI 1.10).
#[expect(
    clippy::too_many_arguments,
    reason = "draws a modal action prompt with explicit box geometry, icon, and highlight state"
)]
unsafe fn draw_modal_prompt(
    draw: &DrawView,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    label: &'static str,
    icon: Option<IconId>,
    fallback_key: &'static str,
    is_circle: bool,
    hovered: bool,
    scale: f32,
    alpha: f32,
) {
    let rx = x.round();
    let ry = y.round();
    let rw = w.round();
    let rh = h.round();
    let icon_sz = PROMPT_ICON_PX * scale;
    let icon_x = rx + rw - icon_sz - PROMPT_PAD_X * scale;
    let icon_y = ry + (rh - icon_sz) * 0.5;
    let label_x = icon_x - PROMPT_ICON_GAP * scale;
    let shade = if hovered {
        PROMPT_SHADE_HOVER
    } else {
        PROMPT_SHADE
    };

    // SAFETY: `draw` is the active VISE draw context for this frame.
    unsafe {
        if hovered {
            (draw.draw_rect)(
                draw.ctx,
                rx,
                ry,
                rw,
                rh,
                1.0,
                1.0,
                1.0,
                0.12 * alpha,
                4.0 * scale,
            );
        }
        draw_crisp_text(
            draw,
            static_view(label),
            crate::cjk_text::TextPaint {
                x: label_x,
                y: ry + rh * 0.5,
                size_px: PROMPT_LABEL_PX * scale,
                weight: crate::cjk_text::STYLE_PROMPT,
                rgba: [shade, shade, shade, alpha],
                align: VISE_TEXT_ALIGN_RIGHT,
            },
        );
        let Some(icon) = icon else {
            return;
        };
        if !try_draw_icon(
            draw,
            icon,
            icon_x,
            icon_y,
            icon_sz,
            [shade, shade, shade, alpha],
        ) {
            draw_modal_prompt_fallback_badge(
                draw,
                rx,
                ry,
                rw,
                rh,
                fallback_key,
                is_circle,
                scale,
                alpha,
            );
        }
    }
}

struct ModalGeometry {
    vw: f32,
    vh: f32,
    scale: f32,
    base_panel_y: f32,
    panel_h: f32,
    margin_x: f32,
    content_max_w: f32,
    opt_h: f32,
    opt_y: f32,
    prompt_scale: f32,
    prompt_y: f32,
    prompt_h: f32,
}

impl ModalGeometry {
    fn from_viewport(vw: f32, vh: f32) -> Self {
        let scale = (vh / 1080.0).min(vw / 1920.0).clamp(0.55, 1.65);
        let base_panel_y = (vh * (757.0 / 1080.0)).round();
        let panel_h = vh - base_panel_y;
        let margin_x = 67.0 * scale;
        let content_max_w = (vw - margin_x * 2.0).max(160.0);
        let opt_h = 48.0 * scale;
        let opt_y = vh - 76.0 * scale;
        // The game keeps scaling its buttons above 1080p, so these follow without a ceiling.
        let prompt_scale = (vh / 1080.0).min(vw / 1920.0).max(0.55);
        let prompt_h = PROMPT_H * prompt_scale;
        let prompt_y = vh - PROMPT_MIDDLE_Y * prompt_scale - prompt_h * 0.5;
        Self {
            vw,
            vh,
            scale,
            base_panel_y,
            panel_h,
            margin_x,
            content_max_w,
            opt_h,
            opt_y,
            prompt_scale,
            prompt_y,
            prompt_h,
        }
    }
}

struct ModalFrameInteraction {
    selected: ModalButton,
    hover_yes: bool,
    hover_no: bool,
    hover_cancel: bool,
}

impl ModalFrameInteraction {
    const fn default_cancel() -> Self {
        Self {
            selected: ModalButton::Cancel,
            hover_yes: false,
            hover_no: false,
            hover_cancel: false,
        }
    }
}

fn reset_pollers_on_transition() {
    LAST_OPENED_MS.store(monotonic_ms(), Ordering::Release);
    let _ = KEY_POLLER
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .reset_on_open();
    let _ = PAD_POLLER
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .reset_on_open();
    MOUSE_TRACKER
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .reset_on_open();
}

fn apply_modal_outcome(
    st: &mut QuitModalState,
    outcome: ModalOutcome,
    out: &mut ModalFrameInteraction,
    trigger_quit: &mut bool,
    trigger_close: &mut bool,
) {
    match outcome {
        ModalOutcome::None => {}
        ModalOutcome::Close => {
            if MODAL_OVER_NATIVE_ALERT.load(Ordering::Acquire)
                && MODAL_CONFIRMING_UNSAVED.load(Ordering::Acquire)
            {
                MODAL_CONFIRMING_UNSAVED.store(false, Ordering::Release);
                MODAL_SAVES.store(true, Ordering::Release);
                reset_pollers_on_transition();
                st.open(true);
                out.selected = st.selected;
            } else {
                *trigger_close = true;
            }
        }
        ModalOutcome::Quit => *trigger_quit = true,
        ModalOutcome::QuitWithoutSaving => {
            if MODAL_SAVES.load(Ordering::Acquire) {
                log::line_nonblocking(
                    "NativeQuit: quit without saving chosen; opening confirmation modal",
                );
                MODAL_SAVES.store(false, Ordering::Release);
                MODAL_CONFIRMING_UNSAVED.store(true, Ordering::Release);
                reset_pollers_on_transition();
                st.open(false);
                out.selected = st.selected;
            } else {
                log::line_nonblocking("NativeQuit: quit without saving confirmed");
                *trigger_quit = true;
            }
        }
    }
}

fn trigger_save_and_quit_from_modal() {
    if MODAL_OVER_NATIVE_ALERT.load(Ordering::Acquire)
        && native_alert::hud_can_close_alert()
        && native_alert::show_saving(None)
    {
        CLOSING_WITHOUT_PANEL.store(true, Ordering::Release);
    }
    start_save_then_quit(true);
}

fn poll_modal_input(geom: &ModalGeometry, choices: &[Choice]) -> ModalFrameInteraction {
    let mut out = ModalFrameInteraction::default_cancel();
    let pad_actions = PAD_POLLER
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .poll();
    let key_actions = KEY_POLLER
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .poll();
    let mouse = MOUSE_TRACKER
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .poll(geom.vw, geom.vh);

    if !pad_actions.is_empty() && !INPUT_IS_GAMEPAD.swap(true, Ordering::AcqRel) {
        log::line_nonblocking(&format!(
            "NativeQuit: modal input switched to gamepad via pad_poll (kind={:?})",
            quit_modal::last_gamepad_kind()
        ));
    }
    if !key_actions.is_empty() && INPUT_IS_GAMEPAD.swap(false, Ordering::AcqRel) {
        log::line_nonblocking("NativeQuit: modal input switched to keyboard via key_poll");
    }

    let mut trigger_quit = false;
    let mut trigger_close = false;
    {
        let mut st = MODAL_STATE.lock().unwrap_or_else(PoisonError::into_inner);
        let now = monotonic_ms();
        for act in pad_actions.into_iter().chain(key_actions) {
            st.apply(act, now);
        }
        if let Some(m) = mouse {
            let opened_ms = LAST_OPENED_MS.load(Ordering::Acquire);
            let past_open_debounce =
                opened_ms == 0 || now.saturating_sub(opened_ms) >= KEY_OPEN_DEBOUNCE_MS;
            let clicked = m.clicked && past_open_debounce;
            if (clicked || (m.moved && past_open_debounce))
                && INPUT_IS_GAMEPAD.swap(false, Ordering::AcqRel)
            {
                log::line_nonblocking(&format!(
                    "NativeQuit: modal input switched to keyboard via mouse (clicked={} moved={})",
                    clicked, m.moved
                ));
            }
            let above_sheet = m.y < geom.base_panel_y;
            let hovered = choices
                .iter()
                .find(|c| hit(m.x, m.y, c.x, geom.prompt_y, c.w, geom.prompt_h))
                .map(|c| c.button);
            if st.choices {
                out.hover_cancel = hovered == Some(ModalButton::Cancel);
                match hovered {
                    Some(button) if clicked => st.choose(button),
                    Some(button) if m.moved && button != ModalButton::Cancel => {
                        st.selected = button;
                    }
                    None if clicked && above_sheet => st.choose(ModalButton::Cancel),
                    _ => {}
                }
            } else {
                out.hover_yes = hovered == Some(ModalButton::Quit);
                out.hover_no = hovered == Some(ModalButton::Cancel);
                if clicked {
                    if out.hover_yes {
                        st.choose(ModalButton::Quit);
                    } else if out.hover_no || above_sheet {
                        st.choose(ModalButton::Cancel);
                    }
                }
            }
        }
        out.selected = st.selected;
        let outcome = st.take_outcome();
        apply_modal_outcome(
            &mut st,
            outcome,
            &mut out,
            &mut trigger_quit,
            &mut trigger_close,
        );
    }

    if trigger_quit && MODAL_SAVES.load(Ordering::Acquire) {
        trigger_save_and_quit_from_modal();
    } else if trigger_quit {
        QUITTING.store(true, Ordering::Release);
        set_closing_event(true);
        MODAL_OPEN.store(false, Ordering::Release);
        *MODAL_ANIM.lock().unwrap_or_else(PoisonError::into_inner) = ModalAnim::Exiting {
            started: Instant::now(),
            selected: out.selected,
        };
        quit_modal::request_clean_exit();
    } else if trigger_close {
        start_modal_close(out.selected);
    }
    out
}

struct ModalAnimFrame {
    alpha: f32,
    slide_y: f32,
    render_selected: ModalButton,
    saving_elapsed: Option<f32>,
    exiting_elapsed: Option<f32>,
}

fn advance_modal_anim(scale: f32, selected: ModalButton) -> Option<ModalAnimFrame> {
    let mut anim = MODAL_ANIM.lock().unwrap_or_else(PoisonError::into_inner);
    match *anim {
        ModalAnim::Hidden => {
            MODAL_VISIBLE.store(false, Ordering::Release);
            None
        }
        ModalAnim::FadingIn(started) => {
            let p = modal_fade_in_progress(started.elapsed().as_secs_f32());
            Some(ModalAnimFrame {
                alpha: p,
                slide_y: (1.0 - p) * 26.0 * scale,
                render_selected: selected,
                saving_elapsed: None,
                exiting_elapsed: None,
            })
        }
        ModalAnim::FadingOut {
            started,
            selected: snap,
        } => {
            let t = started.elapsed().as_secs_f32() / MODAL_FADE_OUT_S;
            if t >= 1.0 {
                *anim = ModalAnim::Hidden;
                let restore_alert = MODAL_RESTORE_ALERT_ON_CLOSE.swap(false, Ordering::AcqRel);
                MODAL_VISIBLE.store(false, Ordering::Release);
                MODAL_OVER_NATIVE_ALERT.store(false, Ordering::Release);
                MODAL_CONFIRMING_UNSAVED.store(false, Ordering::Release);
                drop(anim);
                if !QUITTING.load(Ordering::Acquire) {
                    if restore_alert {
                        LAST_OPENED_MS.store(monotonic_ms(), Ordering::Release);
                        if native_alert::hud_can_close_alert()
                            && native_alert::restore_three_button_alert()
                        {
                            release_pause_page_to_host(false);
                        } else {
                            let _ = native_alert::try_close_off_thread(monotonic_ms());
                            release_pause_page_to_host(true);
                        }
                    } else {
                        let _ = native_alert::try_close_off_thread(monotonic_ms());
                        release_pause_page_to_host(true);
                    }
                }
                return None;
            }
            let p = 1.0 - ease_out_cubic(t);
            Some(ModalAnimFrame {
                alpha: p,
                slide_y: (1.0 - p) * 20.0 * scale,
                render_selected: snap,
                saving_elapsed: None,
                exiting_elapsed: None,
            })
        }
        ModalAnim::Saving(started) => Some(ModalAnimFrame {
            alpha: 1.0,
            slide_y: 0.0,
            render_selected: ModalButton::Quit,
            saving_elapsed: Some(started.elapsed().as_secs_f32()),
            exiting_elapsed: None,
        }),
        ModalAnim::Exiting {
            started,
            selected: snap,
        } => Some(ModalAnimFrame {
            alpha: 1.0,
            slide_y: 0.0,
            render_selected: snap,
            saving_elapsed: None,
            exiting_elapsed: Some(started.elapsed().as_secs_f32()),
        }),
    }
}

#[expect(
    clippy::too_many_arguments,
    reason = "draws modal bottom-right choice prompts and yes/no fallback buttons"
)]
unsafe fn render_modal_prompts(
    draw: &DrawView,
    geom: &ModalGeometry,
    choices: &[Choice],
    choice_scale: f32,
    offers_choices: bool,
    frame: &ModalAnimFrame,
    inter: &ModalFrameInteraction,
    draw_opt_y: f32,
    prompts_alpha: f32,
) {
    if prompts_alpha <= 0.0 {
        return;
    }
    let is_pad = INPUT_IS_GAMEPAD.load(Ordering::Acquire);
    let pad_kind = quit_modal::last_gamepad_kind();
    let (yes_icon, yes_key, no_icon, no_key) = prompt_icons_for_device(is_pad, pad_kind);
    let (alt_icon, alt_key) = match pad_kind {
        quit_modal::GamepadKind::PlayStation => (IconId::PsSquare, "Square"),
        quit_modal::GamepadKind::Nintendo => (IconId::SwitchY, "Y"),
        quit_modal::GamepadKind::Xbox => (IconId::XboxX, "X"),
    };
    // SAFETY: `draw` is the active VISE draw context for this frame.
    unsafe {
        for c in choices {
            let focused = offers_choices
                && !is_pad
                && c.button == frame.render_selected
                && c.button != ModalButton::Cancel;
            if focused {
                (draw.draw_rect)(
                    draw.ctx,
                    c.x.round(),
                    (draw_opt_y + geom.prompt_h).round(),
                    c.w.round(),
                    (3.0 * geom.prompt_scale).round(),
                    0.94,
                    0.43,
                    0.63,
                    prompts_alpha,
                    0.0,
                );
            }
            let (icon, key) = if c.button == ModalButton::Cancel {
                (Some(no_icon), no_key)
            } else if is_pad {
                // On controller, every option shows its direct shortcut glyph (A/B/X) at once.
                match c.button {
                    ModalButton::Quit => (Some(yes_icon), yes_key),
                    ModalButton::QuitWithoutSaving => (Some(alt_icon), alt_key),
                    ModalButton::Cancel => (Some(no_icon), no_key),
                }
            } else if focused || !offers_choices {
                (Some(yes_icon), yes_key)
            } else {
                (None, "")
            };
            let highlight = focused
                || match c.button {
                    ModalButton::Cancel => inter.hover_cancel || inter.hover_no,
                    ModalButton::Quit => inter.hover_yes,
                    ModalButton::QuitWithoutSaving => false,
                };
            draw_modal_prompt(
                draw,
                c.x,
                draw_opt_y,
                c.w,
                geom.prompt_h,
                c.label,
                icon,
                key,
                is_pad,
                highlight,
                choice_scale,
                prompts_alpha,
            );
        }
    }
}

unsafe fn render_modal_closing_overlay(
    draw: &DrawView,
    geom: &ModalGeometry,
    showing_saving: bool,
    exiting: bool,
    busy_t: f32,
) {
    // SAFETY: `draw` is the active VISE draw context for this frame.
    unsafe {
        if showing_saving {
            let size = BUSY_RING_SIZE * geom.scale;
            let ring_x = geom.vw - geom.margin_x - size;
            let ring_y = geom.opt_y + (geom.opt_h - size) * 0.5;
            let now_ms = monotonic_ms();
            let drew_canvas = canvas_api(draw)
                .is_some_and(|api| busy_ring::draw(api, ring_x, ring_y, size, now_ms, busy_t));
            if !drew_canvas {
                busy_ring::draw_fallback(
                    draw.ctx,
                    draw.draw_rect,
                    (ring_x, ring_y, size),
                    now_ms,
                    busy_t,
                );
            }
        } else if exiting {
            (draw.draw_rect)(
                draw.ctx, 0.0, 0.0, geom.vw, geom.vh, 0.0, 0.0, 0.0, busy_t, 0.0,
            );
        }
    }
}

#[expect(
    clippy::too_many_arguments,
    reason = "draws modal backdrop scrim, slate sheet, rule, and title/body typography"
)]
unsafe fn render_modal_backdrop_and_copy(
    draw: &DrawView,
    geom: &ModalGeometry,
    panel_y: f32,
    scrim_alpha: f32,
    busy_t: f32,
    alpha: f32,
    title: &'static str,
    body: &'static str,
) {
    // SAFETY: `draw` is the active VISE draw context for this frame.
    unsafe {
        if panel_y > 0.0 {
            (draw.draw_rect)(
                draw.ctx,
                0.0,
                0.0,
                geom.vw,
                panel_y,
                0.03,
                0.03,
                0.06,
                scrim_alpha,
                0.0,
            );
        }
        (draw.draw_rect)(
            draw.ctx,
            0.0,
            panel_y,
            geom.vw,
            (geom.panel_h + 32.0 * geom.scale).round(),
            0.122,
            0.122,
            0.176,
            (0.98 + 0.02 * busy_t) * alpha,
            0.0,
        );
        (draw.draw_rect)(
            draw.ctx, 0.0, panel_y, geom.vw, 1.0, 0.306, 0.275, 0.376, alpha, 0.0,
        );
        let target_title_px = 48.0 * geom.scale;
        let title_px = fit_text_px(
            draw,
            title,
            target_title_px,
            (22.0 * geom.scale).max(14.0),
            geom.content_max_w,
            crate::cjk_text::STYLE_TITLE,
        );
        let title_y = panel_y + 36.0 * geom.scale + target_title_px * 0.5;
        draw_crisp_text(
            draw,
            static_view(title),
            crate::cjk_text::TextPaint {
                x: geom.margin_x,
                y: title_y,
                size_px: title_px,
                weight: crate::cjk_text::STYLE_TITLE,
                rgba: [0.97, 0.97, 0.99, alpha],
                align: VISE_TEXT_ALIGN_LEFT,
            },
        );
        let rule_w = (680.0 * geom.scale).min(geom.vw - geom.margin_x * 2.0);
        draw_fading_rule(
            draw,
            [
                geom.margin_x,
                panel_y + 104.0 * geom.scale,
                rule_w,
                2.0 * geom.scale,
            ],
            [0.94, 0.43, 0.63, 0.85 * alpha],
        );
        let body_px = fit_text_px(
            draw,
            body,
            24.0 * geom.scale,
            (15.0 * geom.scale).max(11.0),
            geom.content_max_w,
            VISE_FONT_REGULAR,
        );
        draw_crisp_text(
            draw,
            static_view(body),
            crate::cjk_text::TextPaint {
                x: geom.margin_x,
                y: panel_y + 132.0 * geom.scale,
                size_px: body_px,
                weight: VISE_FONT_REGULAR,
                rgba: [0.86, 0.86, 0.91, 0.96 * alpha],
                align: VISE_TEXT_ALIGN_LEFT,
            },
        );
    }
}

#[expect(
    clippy::too_many_arguments,
    reason = "renders modal sheet backdrop, typography, prompts, and busy ring from precomputed frame state"
)]
unsafe fn render_modal_sheet(
    draw: &DrawView,
    geom: &ModalGeometry,
    choices: &[Choice],
    choice_scale: f32,
    offers_choices: bool,
    frame: &ModalAnimFrame,
    inter: &ModalFrameInteraction,
    saves: bool,
) {
    let strings = crate::lang::strings();
    let closing_elapsed = frame.saving_elapsed.or(frame.exiting_elapsed);
    let after_save = frame.exiting_elapsed.is_some() && saves;
    let busy_t = match closing_elapsed {
        Some(_) if after_save => 1.0,
        Some(elapsed) => ease_out_cubic(elapsed / CLOSING_FADE_S),
        None => 0.0,
    };
    let prompts_alpha = frame.alpha * (1.0 - busy_t);
    let panel_y = (geom.base_panel_y + frame.slide_y).round();
    let draw_opt_y = geom.prompt_y + frame.slide_y;
    let over_native = MODAL_OVER_NATIVE_ALERT.load(Ordering::Acquire);
    let confirming_unsaved = MODAL_CONFIRMING_UNSAVED.load(Ordering::Acquire);
    let base_scrim = if over_native { 0.48 } else { 0.38 };
    let scrim_alpha = base_scrim * frame.alpha + (1.0 - base_scrim) * busy_t;
    let showing_saving = frame.saving_elapsed.is_some() || after_save;
    let buttons_only_over_alert = over_native && !confirming_unsaved;
    let title = if showing_saving {
        strings.exiting_title
    } else if confirming_unsaved {
        strings.confirm_unsaved_title
    } else {
        strings.modal_title
    };
    let body = if showing_saving {
        strings.saving
    } else if confirming_unsaved || !offers_choices {
        strings.modal_body
    } else {
        match frame.render_selected {
            ModalButton::Quit | ModalButton::Cancel => strings.save_body,
            ModalButton::QuitWithoutSaving => strings.modal_body,
        }
    };

    // SAFETY: `draw` is the active VISE draw context for this frame.
    unsafe {
        if !buttons_only_over_alert {
            render_modal_backdrop_and_copy(
                draw,
                geom,
                panel_y,
                scrim_alpha,
                busy_t,
                frame.alpha,
                title,
                body,
            );
        }
        render_modal_prompts(
            draw,
            geom,
            choices,
            choice_scale,
            offers_choices,
            frame,
            inter,
            if buttons_only_over_alert {
                geom.prompt_y
            } else {
                draw_opt_y
            },
            prompts_alpha,
        );
        render_modal_closing_overlay(
            draw,
            geom,
            showing_saving,
            frame.exiting_elapsed.is_some(),
            busy_t,
        );
    }
}

/// The way out after the game's own alert: the ring over the alert while the game saves, or a
/// fade to black.
unsafe fn render_closing_without_panel(
    draw: &DrawView,
    geom: &ModalGeometry,
    frame: &ModalAnimFrame,
    saves: bool,
) {
    let after_save = frame.exiting_elapsed.is_some() && saves;
    let saving = frame.saving_elapsed.is_some() || after_save;
    let busy_t = match frame.saving_elapsed.or(frame.exiting_elapsed) {
        Some(_) if after_save => 1.0,
        Some(elapsed) => ease_out_cubic(elapsed / CLOSING_FADE_S),
        None => return,
    };
    // SAFETY: `draw` is the active VISE draw context for this frame.
    unsafe {
        if saving && !native_alert::is_open() {
            // The alert had to give way: keep the running game out of sight.
            (draw.draw_rect)(
                draw.ctx, 0.0, 0.0, geom.vw, geom.vh, 0.0, 0.0, 0.0, 1.0, 0.0,
            );
        }
        render_modal_closing_overlay(draw, geom, saving, !saving, busy_t);
    }
}

unsafe fn draw_and_update_modal(draw: &DrawView) {
    if !MODAL_VISIBLE.load(Ordering::Acquire) {
        // SAFETY: modal is hidden; free any leftover busy-ring canvas immediately.
        unsafe { busy_ring::release(draw.ctx, draw.destroy_canvas) };
        return;
    }
    let vw = draw.viewport_width;
    let vh = draw.viewport_height;
    if vw < 320.0 || vh < 240.0 {
        return;
    }
    let geom = ModalGeometry::from_viewport(vw, vh);
    let offers_choices = MODAL_STATE
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .choices;
    // SAFETY: `draw` is the active VISE draw context for this frame.
    let (mut choices_buf, mut choice_count, mut choice_scale) =
        unsafe { layout_choices(draw, &geom, offers_choices) };
    let inter = if MODAL_OPEN.load(Ordering::Acquire) {
        poll_modal_input(&geom, &choices_buf[..choice_count])
    } else {
        ModalFrameInteraction::default_cancel()
    };
    let offered_choices = offers_choices;
    let offers_choices = MODAL_STATE
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .choices;
    if offers_choices != offered_choices {
        // The input just moved between the three choices and the yes/no question.
        // SAFETY: `draw` is the active VISE draw context for this frame.
        (choices_buf, choice_count, choice_scale) =
            unsafe { layout_choices(draw, &geom, offers_choices) };
    }
    let choices = &choices_buf[..choice_count];
    let Some(frame) = advance_modal_anim(geom.scale, inter.selected) else {
        // Modal just finished closing: release button icon, busy ring, and CJK canvases back to
        // VISE's process-wide 16-canvas pool so sibling mods and VISE Settings never starve.
        // SAFETY: `draw` is the active VISE draw context for this frame.
        unsafe {
            button_icons::release_all(draw.ctx, draw.destroy_canvas);
            busy_ring::release(draw.ctx, draw.destroy_canvas);
            crate::cjk_text::release_all(draw.ctx, draw.destroy_canvas);
        }
        return;
    };
    let saves = MODAL_SAVES.load(Ordering::Acquire);
    if CLOSING_WITHOUT_PANEL.load(Ordering::Acquire) {
        // SAFETY: `draw` is the active VISE draw context for this frame.
        unsafe { render_closing_without_panel(draw, &geom, &frame, saves) };
        return;
    }
    // SAFETY: `draw` is the active VISE draw context for this frame.
    unsafe {
        render_modal_sheet(
            draw,
            &geom,
            choices,
            choice_scale,
            offers_choices,
            &frame,
            &inter,
            saves,
        );
    }
}

/// Tells the player that the save was refused and how to leave anyway. Same look as the
/// confirmation panel, without taking any input: the game is running again.
unsafe fn draw_save_failed_notice(draw: &DrawView) {
    if !SAVE_FAILED_VISIBLE.load(Ordering::Acquire) {
        return;
    }
    let (elapsed, expired) = {
        let mut guard = SAVE_FAILED.lock().unwrap_or_else(PoisonError::into_inner);
        let Some(started) = *guard else {
            SAVE_FAILED_VISIBLE.store(false, Ordering::Release);
            return;
        };
        let elapsed = started.elapsed().as_secs_f32();
        if elapsed >= SAVE_FAILED_NOTICE_S {
            *guard = None;
            SAVE_FAILED_VISIBLE.store(false, Ordering::Release);
            (elapsed, true)
        } else {
            (elapsed, false)
        }
    };
    if expired {
        if !MODAL_VISIBLE.load(Ordering::Acquire) {
            // SAFETY: notice expired while modal is closed; release its CJK canvases back to VISE.
            unsafe { crate::cjk_text::release_all(draw.ctx, draw.destroy_canvas) };
        }
        return;
    }
    let vw = draw.viewport_width;
    let vh = draw.viewport_height;
    if vw < 320.0 || vh < 240.0 {
        return;
    }
    let scale = (vh / 1080.0).min(vw / 1920.0).clamp(0.55, 1.65);
    let alpha = ease_out_cubic(elapsed / MODAL_FADE_IN_S)
        * ease_out_cubic((SAVE_FAILED_NOTICE_S - elapsed) / MODAL_FADE_IN_S);
    let margin_x = 67.0 * scale;
    let max_body_w = (vw - margin_x * 2.0).max(160.0);
    let h = (132.0 * scale).round();
    let y = (vh - h + (1.0 - alpha) * 26.0 * scale).round();
    let strings = crate::lang::strings();
    // SAFETY: `draw` is the active VISE draw context for this frame.
    unsafe {
        (draw.draw_rect)(
            draw.ctx,
            0.0,
            y,
            vw,
            h + 32.0 * scale,
            0.122,
            0.122,
            0.176,
            0.98 * alpha,
            0.0,
        );
        (draw.draw_rect)(draw.ctx, 0.0, y, vw, 1.0, 0.306, 0.275, 0.376, alpha, 0.0);
        draw_crisp_text(
            draw,
            static_view(strings.save_failed_title),
            crate::cjk_text::TextPaint {
                x: margin_x,
                y: y + 22.0 * scale,
                size_px: 30.0 * scale,
                weight: VISE_FONT_BOLD,
                rgba: [0.97, 0.97, 0.99, alpha],
                align: VISE_TEXT_ALIGN_LEFT,
            },
        );
        draw_fading_rule(
            draw,
            [
                margin_x,
                y + 66.0 * scale,
                (680.0 * scale).min(vw - margin_x * 2.0),
                2.0 * scale,
            ],
            [0.94, 0.43, 0.63, 0.85 * alpha],
        );
        let body_px = fit_text_px(
            draw,
            strings.save_failed_body,
            22.0 * scale,
            (14.0 * scale).max(11.0),
            max_body_w,
            VISE_FONT_REGULAR,
        );
        draw_crisp_text(
            draw,
            static_view(strings.save_failed_body),
            crate::cjk_text::TextPaint {
                x: margin_x,
                y: y + 84.0 * scale,
                size_px: body_px,
                weight: VISE_FONT_REGULAR,
                rgba: [0.86, 0.86, 0.91, 0.96 * alpha],
                align: VISE_TEXT_ALIGN_LEFT,
            },
        );
    }
}

struct ToastLayout {
    s: f32,
    title: String,
    timer_text: String,
    line1: String,
    line2: String,
    line3: Option<String>,
    th: f32,
    l1h: f32,
    l2h: f32,
    accent_w: f32,
    pad_x: f32,
    pad_y: f32,
    gap: f32,
    card_w: f32,
    card_h: f32,
}

unsafe fn measure_toast_text(
    d: &DrawView,
    text: &str,
    px: f32,
    font: i32,
    fallback_scale: f32,
) -> (f32, f32) {
    if crate::cjk_text::needs_canvas_text(text)
        && has_abi_110_canvas(d)
        && crate::cjk_text::canvas_available(d.ctx, monotonic_ms())
    {
        return crate::cjk_text::measure_text(text, px, font);
    }
    let (mut w, mut h) = (0.0f32, 0.0f32);
    if let Some(f) = d.measure_text_px {
        // SAFETY: `d` is the active VISE draw context and `w`/`h` are valid stack outputs.
        unsafe { f(d.ctx, view_of(text), px, font, &raw mut w, &raw mut h) };
        return (w.max(0.0), h.max(px));
    }
    // SAFETY: `d` is the active VISE draw context and `w`/`h` are valid stack outputs.
    unsafe { (d.measure_text)(d.ctx, view_of(text), fallback_scale, &raw mut w, &raw mut h) };
    (w.max(0.0) * 1.18, h.max(14.0 * fallback_scale))
}

unsafe fn compute_toast_layout(
    d: &DrawView,
    notice: &update_check::UpdateNotice,
    elapsed_s: f32,
    total_s: f32,
    vw: f32,
    vh: f32,
    cached_line3: Option<String>,
) -> ToastLayout {
    let s = (vh / 1080.0).clamp(0.75, 2.0);
    let title = notice.hint_title();
    let (line1, line2) = notice.toast_lines();
    let line3 = cached_line3;
    let remaining_s = (total_s - elapsed_s).ceil().max(1.0) as u32;
    let seconds_text = remaining_s.to_string();
    let timer_text = crate::lang::fill(
        crate::lang::strings().toast_timer,
        &[("{seconds}", seconds_text.as_str())],
    );
    // SAFETY: `d` is the active VISE draw context for this frame.
    let ((tw, th), (tmw, _), (l1w, l1h), (l2w, l2h), (l3w, l3h)) = unsafe {
        (
            measure_toast_text(d, &title, 19.5 * s, VISE_FONT_BOLD, 1.08 * s),
            measure_toast_text(d, &timer_text, 14.5 * s, VISE_FONT_REGULAR, 0.84 * s),
            measure_toast_text(d, &line1, 17.0 * s, VISE_FONT_REGULAR, 0.94 * s),
            measure_toast_text(d, &line2, 15.0 * s, VISE_FONT_REGULAR, 0.84 * s),
            match line3.as_deref() {
                Some(text) => measure_toast_text(d, text, 13.5 * s, VISE_FONT_REGULAR, 0.78 * s),
                None => (0.0, 0.0),
            },
        )
    };

    let accent_w = 4.0 * s;
    let pad_x = 18.0 * s;
    let pad_y = 12.0 * s;
    let gap = 5.0 * s;
    let header_w = tw + 24.0 * s + tmw;
    let text_w = header_w.max(l1w).max(l2w).max(l3w);
    let card_w = (accent_w + pad_x * 2.0 + text_w).min(vw * 0.62);
    let extra_h = if line3.is_some() {
        gap * 0.7 + l3h
    } else {
        0.0
    };
    let card_h = pad_y * 2.0 + th + gap + l1h + gap * 0.7 + l2h + extra_h;
    ToastLayout {
        s,
        title,
        timer_text,
        line1,
        line2,
        line3,
        th,
        l1h,
        l2h,
        accent_w,
        pad_x,
        pad_y,
        gap,
        card_w,
        card_h,
    }
}

unsafe fn draw_toast_text_lines(d: &DrawView, l: &ToastLayout, x: f32, y: f32, alpha: f32) {
    let tx = x + l.accent_w + l.pad_x;
    let mut ty = y + l.pad_y;
    // SAFETY: `d` is the active VISE draw context for this frame.
    unsafe {
        draw_crisp_text(
            d,
            view_of(&l.title),
            crate::cjk_text::TextPaint {
                x: tx,
                y: ty,
                size_px: 19.5 * l.s,
                weight: VISE_FONT_BOLD,
                rgba: [0.98, 0.98, 1.0, alpha],
                align: VISE_TEXT_ALIGN_LEFT,
            },
        );
        draw_crisp_text_impl(
            d,
            view_of(&l.timer_text),
            crate::cjk_text::TextPaint {
                x: x + l.card_w - l.pad_x,
                y: ty + 2.0 * l.s,
                size_px: 14.5 * l.s,
                weight: VISE_FONT_REGULAR,
                rgba: [0.66, 0.73, 0.84, 0.90 * alpha],
                align: VISE_TEXT_ALIGN_RIGHT,
            },
            true,
        );
        ty += l.th + l.gap;
        draw_crisp_text(
            d,
            view_of(&l.line1),
            crate::cjk_text::TextPaint {
                x: tx,
                y: ty,
                size_px: 17.0 * l.s,
                weight: VISE_FONT_REGULAR,
                rgba: [0.86, 0.89, 0.94, alpha],
                align: VISE_TEXT_ALIGN_LEFT,
            },
        );
        ty += l.l1h + l.gap * 0.7;
        draw_crisp_text(
            d,
            view_of(&l.line2),
            crate::cjk_text::TextPaint {
                x: tx,
                y: ty,
                size_px: 15.0 * l.s,
                weight: VISE_FONT_REGULAR,
                rgba: [0.66, 0.73, 0.84, 0.92 * alpha],
                align: VISE_TEXT_ALIGN_LEFT,
            },
        );
        if let Some(ref text) = l.line3 {
            ty += l.l2h + l.gap * 0.7;
            draw_crisp_text(
                d,
                view_of(text),
                crate::cjk_text::TextPaint {
                    x: tx,
                    y: ty,
                    size_px: 13.5 * l.s,
                    weight: VISE_FONT_REGULAR,
                    rgba: [0.88, 0.76, 0.52, 0.88 * alpha],
                    align: VISE_TEXT_ALIGN_LEFT,
                },
            );
        }
    }
}

unsafe fn draw_toast_card(
    d: &DrawView,
    notice: &update_check::UpdateNotice,
    elapsed_s: f32,
    total_s: f32,
    state: &Mutex<Option<ToastActiveState>>,
    accent: (f32, f32, f32),
) {
    let alpha = toast_alpha(elapsed_s, total_s);
    if alpha <= 0.001 || d.viewport_width < 320.0 || d.viewport_height < 240.0 {
        return;
    }
    let cached_line3 = if matches!(notice, update_check::UpdateNotice::OutdatedVise { .. }) {
        let mut guard = state.lock().unwrap_or_else(PoisonError::into_inner);
        guard.as_mut().map(ToastActiveState::requesters_line)
    } else {
        None
    };
    // SAFETY: `d` is the active VISE draw context for this frame.
    let l = unsafe {
        compute_toast_layout(
            d,
            notice,
            elapsed_s,
            total_s,
            d.viewport_width,
            d.viewport_height,
            cached_line3,
        )
    };
    let base_y = (d.viewport_height * 0.34).max(24.0 * l.s);
    let x = 28.0 * l.s;
    let y = {
        let mut guard = state.lock().unwrap_or_else(PoisonError::into_inner);
        match guard.as_mut() {
            Some(st) => st.advance_y(l.card_h, base_y, TOAST_GAP_PX * l.s),
            None => base_y,
        }
    };
    let rounding = 8.0 * l.s;

    // SAFETY: `d` is the active VISE draw context for this frame; any pushed clip rect is popped.
    unsafe {
        (d.draw_rect)(
            d.ctx,
            x,
            y,
            l.card_w,
            l.card_h,
            0.07,
            0.08,
            0.11,
            0.88 * alpha,
            rounding,
        );
        (d.draw_rect_outline)(
            d.ctx,
            x,
            y,
            l.card_w,
            l.card_h,
            1.0,
            1.0,
            1.0,
            0.14 * alpha,
            rounding,
            1.0 * l.s,
        );
        (d.draw_rect)(
            d.ctx,
            x,
            y,
            l.accent_w,
            l.card_h,
            accent.0,
            accent.1,
            accent.2,
            0.95 * alpha,
            2.0 * l.s,
        );

        let clipped = if has_abi_110_clip(d) {
            if let (Some(push), Some(_)) = (d.push_clip_rect, d.pop_clip_rect) {
                push(
                    d.ctx,
                    (x + l.accent_w).round(),
                    y.round(),
                    (l.card_w - l.accent_w - l.pad_x * 0.5).max(1.0).round(),
                    l.card_h.round(),
                );
                true
            } else {
                false
            }
        } else {
            false
        };

        draw_toast_text_lines(d, &l, x, y, alpha);

        if clipped {
            if let Some(pop) = d.pop_clip_rect {
                pop(d.ctx);
            }
        }
    }
}

#[expect(
    clippy::too_many_arguments,
    reason = "coordinates toast slot acquisition, lifetime callbacks, and rendering per toast channel"
)]
unsafe fn tick_and_draw_toast(
    d: &DrawView,
    notice: Option<update_check::UpdateNotice>,
    state: &Mutex<Option<ToastActiveState>>,
    clear: fn(),
    on_first_show: Option<fn()>,
    total_s: f32,
    owner_key: u64,
    priority: u32,
) {
    let Some(notice) = notice else {
        return;
    };
    if priority >= TOAST_PRIO_FEATURE {
        let hud_age = HUD_FIRST_SEEN
            .get_or_init(Instant::now)
            .elapsed()
            .as_secs_f32();
        if hud_age < FEATURE_GRACE_S {
            return;
        }
    }
    let s = (d.viewport_height / 1080.0).clamp(0.75, 2.0);
    let initial_h = if priority == TOAST_PRIO_VISE {
        102.0 * s
    } else {
        85.0 * s
    };
    let (elapsed_s, first_show) = {
        let mut guard = state.lock().unwrap_or_else(PoisonError::into_inner);
        let first = guard.is_none();
        let st = if let Some(st) = guard.as_ref() {
            st
        } else {
            let Some(acquired) = ToastActiveState::try_acquire(owner_key, priority, initial_h)
            else {
                // All 4 cross-mod toast slots are occupied (or reserved for waiting update alerts).
                return;
            };
            guard.insert(acquired)
        };
        (st.started.elapsed().as_secs_f32(), first)
    };
    if first_show {
        if let Some(cb) = on_first_show {
            cb();
        }
    }
    if elapsed_s >= total_s {
        clear();
        *state.lock().unwrap_or_else(PoisonError::into_inner) = None;
        if !MODAL_VISIBLE.load(Ordering::Acquire) && !SAVE_FAILED_VISIBLE.load(Ordering::Acquire) {
            // SAFETY: toast finished while modal is closed; return CJK canvases to VISE pool.
            unsafe { crate::cjk_text::release_all(d.ctx, d.destroy_canvas) };
        }
        return;
    }
    let accent = notice.toast_accent();
    // SAFETY: `d` is the active VISE draw context for this frame.
    unsafe { draw_toast_card(d, &notice, elapsed_s, total_s, state, accent) };
}

/// Spreads one-time modal resource warmup (button label font, post-boot SDL3
/// resolution, and GPU upload of the two active button-prompt canvases) across early idle
/// `on_hud` frames so the very first modal open is as instant as every subsequent open.
unsafe fn maybe_prewarm_modal_resources(draw: &DrawView) {
    if HUD_PREWARM_DONE.load(Ordering::Acquire)
        || MODAL_VISIBLE.load(Ordering::Acquire)
        || QUITTING.load(Ordering::Acquire)
    {
        return;
    }
    let (action, done) = {
        let mut st = HUD_PREWARM.lock().unwrap_or_else(PoisonError::into_inner);
        let action = st.next_action(false, false);
        (action, st.is_done())
    };
    if let Some(act) = action {
        match act {
            HudPrewarmAction::BoldFont => {
                // SAFETY: `draw` is the active VISE draw context for this frame.
                let _ = unsafe { prompt_label_width(draw, "A", 24.0) };
            }
            HudPrewarmAction::Input => {
                let (is_pad, kind) = quit_modal::prewarm_live_gamepad();
                HUD_PREWARM
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .set_device(is_pad, kind);
            }
            HudPrewarmAction::Icon(icon) => {
                // Emit a fully transparent 1x1 quad so VISE allocates the D3D12 texture,
                // upload buffers, and SRV and flushes them to PIXEL_SHADER_RESOURCE off-modal.
                // SAFETY: `draw` is the active VISE draw context for this frame.
                let _ = unsafe { try_draw_icon(draw, icon, 0.0, 0.0, 1.0, [0.0, 0.0, 0.0, 0.0]) };
            }
        }
    }
    if done {
        HUD_PREWARM_DONE.store(true, Ordering::Release);
    }
}

unsafe fn draw_settings_bg_preview(
    draw: &DrawView,
    active: Option<crate::native_settings::ActiveSettingsPreview>,
    now_ms: u64,
) {
    let (hovered, pool_mask) = match active {
        Some(p) => (p.hovered_bg, p.pool_mask),
        None => (None, config::ALL_BACKGROUNDS_MASK),
    };
    let Some(frame) = crate::bg_preview::prepare_frame(hovered, pool_mask, now_ms) else {
        // SAFETY: `draw.ctx` and `draw.destroy_canvas` belong to the active HUD frame.
        unsafe {
            crate::bg_preview::release_gpu_canvas(draw.ctx, draw.destroy_canvas);
        }
        return;
    };
    let (img_w, img_h) = frame
        .thumb
        .as_ref()
        .map_or((512, 256), |t| (t.width, t.height));
    let layout = crate::bg_preview::compute_card_layout(
        draw.viewport_width,
        draw.viewport_height,
        img_w,
        img_h,
    );
    // SAFETY: `draw` is the validated active VISE draw view for this frame.
    unsafe {
        draw_preview_card_frame(draw, &frame, &layout);
        draw_preview_card_body(draw, &frame, &layout);
    }
}

unsafe fn draw_preview_card_frame(
    draw: &DrawView,
    frame: &crate::bg_preview::PreviewFrame,
    layout: &crate::bg_preview::PreviewCardLayout,
) {
    let a = frame.alpha;
    let strings = crate::settings_lang::table(crate::lang::current());
    let bg_idx = usize::from(frame.bg.saturating_sub(1)).min(19);
    let title = strings.background_options[bg_idx].to_str().unwrap_or("");
    let mut idx_buf = [0u8; 8];
    let idx_len = format_bg_index_tag(frame.bg, &mut idx_buf);
    let idx_view = ViseStrView {
        data: idx_buf.as_ptr(),
        len: idx_len,
    };

    // SAFETY: `draw` is the validated active VISE draw view for this frame.
    unsafe {
        let c = layout.card;
        (draw.draw_rect)(
            draw.ctx,
            c.x,
            c.y,
            c.w,
            c.h,
            0.06,
            0.07,
            0.10,
            0.92 * a,
            8.0,
        );
        (draw.draw_rect_outline)(
            draw.ctx,
            c.x,
            c.y,
            c.w,
            c.h,
            0.94,
            0.95,
            1.0,
            0.22 * a,
            8.0,
            1.5,
        );
        // Use the dynamic CJK canvas slot for the hovered title so scrolling across all 20
        // CJK background names reuses one slot instead of filling the 8-slot static toast cache.
        draw_crisp_text_impl(
            draw,
            ViseStrView {
                data: title.as_ptr(),
                len: title.len(),
            },
            crate::cjk_text::TextPaint {
                x: layout.title_x,
                y: layout.header_y,
                size_px: layout.title_size_px,
                weight: VISE_FONT_BOLD,
                rgba: [0.97, 0.97, 0.99, a],
                align: VISE_TEXT_ALIGN_LEFT,
            },
            true,
        );
        draw_crisp_text(
            draw,
            idx_view,
            crate::cjk_text::TextPaint {
                x: layout.index_x,
                y: layout.header_y + 2.0,
                size_px: (layout.title_size_px * 0.80).max(12.0),
                weight: VISE_FONT_REGULAR,
                rgba: [0.72, 0.75, 0.82, 0.90 * a],
                align: VISE_TEXT_ALIGN_RIGHT,
            },
        );
    }
}

unsafe fn draw_preview_well_backdrop(
    draw: &DrawView,
    w: crate::bg_preview::Rect,
    bg: u8,
    alpha: f32,
) {
    let (top, bot) = crate::bg_preview::backdrop_gradient_for_bg(bg);
    // SAFETY: `draw` is the validated active VISE draw view for this frame.
    unsafe {
        if !try_draw_gradient(
            draw,
            w.x,
            w.y,
            w.w,
            w.h,
            top[0],
            top[1],
            top[2],
            0.98 * alpha,
            bot[0],
            bot[1],
            bot[2],
            0.98 * alpha,
            VISE_GRADIENT_VERTICAL,
        ) {
            (draw.draw_rect)(
                draw.ctx,
                w.x,
                w.y,
                w.w,
                w.h,
                f32::midpoint(top[0], bot[0]),
                f32::midpoint(top[1], bot[1]),
                f32::midpoint(top[2], bot[2]),
                0.98 * alpha,
                4.0,
            );
        }
    }
}

unsafe fn draw_preview_card_body(
    draw: &DrawView,
    frame: &crate::bg_preview::PreviewFrame,
    layout: &crate::bg_preview::PreviewCardLayout,
) {
    let a = frame.alpha;
    let strings = crate::settings_lang::table(crate::lang::current());
    let badge_text = if frame.in_pool {
        strings.preview_in_pool.to_str().unwrap_or("")
    } else {
        strings.preview_excluded.to_str().unwrap_or("")
    };
    let loading_text = strings.preview_loading.to_str().unwrap_or("");
    let w = layout.image_well;

    // SAFETY: `draw` is the validated active VISE draw view for this frame.
    unsafe {
        draw_preview_well_backdrop(draw, w, frame.bg, a);
        let mut drew_img = false;
        if let (Some(api), Some(thumb)) = (canvas_api(draw), frame.thumb.as_deref()) {
            drew_img = crate::bg_preview::draw_thumbnail_canvas(
                api,
                frame.bg,
                thumb,
                layout.image_dest,
                a,
            );
        }
        if !drew_img && frame.loading {
            draw_crisp_text(
                draw,
                ViseStrView {
                    data: loading_text.as_ptr(),
                    len: loading_text.len(),
                },
                crate::cjk_text::TextPaint {
                    x: w.x + w.w * 0.5,
                    y: w.y + w.h * 0.5 - layout.badge_size_px * 0.5,
                    size_px: layout.badge_size_px,
                    weight: VISE_FONT_REGULAR,
                    rgba: [0.72, 0.75, 0.82, 0.85 * a],
                    align: VISE_TEXT_ALIGN_CENTER,
                },
            );
        }
        (draw.draw_rect_outline)(
            draw.ctx,
            w.x,
            w.y,
            w.w,
            w.h,
            1.0,
            1.0,
            1.0,
            0.14 * a,
            4.0,
            1.0,
        );
        let d = layout.badge_dot;
        let (dr, dg, db) = if frame.in_pool {
            (0.24, 0.84, 0.58)
        } else {
            (0.86, 0.52, 0.28)
        };
        (draw.draw_rect)(draw.ctx, d.x, d.y, d.w, d.h, dr, dg, db, a, d.w * 0.5);
        draw_crisp_text(
            draw,
            ViseStrView {
                data: badge_text.as_ptr(),
                len: badge_text.len(),
            },
            crate::cjk_text::TextPaint {
                x: layout.badge_text_x,
                y: layout.footer_y,
                size_px: layout.badge_size_px,
                weight: VISE_FONT_REGULAR,
                rgba: [0.88, 0.90, 0.95, 0.95 * a],
                align: VISE_TEXT_ALIGN_LEFT,
            },
        );
    }
}

fn format_bg_index_tag(bg: u8, buf: &mut [u8; 8]) -> usize {
    let clamped = bg.clamp(1, native_alert::MAX_BACKGROUND_COUNT);
    let mut n = 0usize;
    buf[n] = b'#';
    n += 1;
    if clamped >= 10 {
        buf[n] = b'0' + (clamped / 10);
        n += 1;
    }
    buf[n] = b'0' + (clamped % 10);
    n += 1;
    buf[n..n + 5].copy_from_slice(b" / 20");
    n + 5
}

unsafe extern "C" fn on_hud(_user: *mut c_void, draw: *const ViseDrawApi) {
    let settings_preview = crate::native_settings::poll_if_active();
    // SAFETY: `DrawView::from_raw` checks `draw.is_null()` and `size` before copying fields.
    let Some(draw) = (unsafe { DrawView::from_raw(draw) }) else {
        return;
    };
    if let Some(destroy_fn) = draw.destroy_canvas {
        let mut slot = LAST_CANVAS_DESTROY
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        *slot = Some((draw.ctx as usize, destroy_fn));
    }
    let now_ms = monotonic_ms();
    LAST_HUD_MS.store(now_ms, Ordering::Release);
    // SAFETY: `draw` is the validated active VISE draw view for this frame.
    unsafe {
        draw_settings_bg_preview(&draw, settings_preview, now_ms);
    }
    native_alert::on_hud_frame(now_ms);
    if let Some(choice) = native_alert::poll_choice() {
        on_alert_choice(choice);
    }
    let _ = HUD_FIRST_SEEN.get_or_init(Instant::now);
    // SAFETY: `draw` is the validated active VISE draw view for this frame.
    unsafe {
        maybe_prewarm_modal_resources(&draw);
        draw_and_update_modal(&draw);
    }
    draw_and_update_save();
    // SAFETY: `draw` is the validated active VISE draw view for this frame.
    unsafe {
        draw_save_failed_notice(&draw);
        if update_check::has_pending_vise() {
            tick_and_draw_toast(
                &draw,
                update_check::peek_pending_vise(),
                &VISE_TOAST_STATE,
                update_check::clear_pending_vise,
                None,
                TOAST_TOTAL_S,
                TOAST_MOD_ID << 32,
                TOAST_PRIO_VISE,
            );
        }
        if update_check::has_pending_mod() {
            tick_and_draw_toast(
                &draw,
                update_check::peek_pending_mod(),
                &TOAST_STATE,
                update_check::clear_pending_mod,
                None,
                TOAST_TOTAL_S,
                (TOAST_MOD_ID << 32) | 1,
                TOAST_PRIO_MOD,
            );
        }
        if feature_alert::has_pending() {
            tick_and_draw_toast(
                &draw,
                feature_alert::peek_pending(),
                &FEATURE_TOAST_STATE,
                feature_alert::clear_pending,
                Some(feature_alert::mark_shown),
                FEATURE_TOAST_TOTAL_S,
                (TOAST_MOD_ID << 32) | 2,
                TOAST_PRIO_FEATURE,
            );
        }
    }
}

unsafe fn show_hud_hint(
    host: *const ViseHostHeader,
    invoke: ViseInvokeNativeFn,
    title: &str,
    body: &str,
    seconds: f32,
) -> bool {
    let clamped_title = crate::lang::clamp_bytes(title, 255);
    let clamped_body = crate::lang::clamp_bytes(body, 255);
    let Ok(title_c) = CString::new(clamped_title) else {
        return false;
    };
    let Ok(body_c) = CString::new(clamped_body) else {
        return false;
    };
    let mut ctx = ViseNativeCtx {
        size: size_of::<ViseNativeCtx>() as u32,
        arg_count: 7,
        return_count: 0,
        flags: 0,
        args: [0; 32],
        returns: [0; 4],
    };
    ctx.args[0] = title_c.as_ptr() as u64;
    ctx.args[1] = body_c.as_ptr() as u64;
    ctx.args[2] = u64::from(seconds.to_bits());
    // SAFETY: `host` is the active VISE host table and `title_c`/`body_c` outlive the invoke call.
    let status = unsafe { invoke((*host).ctx, VISE_SHOW_HINT_HASH, &raw mut ctx) };
    status == VISE_OK && ctx.return_count >= 1 && (ctx.returns[0] as u32) != 0
}

/// The game's own hint box in place of `draw_save_failed_notice` when no overlay is drawn.
fn maybe_show_save_failed_hint() {
    if is_hud_drawing() || !SAVE_FAILED_VISIBLE.load(Ordering::Acquire) {
        return;
    }
    let taken = SAVE_FAILED
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .take();
    SAVE_FAILED_VISIBLE.store(false, Ordering::Release);
    if taken.is_none() {
        return;
    }
    let (host, invoke_native) = {
        let guard = SESSION
            .get()
            .map(|m| m.lock().unwrap_or_else(PoisonError::into_inner));
        let Some(session) = guard.as_ref().and_then(|g| g.as_ref()) else {
            return;
        };
        (session.host as *const ViseHostHeader, session.invoke_native)
    };
    if let Some(invoke) = invoke_native {
        let strings = crate::lang::strings();
        // SAFETY: invoked on the VISE script tick with valid session `host` and `invoke`.
        let _ = unsafe {
            show_hud_hint(
                host,
                invoke,
                strings.save_failed_title,
                strings.save_failed_body,
                SAVE_FAILED_NOTICE_S,
            )
        };
    }
}

fn maybe_show_update_hint(dt: f64) {
    if HUD_ACTIVE.load(Ordering::Acquire) || !update_check::has_pending() {
        return;
    }
    let should_try = {
        let mut st = HINT_STATE.lock().unwrap_or_else(PoisonError::into_inner);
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
            .map(|m| m.lock().unwrap_or_else(PoisonError::into_inner));
        let Some(session) = guard.as_ref().and_then(|g| g.as_ref()) else {
            return;
        };
        (session.host as *const ViseHostHeader, session.invoke_native)
    };
    let Some(invoke) = invoke_native else {
        update_check::clear_pending();
        return;
    };
    let title = notice.hint_title();
    let body = notice.hint_body();
    // SAFETY: invoked on the VISE script tick with valid session `host` and `invoke`.
    if unsafe { show_hud_hint(host, invoke, &title, &body, UPDATE_HINT_SECONDS) } {
        update_check::clear_pending();
        return;
    }
    if HINT_STATE
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .attempts
        >= UPDATE_HINT_MAX_ATTEMPTS
    {
        update_check::clear_pending();
    }
}

fn register_pause_entry_with_fallback(
    desc: &mut VisePauseEntryDesc,
    mut register: impl FnMut(&VisePauseEntryDesc) -> i32,
) -> i32 {
    const FALLBACKS: [(u32, u32); 3] = [
        // Prefer a top-level row with the stock Quit icon on VISE hosts that support both.
        (VISE_PAUSE_ENTRY_FLAG_TOP_LEVEL, VISE_PAUSE_ICON_QUIT),
        // Older VISE hosts (pre-TOP_LEVEL flag) reject non-zero flags with INVALID_ARG.
        (0, VISE_PAUSE_ICON_QUIT),
        // ABI 1.9 / v0.9.1 hosts only accept stock icon indices 0..5.
        (0, VISE_PAUSE_ICON_GAME),
    ];
    let mut st = VISE_ERR_INVALID_ARG;
    for (flags, icon_index) in FALLBACKS {
        desc.flags = flags;
        desc.icon_index = icon_index;
        st = register(desc);
        if st != VISE_ERR_INVALID_ARG && st != VISE_ERR_NOT_SUPPORTED {
            break;
        }
    }
    st
}

/// Registers the Pause Menu entry when the plugin has none. Reports whether an
/// entry is registered when it returns, so a caller that just replaced the entry
/// can tell a fresh registration from an attempt that was skipped.
fn ensure_pause_entry_registered() -> bool {
    quit_modal::notify_gameplay_ready();
    // The flag also covers "we already tried and the host refused", so that a
    // broken host is not poked once per tick. Callers that mean to register again
    // clear it first.
    if PAUSE_ENTRY_DONE.load(Ordering::Acquire) {
        return true;
    }
    let mut guard = SESSION
        .get_or_init(|| Mutex::new(None))
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    let Some(session) = guard.as_mut() else {
        return false;
    };
    if session.pause_entry.is_some() {
        PAUSE_ENTRY_DONE.store(true, Ordering::Release);
        return true;
    }
    let host_ptr_raw = session.host as *const ViseHostHeader;
    let Some(reg_pause) = host_ptr::<ViseRegisterPauseEntryFn>(host_ptr_raw, 184) else {
        PAUSE_ENTRY_DONE.store(true, Ordering::Release);
        return false;
    };
    let mut desc = VisePauseEntryDesc {
        size: size_of::<VisePauseEntryDesc>() as u32,
        flags: 0,
        label: static_view(crate::lang::strings().pause_label),
        on_select: on_pause_select,
        on_command: Some(on_pause_command),
        user: std::ptr::null_mut(),
        icon_kind: VISE_PAUSE_ICON_STOCK,
        icon_index: VISE_PAUSE_ICON_QUIT,
        icon_key: 0,
    };
    let mut handle = ViseHandle {
        id: 0,
        generation: 0,
    };
    let st = register_pause_entry_with_fallback(&mut desc, |d| {
        // SAFETY: `host_ptr_raw` is the active VISE host table and `d`/`handle` are valid structs.
        unsafe { reg_pause((*host_ptr_raw).ctx, &raw const *d, &raw mut handle) }
    });
    PAUSE_ENTRY_DONE.store(true, Ordering::Release);
    if st == VISE_OK {
        session.pause_entry = Some(handle);
        REGISTERED_LABEL_LANG.store(crate::lang::current().index(), Ordering::Release);
        emit_log(
            Some(session.host),
            VISE_LOG_INFO,
            &format!(
                "NativeQuit: registered Pause Menu entry (\"{}\") in {}",
                crate::lang::strings().pause_label,
                crate::lang::current().code(),
            ),
        );
        register_settings_entry_if_supported(session, host_ptr_raw, reg_pause);
        true
    } else {
        emit_log(
            Some(session.host),
            VISE_LOG_WARN,
            &format!("NativeQuit: register_pause_entry returned {st}"),
        );
        false
    }
}

unsafe extern "C" fn on_settings_select(_user: *mut c_void, _entry: ViseHandle) -> i32 {
    if SHUTTING_DOWN.load(Ordering::Acquire) || QUITTING.load(Ordering::Acquire) {
        return 0;
    }
    if HOST_ABI_MINOR.load(Ordering::Acquire) < 9 && !is_gameplay_paused() {
        return 0;
    }
    i32::from(crate::native_settings::try_open_from_live_config())
}

fn register_settings_entry_if_supported(
    session: &mut HostSession,
    host_ptr_raw: *const ViseHostHeader,
    reg_pause: ViseRegisterPauseEntryFn,
) {
    if session.settings_entry.is_some() {
        SETTINGS_ENTRY_REGISTERED.store(true, Ordering::Release);
        return;
    }
    if !crate::native_settings::is_available() {
        return;
    }
    let desc = VisePauseEntryDesc {
        size: size_of::<VisePauseEntryDesc>() as u32,
        flags: VISE_PAUSE_ENTRY_FLAG_BUNDLED,
        label: static_view("Native Quit"),
        on_select: on_settings_select,
        on_command: None,
        user: std::ptr::null_mut(),
        icon_kind: VISE_PAUSE_ICON_STOCK,
        icon_index: VISE_PAUSE_ICON_QUIT,
        icon_key: 0,
    };
    let mut handle = ViseHandle {
        id: 0,
        generation: 0,
    };
    // SAFETY: `host_ptr_raw` is the active VISE host table and `desc`/`handle` are valid structs.
    let st = unsafe { reg_pause((*host_ptr_raw).ctx, &raw const desc, &raw mut handle) };
    if st == VISE_OK {
        session.settings_entry = Some(handle);
        SETTINGS_ENTRY_REGISTERED.store(true, Ordering::Release);
        emit_log(
            Some(session.host),
            VISE_LOG_INFO,
            "NativeQuit: registered VISE Plugins Settings entry (\"Native Quit\")",
        );
    } else {
        SETTINGS_ENTRY_REGISTERED.store(false, Ordering::Release);
        emit_log(
            Some(session.host),
            VISE_LOG_INFO,
            &format!(
                "NativeQuit: skipping VISE Plugins Settings entry (host returned {st}; requires VISE_PAUSE_ENTRY_FLAG_BUNDLED)"
            ),
        );
    }
}

/// Clears the swapped Pause Menu entry handle while preserving whether the separate
/// VISE Plugins Settings entry is still registered.
fn clear_pause_entry_for_resync(
    pause_entry: &mut Option<ViseHandle>,
    settings_entry: Option<ViseHandle>,
) -> bool {
    *pause_entry = None;
    settings_entry.is_some()
}

/// Replaces the Pause Menu entry after the language changed while playing. The
/// game draws that label itself and keeps it for as long as the entry exists, so
/// the only way to follow the game is to swap the entry. This is called from the
/// script fiber, which only runs while the game is running its scripts, so the
/// Pause Menu is not on screen reading the list at that moment.
fn sync_pause_entry_label() {
    let current = crate::lang::current().index();
    let registered = REGISTERED_LABEL_LANG.load(Ordering::Acquire);
    if registered == u8::MAX || registered == current {
        return;
    }
    if QUITTING.load(Ordering::Acquire) || MODAL_OPEN.load(Ordering::Acquire) {
        return;
    }
    let swapped = {
        let mut guard = SESSION
            .get_or_init(|| Mutex::new(None))
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let Some(session) = guard.as_mut() else {
            return;
        };
        let host = session.host as *const ViseHostHeader;
        let Some(unreg) = host_ptr::<ViseUnregisterPauseEntryFn>(host, 192) else {
            return;
        };
        let Some(entry) = session.pause_entry else {
            return;
        };
        // Keep the entry that is on screen if the host refuses to remove it,
        // rather than ending up with two entries in the list.
        // SAFETY: `host` and `entry` belong to the active VISE session.
        let status = unsafe { unreg((*host).ctx, entry) };
        if status != VISE_OK {
            if !PAUSE_SWAP_LOGGED.swap(true, Ordering::Relaxed) {
                emit_log(
                    Some(session.host),
                    VISE_LOG_WARN,
                    &format!(
                        "NativeQuit: unregister_pause_entry returned {status}; the entry label stays as it is"
                    ),
                );
            }
            return;
        }
        let settings_still_registered =
            clear_pause_entry_for_resync(&mut session.pause_entry, session.settings_entry);
        // Without clearing this, the registration below would be skipped as
        // "already done" and the entry would simply vanish from the Pause Menu.
        PAUSE_ENTRY_DONE.store(false, Ordering::Release);
        SETTINGS_ENTRY_REGISTERED.store(settings_still_registered, Ordering::Release);
        REGISTERED_LABEL_LANG.store(u8::MAX, Ordering::Release);
        true
    };
    if !swapped {
        return;
    }
    let label = crate::lang::strings().pause_label;
    let code = crate::lang::current().code();
    if ensure_pause_entry_registered() {
        emit_log(
            None,
            VISE_LOG_INFO,
            &format!(
                "NativeQuit: Pause Menu entry is now \"{label}\" ({code}) after a language change"
            ),
        );
    } else if !PAUSE_SWAP_LOGGED.swap(true, Ordering::Relaxed) {
        // The entry is gone from the list at this point; say so once instead of
        // leaving the player wondering where Quit went.
        emit_log(
            None,
            VISE_LOG_WARN,
            "NativeQuit: removed the Pause Menu entry but the game did not take the new one; reloading the plugins restores it",
        );
    }
}

/// Re-reads the game language every 2 s until it is known, then every 10 s so a
/// language change in the game settings reaches the confirmation panel and the
/// Pause Menu entry.
const LANGUAGE_POLL_FAST_MS: u64 = 2_000;
const LANGUAGE_POLL_SLOW_MS: u64 = 10_000;
/// Ticks to wait for the first language read before registering the Pause Menu
/// entry anyway: the entry label cannot be re-labelled after registration.
const LANGUAGE_WAIT_TICKS: u32 = 150;
static LAST_LANG_POLL_MS: AtomicU64 = AtomicU64::new(0);
/// Raw value the game reported on the previous poll, so a change is visible in the log.
static LAST_RAW_LANG_ID: AtomicU32 = AtomicU32::new(0);
static LANG_FAILURE_LOGGED: AtomicBool = AtomicBool::new(false);
/// Failed reads before the fiber complains: the game may not answer that native
/// while it is still booting, and a later attempt usually succeeds.
const LANGUAGE_LOG_AFTER_ATTEMPTS: u32 = 3;
static SCRIPT_FIBER_ACTIVE: AtomicBool = AtomicBool::new(false);
static SHUTTING_DOWN: AtomicBool = AtomicBool::new(false);
/// Language of the entry label the game is drawing right now; `u8::MAX` while no
/// entry is registered.
static REGISTERED_LABEL_LANG: AtomicU8 = AtomicU8::new(u8::MAX);
/// Language whose CJK GDI font metrics have already been prewarmed on the script thread.
static CJK_FONT_PREWARMED_LANG: AtomicU8 = AtomicU8::new(u8::MAX);
/// The refusal to replace a registered entry is only worth reporting once.
static PAUSE_SWAP_LOGGED: AtomicBool = AtomicBool::new(false);

/// Runs a one-shot GDI font measurement pass for static modal labels on the script thread
/// once the active language is CJK so Windows maps the `.ttc` font before the first modal open.
fn maybe_prewarm_cjk_fonts() {
    let lang = crate::lang::current();
    if !matches!(
        lang,
        crate::lang::Lang::Zh
            | crate::lang::Lang::ZhTw
            | crate::lang::Lang::Ja
            | crate::lang::Lang::Ko
    ) {
        return;
    }
    let idx = lang.index();
    if CJK_FONT_PREWARMED_LANG.swap(idx, Ordering::AcqRel) == idx {
        return;
    }
    let s = crate::lang::strings();
    for &(text, px, weight) in &[
        (s.modal_title, 48.0, crate::cjk_text::STYLE_TITLE),
        (s.save_body, 24.0, VISE_FONT_REGULAR),
        (s.modal_body, 24.0, VISE_FONT_REGULAR),
        (
            s.save_and_quit,
            PROMPT_LABEL_PX,
            crate::cjk_text::STYLE_PROMPT,
        ),
        (
            s.quit_without_saving,
            PROMPT_LABEL_PX,
            crate::cjk_text::STYLE_PROMPT,
        ),
        (s.cancel, PROMPT_LABEL_PX, crate::cjk_text::STYLE_PROMPT),
        (s.yes, PROMPT_LABEL_PX, crate::cjk_text::STYLE_PROMPT),
        (s.no, PROMPT_LABEL_PX, crate::cjk_text::STYLE_PROMPT),
    ] {
        let _ = crate::cjk_text::measure_text(text, px, weight);
    }
}

/// Reports a language detection problem once per session; the plugin keeps working
/// in English (or in the pinned language) either way.
fn log_lang_failure(detail: &str) {
    if LANG_FAILURE_LOGGED.swap(true, Ordering::Relaxed) {
        return;
    }
    emit_log(None, VISE_LOG_WARN, &format!("NativeQuit: {detail}"));
}

/// Reads `LOCALIZATION::GET_CURRENT_LANGUAGE` and remembers what the game reports.
/// Returns `true` when a language was recognised.
fn read_game_language(log_failure: bool) -> bool {
    let (host_addr, invoke) = {
        let guard = SESSION
            .get()
            .map(|m| m.lock().unwrap_or_else(PoisonError::into_inner));
        let Some(session) = guard.as_ref().and_then(|g| g.as_ref()) else {
            return false;
        };
        let Some(invoke) = session.invoke_native else {
            if log_failure {
                log_lang_failure("no native caller in the host, following NativeQuit.ini instead");
            }
            return false;
        };
        (session.host, invoke)
    };
    let host_raw = host_addr as *const ViseHostHeader;
    let mut call = ViseNativeCtx {
        size: size_of::<ViseNativeCtx>() as u32,
        arg_count: 0,
        return_count: 0,
        flags: 0,
        args: [0; 32],
        returns: [0; 4],
    };
    // SAFETY: called on the VISE script fiber/tick with a valid `ViseNativeCtx`.
    let status = unsafe {
        invoke(
            (*host_raw).ctx,
            crate::lang::GET_CURRENT_LANGUAGE_HASH,
            &raw mut call,
        )
    };
    if status != VISE_OK || call.return_count < 1 {
        if log_failure {
            log_lang_failure(&format!(
                "LOCALIZATION::GET_CURRENT_LANGUAGE failed (status {status}, {} return values)",
                call.return_count
            ));
        }
        return false;
    }
    let raw = call.returns[0] as u32;
    let previous = LAST_RAW_LANG_ID.swap(raw, Ordering::Relaxed);
    if previous != 0 && previous != raw {
        // Recorded even when the new value is not understood: whether the game
        // reports a language change at all is the first thing to know.
        emit_log(
            Some(host_addr),
            VISE_LOG_INFO,
            &format!(
                "NativeQuit: the game now reports language id {raw} (0x{raw:08X}), was {previous} (0x{previous:08X})"
            ),
        );
    }
    let Some(lang) = crate::lang::from_native_id(raw) else {
        if log_failure {
            log_lang_failure(&format!(
                "unrecognised game language id {raw} (0x{raw:08X}); the panel stays in English"
            ));
        }
        return false;
    };
    if crate::lang::detected() == Some(lang) {
        return true;
    }
    crate::lang::set_detected(lang);
    emit_log(
        Some(host_addr),
        VISE_LOG_INFO,
        &format!("NativeQuit: game language is {}", lang.code()),
    );
    true
}

/// VISE script fiber (`register_script`, ABI 1.4): the host documents native
/// invocation as valid only on the active script thread, so the language is
/// polled here rather than on the plugin tick.
///
/// The fiber shares the script tick thread with `on_tick`, and `script_wait`
/// hands that thread back to the host. Nothing may be locked across that yield:
/// `on_tick` resumes on the same thread and would block on a lock the parked
/// fiber still holds, which freezes the game's script thread.
unsafe extern "C" fn on_script(_user: *mut c_void) {
    let mut attempts: u32 = 0;
    while !SHUTTING_DOWN.load(Ordering::Relaxed) {
        let known = read_game_language(attempts >= LANGUAGE_LOG_AFTER_ATTEMPTS);
        config::reload_if_changed();
        maybe_prewarm_cjk_fonts();
        if known && TICK_COUNT.load(Ordering::Relaxed) >= REGISTER_DELAY_TICKS {
            // The entry label is drawn by the game and cannot be re-labelled later,
            // so register once the language is known and other plugins have registered.
            ensure_pause_entry_registered();
        }
        sync_pause_entry_label();
        attempts += 1;
        let wait_ms = if known {
            LANGUAGE_POLL_SLOW_MS
        } else {
            LANGUAGE_POLL_FAST_MS
        } as f64;
        let host_addr = {
            let guard = SESSION
                .get()
                .map(|m| m.lock().unwrap_or_else(PoisonError::into_inner));
            match guard.as_ref().and_then(|g| g.as_ref()) {
                Some(session) => session.host,
                None => break,
            }
        };
        let host_raw = host_addr as *const ViseHostHeader;
        let Some(script_wait) = host_ptr::<ViseScriptWaitFn>(host_raw, SCRIPT_WAIT_OFF) else {
            break;
        };
        // SAFETY: `on_script` is a registered VISE script fiber and no locks are held across yield.
        if unsafe { script_wait((*host_raw).ctx, wait_ms) } != VISE_OK {
            break;
        }
    }
    SCRIPT_FIBER_ACTIVE.store(false, Ordering::Release);
}

/// Tick-side bookkeeping shared with the fiber: picks up `language =` edits, and
/// reads the language from the tick when the host offered no script fiber.
fn maybe_sync_language() {
    let now = monotonic_ms();
    let last = LAST_LANG_POLL_MS.load(Ordering::Relaxed);
    let interval = if crate::lang::detected().is_some() {
        LANGUAGE_POLL_SLOW_MS
    } else {
        LANGUAGE_POLL_FAST_MS
    };
    if last != 0 && now.saturating_sub(last) < interval {
        return;
    }
    LAST_LANG_POLL_MS.store(now, Ordering::Relaxed);
    config::reload_if_changed();
    if !SCRIPT_FIBER_ACTIVE.load(Ordering::Relaxed) {
        read_game_language(true);
        sync_pause_entry_label();
    }
}

const MODAL_TICK_CLOSE_GRACE_MS: u64 = 250;

fn should_tick_close_modal(
    modal_visible: bool,
    quitting: bool,
    saving_panel: bool,
    opened_ms: u64,
    now_ms: u64,
) -> bool {
    modal_visible
        && !quitting
        && !saving_panel
        && (opened_ms == 0 || now_ms.saturating_sub(opened_ms) >= MODAL_TICK_CLOSE_GRACE_MS)
}

fn try_sync_target_image_from_host(
    host: *const ViseHostHeader,
    target_image: ViseTargetImageFn,
) -> bool {
    let mut info = ViseTargetImageInfo {
        size: size_of::<ViseTargetImageInfo>() as u32,
        coff_timestamp: 0,
        base_address: 0,
        image_size: 0,
        build: ViseStrView {
            data: std::ptr::null(),
            len: 0,
        },
    };
    // SAFETY: `host` is the active VISE host table and `info` matches `vise_target_image_info_v1`.
    let status = unsafe { target_image((*host).ctx, &raw mut info) };
    if status == VISE_OK && info.base_address != 0 {
        crate::game_input::set_target_image_base(info.base_address);
        TARGET_IMAGE_RESOLVED.store(true, Ordering::Release);
        return true;
    }
    false
}

fn maybe_sync_target_image() {
    if TARGET_IMAGE_RESOLVED.load(Ordering::Acquire) {
        return;
    }
    let query = {
        let guard = SESSION
            .get()
            .map(|m| m.lock().unwrap_or_else(PoisonError::into_inner));
        guard
            .as_ref()
            .and_then(|g| g.as_ref())
            .and_then(|s| s.target_image.map(|f| (s.host, f)))
    };
    if let Some((host, target_image)) = query {
        let _ = try_sync_target_image_from_host(host as *const ViseHostHeader, target_image);
    }
}

unsafe extern "C" fn on_tick(_user: *mut c_void, dt: f64) {
    let now = monotonic_ms();
    LAST_TICK_MS.store(now, Ordering::Relaxed);
    crate::native_settings::on_tick_resumed();
    config::flush_pending_save();
    let last_ini = LAST_INI_POLL_MS.load(Ordering::Relaxed);
    if last_ini == 0 || now.saturating_sub(last_ini) >= INI_POLL_INTERVAL_MS {
        LAST_INI_POLL_MS.store(now, Ordering::Relaxed);
        config::reload_if_changed();
    }
    native_alert::drain_pending_close_on_title_thread();
    maybe_sync_target_image();
    tick_save_flow();
    if SAVE_FLOW_ACTIVE.load(Ordering::Acquire) && !is_hud_drawing() {
        // Keep Save & Quit progressing even if the game window was minimized (pausing DX12 Present).
        draw_and_update_save();
    }
    log::flush_buffered();
    feature_alert::flush_pending_seen();
    if should_tick_close_modal(
        MODAL_VISIBLE.load(Ordering::Acquire),
        QUITTING.load(Ordering::Acquire),
        is_saving_panel(),
        LAST_OPENED_MS.load(Ordering::Acquire),
        now,
    ) {
        *MODAL_ANIM.lock().unwrap_or_else(PoisonError::into_inner) = ModalAnim::Hidden;
        close_modal_now();
    }
    if let Some(choice) = native_alert::poll_choice() {
        on_alert_choice(choice);
    }
    if should_tick_close_modal(
        native_alert::is_asking(),
        QUITTING.load(Ordering::Acquire),
        false,
        LAST_OPENED_MS.load(Ordering::Acquire),
        now,
    ) {
        log::line("NativeQuit: alert: the game resumed without an answer");
        native_alert::close_on_title_thread();
    }
    let ticks = TICK_COUNT.fetch_add(1, Ordering::Relaxed);
    if ticks >= REGISTER_DELAY_TICKS {
        maybe_sync_language();
        if crate::lang::detected().is_some() || ticks >= LANGUAGE_WAIT_TICKS {
            ensure_pause_entry_registered();
        }
    }
    maybe_show_update_hint(dt);
    maybe_show_save_failed_hint();
}

unsafe fn register_language_script_fiber(host: *const ViseHostHeader) {
    SHUTTING_DOWN.store(false, Ordering::Release);
    match host_ptr::<ViseRegisterScriptFn>(host, REGISTER_SCRIPT_OFF) {
        None => emit_log(
            Some(host as usize),
            VISE_LOG_WARN,
            "NativeQuit: the host exposes no script fiber, language polling runs on the plugin tick",
        ),
        Some(reg_script) => {
            let mut s = ViseHandle {
                id: 0,
                generation: 0,
            };
            // SAFETY: `host` is valid during `vise_plugin_init` and `on_script` matches the ABI.
            let st = unsafe { reg_script((*host).ctx, on_script, std::ptr::null_mut(), &raw mut s) };
            if st == VISE_OK {
                SCRIPT_FIBER_ACTIVE.store(true, Ordering::Release);
                let mut guard = SESSION
                    .get()
                    .map(|m| m.lock().unwrap_or_else(PoisonError::into_inner));
                if let Some(session) = guard.as_mut().and_then(|g| g.as_mut()) {
                    session.script = Some(s);
                }
            } else {
                emit_log(
                    Some(host as usize),
                    VISE_LOG_WARN,
                    &format!(
                        "NativeQuit: register_script returned {st}, language polling runs on the plugin tick"
                    ),
                );
            }
        }
    }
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
    // SAFETY: caller guarantees `host` is a valid, aligned `ViseHostHeader` pointer.
    let (abi_major, abi_minor) = unsafe { ((*host).abi_major, (*host).abi_minor) };
    if abi_major != VISE_ABI_MAJOR {
        return VISE_ERR_ABI_MISMATCH;
    }
    HOST_ABI_MINOR.store(abi_minor, Ordering::Release);
    let Some(log_fn) = host_ptr::<ViseLogFn>(host, 16) else {
        return VISE_ERR_INVALID_ARG;
    };
    native_alert::set_host_module_from_fn(log_fn as usize);
    let Some(register_tick) = host_ptr::<ViseRegisterTickFn>(host, 24) else {
        return VISE_ERR_INVALID_ARG;
    };
    let Some(_unregister_tick) = host_ptr::<ViseUnregisterTickFn>(host, 32) else {
        return VISE_ERR_INVALID_ARG;
    };
    let invoke_native = host_ptr::<ViseInvokeNativeFn>(host, 64);
    let target_image = host_ptr::<ViseTargetImageFn>(host, TARGET_IMAGE_OFF);
    let register_hud = host_ptr::<ViseRegisterHudFn>(host, 152);
    let register_key = host_ptr::<ViseRegisterKeyFn>(host, 168);
    let set_pause_page_active = host_ptr::<ViseSetPausePageActiveFn>(host, 200);
    let return_to_pause_entry = host_ptr::<ViseReturnToPauseEntryFn>(host, 208);

    TARGET_IMAGE_RESOLVED.store(false, Ordering::Release);
    if let Some(ti_fn) = target_image {
        let _ = try_sync_target_image_from_host(host, ti_fn);
    }
    // SAFETY: `host` is a valid VISE host table pointer for this init call.
    crate::set_host_info(unsafe { query_host_info(host) });

    crate::ensure_runtime_init();

    // SAFETY: caller guarantees `info` points to a writable `VisePluginInfo` struct.
    unsafe {
        (*info).size = size_of::<VisePluginInfo>() as u32;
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
    // SAFETY: `host` is valid for registration and `on_tick` matches `ViseTickFn`.
    let st = unsafe {
        register_tick(
            (*host).ctx,
            on_tick,
            std::ptr::null_mut(),
            &raw mut tick_handle,
        )
    };
    if st != VISE_OK && st != VISE_ERR_ALREADY_REGISTERED {
        return VISE_ERR_NOT_SUPPORTED;
    }

    let mut hud_handle = None;
    if let Some(reg_hud) = register_hud {
        let mut h = ViseHandle {
            id: 0,
            generation: 0,
        };
        // SAFETY: `host` is valid for registration and `on_hud` matches `ViseHudFn`.
        if unsafe { reg_hud((*host).ctx, on_hud, std::ptr::null_mut(), &raw mut h) } == VISE_OK {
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
        // SAFETY: `host` is valid for registration and `on_key` matches `ViseKeyFn`.
        if unsafe { reg_key((*host).ctx, on_key, std::ptr::null_mut(), &raw mut k) } == VISE_OK {
            key_handle = Some(k);
        }
    }

    // SAFETY: `host` remains valid for the duration of `vise_plugin_init`.
    let push_alert_hook = unsafe { register_push_alert_hook(host) };

    *SESSION
        .get_or_init(|| Mutex::new(None))
        .lock()
        .unwrap_or_else(PoisonError::into_inner) = Some(HostSession {
        host: host as usize,
        invoke_native,
        target_image,
        set_pause_page_active,
        return_to_pause_entry,
        tick: tick_handle,
        hud: hud_handle,
        key: key_handle,
        pause_entry: None,
        settings_entry: None,
        script: None,
        push_alert_hook,
    });

    // The fiber reads the session, so it is only started once the session is in place.
    // SAFETY: `host` remains valid for the duration of `vise_plugin_init`.
    unsafe { register_language_script_fiber(host) };

    emit_log(Some(host as usize), VISE_LOG_INFO, "NativeQuit: init OK");
    VISE_OK
}

unsafe fn register_push_alert_hook(host: *const ViseHostHeader) -> Option<ViseHandle> {
    let reg_hook = host_ptr::<ViseRegisterHookFn>(host, REGISTER_HOOK_OFF)?;
    let mut orig_fn: *mut c_void = std::ptr::null_mut();
    let desc = ViseHookDesc {
        size: size_of::<ViseHookDesc>() as u32,
        flags: 0,
        target_rva: native_alert::PUSH_ALERT_RVA,
        detour: native_alert::push_alert_detour as *const () as *mut c_void,
        original: &raw mut orig_fn,
        expected: native_alert::PUSH_ALERT_EXPECTED.as_ptr(),
        expected_len: native_alert::PUSH_ALERT_EXPECTED.len() as u32,
        reserved: 0,
    };
    let mut hh = ViseHandle {
        id: 0,
        generation: 0,
    };
    // SAFETY: `host` is valid for registration, `desc` matches `vise_hook_desc_v1`, and
    // `orig_fn` is populated before the detour goes live.
    if unsafe { reg_hook((*host).ctx, &raw const desc, &raw mut hh) } == VISE_OK {
        native_alert::set_push_alert_hook(orig_fn);
        Some(hh)
    } else {
        None
    }
}

/// Removes every callback of the session from the host.
fn unregister_session(s: &HostSession) {
    let host = s.host as *const ViseHostHeader;
    crate::native_settings::shutdown();
    config::flush_pending_save();
    native_alert::shutdown();
    native_alert::clear_push_alert_hook();
    // SAFETY: `host` and all stored handles come from the session registered in
    // `vise_plugin_init` and are still valid during `vise_plugin_shutdown`.
    unsafe {
        if let Some(hook) = s.push_alert_hook {
            if let Some(unreg) = host_ptr::<ViseUnregisterHookFn>(host, UNREGISTER_HOOK_OFF) {
                let _ = unreg((*host).ctx, hook);
            }
        }
        if let Some(script) = s.script {
            if let Some(unreg) = host_ptr::<ViseUnregisterScriptFn>(host, UNREGISTER_SCRIPT_OFF) {
                let _ = unreg((*host).ctx, script);
            }
        }
        if let Some(entry) = s.settings_entry {
            if let Some(unreg) = host_ptr::<ViseUnregisterPauseEntryFn>(host, 192) {
                let _ = unreg((*host).ctx, entry);
            }
        }
        if let Some(entry) = s.pause_entry {
            if let Some(unreg) = host_ptr::<ViseUnregisterPauseEntryFn>(host, 192) {
                let _ = unreg((*host).ctx, entry);
            }
        }
        if let Some(key) = s.key {
            if let Some(unreg) = host_ptr::<ViseUnregisterKeyFn>(host, 176) {
                let _ = unreg((*host).ctx, key);
            }
        }
        if let Some(hud) = s.hud {
            if let Some(unreg) = host_ptr::<ViseUnregisterHudFn>(host, 160) {
                let _ = unreg((*host).ctx, hud);
            }
        }
        if let Some(unreg) = host_ptr::<ViseUnregisterTickFn>(host, 32) {
            let _ = unreg((*host).ctx, s.tick);
        }
    }
}

fn reset_session_state(join_bg: bool) {
    TARGET_IMAGE_RESOLVED.store(false, Ordering::Release);
    SCRIPT_FIBER_ACTIVE.store(false, Ordering::Release);
    HUD_ACTIVE.store(false, Ordering::Release);
    MODAL_OPEN.store(false, Ordering::Release);
    MODAL_VISIBLE.store(false, Ordering::Release);
    MODAL_OVER_NATIVE_ALERT.store(false, Ordering::Release);
    MODAL_CONFIRMING_UNSAVED.store(false, Ordering::Release);
    MODAL_RESTORE_ALERT_ON_CLOSE.store(false, Ordering::Release);
    PAUSE_ENTRY_DONE.store(false, Ordering::Release);
    SETTINGS_ENTRY_REGISTERED.store(false, Ordering::Release);
    close_closing_event();
    *MODAL_ANIM.lock().unwrap_or_else(PoisonError::into_inner) = ModalAnim::Hidden;
    *SAVE_FLOW.lock().unwrap_or_else(PoisonError::into_inner) = SaveFlow::new();
    SAVE_FLOW_ACTIVE.store(false, Ordering::Release);
    *TOAST_STATE.lock().unwrap_or_else(PoisonError::into_inner) = None;
    *VISE_TOAST_STATE
        .lock()
        .unwrap_or_else(PoisonError::into_inner) = None;
    *FEATURE_TOAST_STATE
        .lock()
        .unwrap_or_else(PoisonError::into_inner) = None;
    join_save_driver_thread(join_bg);
    update_check::shutdown(join_bg);
    quit_modal::join_prewarm_thread(join_bg);
    crate::cjk_text::reset();
    button_icons::reset();
    HUD_PREWARM_DONE.store(false, Ordering::Release);
    HUD_PREWARM
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .reset();
    CANVAS_ABI_WARN_LOGGED.store(false, Ordering::Release);
    LAST_KB_INPUT_MS.store(0, Ordering::Release);
    close_toast_board();
    REGISTERED_LABEL_LANG.store(u8::MAX, Ordering::Release);
    CJK_FONT_PREWARMED_LANG.store(u8::MAX, Ordering::Release);
    TICK_COUNT.store(0, Ordering::Release);
    LAST_TICK_MS.store(0, Ordering::Release);
    LAST_INI_POLL_MS.store(0, Ordering::Release);
    LAST_HUD_MS.store(0, Ordering::Release);
    SAVE_PENDING_RELEASE_MS.store(0, Ordering::Release);
    *SAVE_FAILED.lock().unwrap_or_else(PoisonError::into_inner) = None;
    SAVE_FAILED_VISIBLE.store(false, Ordering::Release);
    SAVE_FAILED_ONCE.store(false, Ordering::Release);
    PAUSE_SWAP_LOGGED.store(false, Ordering::Release);
    LANG_FAILURE_LOGGED.store(false, Ordering::Release);
    log::shutdown(join_bg);
    if join_bg {
        QUITTING.store(false, Ordering::Release);
        crate::reset_runtime_init();
    }
    busy_ring::reset();
}

/// VISE plugin shutdown entrypoint.
///
/// # Safety
/// `_host` may be null or a valid `ViseHostHeader` pointer provided by the VISE host on unload.
#[no_mangle]
pub unsafe extern "C" fn vise_plugin_shutdown(_host: *const ViseHostHeader) {
    SHUTTING_DOWN.store(true, Ordering::Release);
    let quitting = QUITTING.load(Ordering::Acquire);
    let join_bg = !quitting;

    // Unregister host callbacks first so no new `on_hud`/`on_tick`/`on_key` runs race teardown.
    let session = SESSION
        .get()
        .and_then(|m| m.lock().unwrap_or_else(PoisonError::into_inner).take());
    if let Some(s) = session {
        unregister_session(&s);
    }

    if join_bg {
        log::flush_buffered();
        feature_alert::flush_pending_seen();
        if let Some((ctx_addr, destroy_fn)) = LAST_CANVAS_DESTROY
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take()
        {
            let ctx = ctx_addr as *mut c_void;
            // SAFETY: VISE's `destroy_canvas` is mutex-serialized; releasing on hot-reload frees
            // global slots from VISE's 16-canvas cap.
            unsafe {
                button_icons::release_all(ctx, Some(destroy_fn));
                busy_ring::release(ctx, Some(destroy_fn));
                crate::bg_preview::release_gpu_canvas(ctx, Some(destroy_fn));
                crate::cjk_text::release_all(ctx, Some(destroy_fn));
            }
        }
    }

    crate::bg_preview::shutdown(join_bg);

    let restore_audio = quit_modal::should_restore_audio_on_shutdown(quitting);
    quit_modal::shutdown_audio(join_bg, restore_audio);
    quit_modal::join_helper_threads(join_bg);
    crate::game_input::stop(join_bg);
    crate::sony_hid::stop(join_bg);
    if join_bg {
        crate::set_host_info(None);
    }
    reset_session_state(join_bg);
}

#[cfg(test)]
mod closing_panel_tests {
    use super::*;

    #[test]
    fn a_panel_closed_by_the_game_takes_its_alert_along() {
        native_alert::pretend_answered();
        assert!(native_alert::is_open() && !native_alert::is_asking());
        close_modal_now();
        assert!(!native_alert::is_open());
    }

    #[test]
    fn the_alert_gives_way_only_when_the_game_stays_stopped() {
        assert!(!alert_holds_the_game(1_999, 0, 10_000));
        assert!(!alert_holds_the_game(5_000, 9_900, 10_000));
        assert!(alert_holds_the_game(2_000, 9_000, 10_000));
    }

    #[test]
    fn screen_is_covered_before_the_pause_menu_is_released() {
        assert!(CLOSING_FADE_S * 1000.0 < SAVE_RELEASE_DELAY_MS as f32);
    }

    #[test]
    fn unsaved_confirm_picks_safe_surface_for_every_host_hud_mode() {
        assert_eq!(
            select_unsaved_confirm_action(true, true),
            UnsavedConfirmAction::ModalOverDimmedAlert
        );
        assert_eq!(
            select_unsaved_confirm_action(true, false),
            UnsavedConfirmAction::ModalOverPauseMenu
        );
        assert_eq!(
            select_unsaved_confirm_action(false, true),
            UnsavedConfirmAction::NativeTwoButtonAlert
        );
        assert_eq!(
            select_unsaved_confirm_action(false, false),
            UnsavedConfirmAction::NativeTwoButtonAlert
        );
    }
}

#[cfg(test)]
mod toast_board_tests {
    use super::*;

    fn empty_board() -> ToastBoard {
        ToastBoard {
            version: 1,
            _pad: 0,
            high_prio_wait_until_ms: 0,
            entries: [ToastBoardEntry {
                active: 0,
                priority: 0,
                owner_key: 0,
                started_ms: 0,
                heartbeat_ms: 0,
                height_px: 0.0,
                _pad: 0,
            }; MAX_VISIBLE_TOASTS],
        }
    }

    #[test]
    fn board_caps_at_four_and_yields_to_waiting_update_alerts() {
        let mut b = empty_board();
        assert!(board_try_acquire_in(
            &mut b,
            100,
            1,
            TOAST_PRIO_FEATURE,
            80.0
        ));
        assert!(board_try_acquire_in(&mut b, 101, 2, TOAST_PRIO_MOD, 80.0));
        assert!(board_try_acquire_in(&mut b, 102, 3, TOAST_PRIO_MOD, 80.0));
        assert!(board_try_acquire_in(&mut b, 103, 4, TOAST_PRIO_MOD, 80.0));
        // 5th toast is deferred, and sets the high-priority reservation window.
        assert!(!board_try_acquire_in(
            &mut b,
            110,
            5,
            TOAST_PRIO_VISE,
            100.0
        ));
        board_release_in(&mut b, 1);
        // Feature alert yields while high-prio update alert is waiting.
        assert!(!board_try_acquire_in(
            &mut b,
            120,
            6,
            TOAST_PRIO_FEATURE,
            80.0
        ));
        // Update alert claims the freed slot immediately.
        assert!(board_try_acquire_in(&mut b, 125, 5, TOAST_PRIO_VISE, 100.0));
    }

    #[test]
    fn board_sanitizes_heights_and_expires_future_poisoned_heartbeats() {
        let mut b = empty_board();
        assert!(board_try_acquire_in(
            &mut b,
            5_000,
            1,
            TOAST_PRIO_VISE,
            f32::NAN
        ));
        assert!(board_try_acquire_in(
            &mut b,
            5_001,
            2,
            TOAST_PRIO_MOD,
            9_999.0
        ));
        assert!(board_try_acquire_in(
            &mut b,
            5_002,
            3,
            TOAST_PRIO_FEATURE,
            10.0
        ));

        // Direct shared-memory poisoning: non-finite / huge height and future heartbeat > now + 1000.
        b.entries[0].height_px = f32::INFINITY;
        b.entries[1].height_px = 50_000.0;
        let y3 = board_target_y_in(&mut b, 5_010, 3, 10.0, 100.0, 10.0);
        // Entry 0 (Inf -> 85.0) + gap (10) + Entry 1 (clamped 600.0) + gap (10) = 100 + 85 + 10 + 600 + 10 = 805.
        assert!((y3 - 805.0).abs() < 0.01, "expected 805.0, got {y3}");

        // Future heartbeat within +1000ms slop survives; > +1000ms is expired.
        b.entries[0].heartbeat_ms = 6_000;
        b.entries[1].heartbeat_ms = 6_001;
        assert!(board_expire_stale(&mut b, 5_000));
        assert_eq!(b.entries[0].active, 1);
        assert_eq!(b.entries[1].active, 0);
    }

    #[test]
    fn board_sorts_by_priority_uses_even_gaps_and_compacts_upward() {
        let mut b = empty_board();
        assert!(board_try_acquire_in(
            &mut b,
            10,
            10,
            TOAST_PRIO_FEATURE,
            80.0
        ));
        assert!(board_try_acquire_in(&mut b, 20, 20, TOAST_PRIO_VISE, 100.0));
        assert!(board_try_acquire_in(&mut b, 30, 30, TOAST_PRIO_MOD, 85.0));

        let base = 300.0;
        let gap = 12.0;
        assert_eq!(board_target_y_in(&mut b, 31, 20, 100.0, base, gap), 300.0);
        assert_eq!(board_target_y_in(&mut b, 31, 30, 85.0, base, gap), 412.0);
        assert_eq!(board_target_y_in(&mut b, 31, 10, 80.0, base, gap), 509.0);

        // Removing the top VISE toast compacts lower toasts straight upward.
        board_release_in(&mut b, 20);
        assert_eq!(board_target_y_in(&mut b, 32, 30, 85.0, base, gap), 300.0);
        assert_eq!(board_target_y_in(&mut b, 32, 10, 80.0, base, gap), 397.0);
    }

    #[test]
    fn board_expires_stale_heartbeats() {
        let mut b = empty_board();
        assert!(board_try_acquire_in(&mut b, 100, 1, TOAST_PRIO_MOD, 80.0));
        board_expire_stale(&mut b, 100 + TOAST_STALE_MS);
        assert_eq!(b.entries[0].active, 1);
        board_expire_stale(&mut b, 100 + TOAST_STALE_MS + 1);
        assert_eq!(b.entries[0].active, 0);
    }

    #[test]
    fn exiting_anim_preserves_confirmed_button_selection() {
        use super::ModalAnim;
        use crate::quit_modal::ModalButton;
        use std::time::Instant;

        let anim = ModalAnim::Exiting {
            started: Instant::now(),
            selected: ModalButton::QuitWithoutSaving,
        };
        match anim {
            ModalAnim::Exiting { selected, .. } => {
                assert_eq!(selected, ModalButton::QuitWithoutSaving);
            }
            _ => panic!("expected ModalAnim::Exiting"),
        }
    }

    fn make_test_pause_desc() -> VisePauseEntryDesc {
        unsafe extern "C" fn dummy_select(_: *mut c_void, _: ViseHandle) -> i32 {
            VISE_OK
        }
        VisePauseEntryDesc {
            size: size_of::<VisePauseEntryDesc>() as u32,
            flags: 0,
            label: static_view("Quit Game"),
            on_select: dummy_select,
            on_command: None,
            user: core::ptr::null_mut(),
            icon_kind: VISE_PAUSE_ICON_STOCK,
            icon_index: VISE_PAUSE_ICON_QUIT,
            icon_key: 0,
        }
    }

    #[test]
    fn pause_entry_prefers_top_level_with_quit_icon() {
        let mut desc = make_test_pause_desc();
        let mut attempts = Vec::new();
        let st = register_pause_entry_with_fallback(&mut desc, |d| {
            attempts.push((d.flags, d.icon_index));
            VISE_OK
        });
        assert_eq!(st, VISE_OK);
        assert_eq!(
            attempts,
            vec![(VISE_PAUSE_ENTRY_FLAG_TOP_LEVEL, VISE_PAUSE_ICON_QUIT)]
        );
    }

    #[test]
    fn pause_entry_falls_back_when_top_level_or_quit_icon_rejected() {
        let mut desc = make_test_pause_desc();
        let mut attempts = Vec::new();
        let st = register_pause_entry_with_fallback(&mut desc, |d| {
            attempts.push((d.flags, d.icon_index));
            if d.flags != 0 {
                VISE_ERR_INVALID_ARG
            } else {
                VISE_OK
            }
        });
        assert_eq!(st, VISE_OK);
        assert_eq!(
            attempts,
            vec![
                (VISE_PAUSE_ENTRY_FLAG_TOP_LEVEL, VISE_PAUSE_ICON_QUIT),
                (0, VISE_PAUSE_ICON_QUIT),
            ]
        );

        let mut desc2 = make_test_pause_desc();
        let mut attempts2 = Vec::new();
        let st2 = register_pause_entry_with_fallback(&mut desc2, |d| {
            attempts2.push((d.flags, d.icon_index));
            if d.flags == 0 && d.icon_index == VISE_PAUSE_ICON_GAME {
                VISE_OK
            } else {
                VISE_ERR_NOT_SUPPORTED
            }
        });
        assert_eq!(st2, VISE_OK);
        assert_eq!(
            attempts2,
            vec![
                (VISE_PAUSE_ENTRY_FLAG_TOP_LEVEL, VISE_PAUSE_ICON_QUIT),
                (0, VISE_PAUSE_ICON_QUIT),
                (0, VISE_PAUSE_ICON_GAME),
            ]
        );
    }

    #[test]
    fn pause_entry_stops_on_non_compat_error() {
        let mut desc = make_test_pause_desc();
        let mut attempts = Vec::new();
        let st = register_pause_entry_with_fallback(&mut desc, |d| {
            attempts.push((d.flags, d.icon_index));
            VISE_ERR_ALREADY_REGISTERED
        });
        assert_eq!(st, VISE_ERR_ALREADY_REGISTERED);
        assert_eq!(attempts.len(), 1);
    }

    #[test]
    fn hud_drawing_staleness_window() {
        assert!(!is_hud_drawing_at(0, 500));
        assert!(is_hud_drawing_at(1_000, 1_000));
        assert!(is_hud_drawing_at(1_000, 1_000 + HUD_STALE_MS - 1));
        assert!(!is_hud_drawing_at(1_000, 1_000 + HUD_STALE_MS));
    }

    #[test]
    fn select_pause_action_handles_overlay_and_no_overlay_paths() {
        use super::PauseSelectAction;

        // With working overlay: normal confirmation modal unless skip_confirmation is on.
        assert_eq!(
            select_pause_action(true, false, true, false),
            PauseSelectAction::ShowModal
        );
        assert_eq!(
            select_pause_action(true, true, true, false),
            PauseSelectAction::SaveAndQuit
        );
        assert_eq!(
            select_pause_action(true, true, false, false),
            PauseSelectAction::QuitWithoutSaving
        );
        // After a refused save with overlay, show the modal even with skip_confirmation.
        assert_eq!(
            select_pause_action(true, true, true, true),
            PauseSelectAction::ShowModal
        );

        // Without overlay: never open an unseen modal; save on first press, quit without
        // saving on the second press after a refused save.
        assert_eq!(
            select_pause_action(false, false, true, false),
            PauseSelectAction::SaveAndQuit
        );
        assert_eq!(
            select_pause_action(false, false, true, true),
            PauseSelectAction::QuitWithoutSaving
        );
        assert_eq!(
            select_pause_action(false, false, false, false),
            PauseSelectAction::QuitWithoutSaving
        );
    }

    #[test]
    fn opening_device_mode_and_key_modifier_filters() {
        // Explicit keyboard/mouse press on open overrides a connected idle controller.
        assert!(!resolve_opening_gamepad_mode(
            false, false, false, true, true, false
        ));
        assert!(!resolve_opening_gamepad_mode(
            true, true, false, true, true, false
        ));
        // Recent keyboard press (< 600 ms) also opens in keyboard mode even if Enter was released.
        assert!(!resolve_opening_gamepad_mode(
            true, true, false, true, false, true
        ));
        // Explicit gamepad button held on open switches back from keyboard mode immediately.
        assert!(resolve_opening_gamepad_mode(
            true, false, true, true, false, false
        ));
        // Controller connected with no recent keyboard/mouse input opens in gamepad mode even if
        // A/Cross was already released before on_pause_select ran and prior mode was keyboard.
        assert!(resolve_opening_gamepad_mode(
            true, false, false, true, false, false
        ));
        // With neither held on first open, falls back to whether a controller is connected.
        assert!(resolve_opening_gamepad_mode(
            false, false, false, true, false, false
        ));
        assert!(!resolve_opening_gamepad_mode(
            false, false, false, false, false, false
        ));

        // Key callback ignores key-up, auto-repeat, Ctrl, and Alt (e.g. Alt+Enter fullscreen).
        assert!(should_handle_key_event(1, 0, true));
        assert!(!should_handle_key_event(0, 0, true));
        assert!(!should_handle_key_event(1, 0, false));
        assert!(!should_handle_key_event(1, VISE_KEY_MOD_REPEAT, true));
        assert!(!should_handle_key_event(1, VISE_KEY_MOD_ALT, true));
        assert!(!should_handle_key_event(1, VISE_KEY_MOD_CTRL, true));
    }

    #[test]
    fn pause_select_reentry_guard_and_immediate_first_frame_fade() {
        // Already-open, still-visible, quitting, or cooldown selects are ignored.
        assert!(should_ignore_pause_select(true, false, false, 0, 1000));
        assert!(should_ignore_pause_select(false, true, false, 0, 1000));
        assert!(should_ignore_pause_select(false, false, true, 0, 1000));
        assert!(should_ignore_pause_select(false, false, false, 900, 1000));
        assert!(!should_ignore_pause_select(false, false, false, 0, 1000));
        assert!(!should_ignore_pause_select(
            false,
            false,
            false,
            500,
            500 + REOPEN_COOLDOWN_MS
        ));

        // First rendered frame at t=0 is immediately visible instead of alpha=0.
        let p0 = modal_fade_in_progress(0.0);
        assert!(p0 > 0.25 && p0 < 0.5);
        assert!((modal_fade_in_progress(MODAL_FADE_IN_S) - 1.0).abs() < 1e-6);

        // A stray script tick right after opening never immediately blinks the modal shut.
        assert!(!should_tick_close_modal(true, false, false, 1_000, 1_100));
        assert!(should_tick_close_modal(
            true,
            false,
            false,
            1_000,
            1_000 + MODAL_TICK_CLOSE_GRACE_MS
        ));
    }

    #[test]
    fn hud_prewarm_paces_bold_font_input_and_active_icons_across_idle_frames() {
        let mut st = HudPrewarmState::new();
        // Paused while modal is visible or quitting.
        assert_eq!(st.next_action(true, false), None);
        assert_eq!(st.next_action(false, true), None);

        // Waits two initial frames before warming the bold font atlas.
        assert_eq!(st.next_action(false, false), None);
        assert_eq!(st.next_action(false, false), None);
        assert_eq!(
            st.next_action(false, false),
            Some(HudPrewarmAction::BoldFont)
        );

        // Waits two frames for the host font atlas rebuild, then probes live input.
        assert_eq!(st.next_action(false, false), None);
        assert_eq!(st.next_action(false, false), None);
        assert_eq!(st.next_action(false, false), Some(HudPrewarmAction::Input));

        // Pre-warms only the two active prompt icons, one per frame.
        st.set_device(true, quit_modal::GamepadKind::Xbox);
        assert_eq!(
            st.next_action(false, false),
            Some(HudPrewarmAction::Icon(IconId::XboxA))
        );
        assert!(!st.is_done());
        assert_eq!(
            st.next_action(false, false),
            Some(HudPrewarmAction::Icon(IconId::XboxB))
        );
        assert!(st.is_done());
        assert_eq!(st.next_action(false, false), None);

        // Keyboard fallback selects Enter and Esc.
        assert_eq!(
            prompt_icons_for_device(false, quit_modal::GamepadKind::Xbox),
            (IconId::KeyEnter, "Enter", IconId::KeyEsc, "Esc")
        );
        assert_eq!(
            prompt_icons_for_device(true, quit_modal::GamepadKind::PlayStation),
            (IconId::PsCross, "X", IconId::PsCircle, "O")
        );
    }

    #[test]
    fn draw_view_and_host_ptr_safely_handle_truncated_abi_and_null_slots() {
        unsafe extern "C" fn noop_rect(
            _: *mut c_void,
            _: f32,
            _: f32,
            _: f32,
            _: f32,
            _: f32,
            _: f32,
            _: f32,
            _: f32,
            _: f32,
        ) {
        }
        unsafe extern "C" fn noop_outline(
            _: *mut c_void,
            _: f32,
            _: f32,
            _: f32,
            _: f32,
            _: f32,
            _: f32,
            _: f32,
            _: f32,
            _: f32,
            _: f32,
        ) {
        }
        unsafe extern "C" fn noop_text(
            _: *mut c_void,
            _: f32,
            _: f32,
            _: ViseStrView,
            _: f32,
            _: f32,
            _: f32,
            _: f32,
            _: f32,
            _: i32,
        ) {
        }
        unsafe extern "C" fn noop_measure(
            _: *mut c_void,
            _: ViseStrView,
            _: f32,
            _: *mut f32,
            _: *mut f32,
        ) {
        }
        #[repr(C)]
        struct FakeHost {
            hdr: ViseHostHeader,
            slot_16: usize,
        }

        // Simulate a 64-byte ABI 1.4 stack struct (no ABI 1.8/1.10 tail fields).
        let base_sz = std::mem::offset_of!(ViseDrawApi, measure_text) + size_of::<usize>();
        let mut raw = ViseDrawApi {
            size: base_sz as u32,
            reserved: 0,
            ctx: std::ptr::null_mut(),
            viewport_width: 1920.0,
            viewport_height: 1080.0,
            draw_rect: Some(noop_rect),
            draw_rect_outline: Some(noop_outline),
            draw_line: None,
            draw_text: Some(noop_text),
            measure_text: Some(noop_measure),
            draw_text_px: None,
            measure_text_px: None,
            draw_rect_gradient: None,
            push_clip_rect: None,
            pop_clip_rect: None,
            create_canvas: None,
            update_canvas: None,
            draw_canvas: None,
            destroy_canvas: None,
        };
        // SAFETY: `raw` is initialized up through `measure_text` (`base_sz` bytes).
        let view = unsafe { DrawView::from_raw(&raw const raw) }.expect("valid ABI 1.4 draw view");
        assert!(view.draw_text_px.is_none());
        assert!(view.create_canvas.is_none());
        assert!(!has_abi_110_canvas(&view));

        // Null optional slot in host table must return None rather than reading null as fn.
        let fake = FakeHost {
            hdr: ViseHostHeader {
                size: size_of::<FakeHost>() as u32,
                abi_major: 1,
                abi_minor: 9,
                ctx: std::ptr::null_mut(),
            },
            slot_16: 0,
        };
        assert!(host_ptr::<ViseLogFn>(&raw const fake.hdr, 16).is_none());
        raw.size = 16;
        // SAFETY: `raw` has a valid `size` header field (`16 < base_sz`).
        assert!(unsafe { DrawView::from_raw(&raw const raw) }.is_none());
    }

    #[test]
    fn restore_alert_on_modal_cancel_requires_dimmed_unsaved_modal_and_hud_tls() {
        assert!(should_restore_alert_on_modal_cancel(true, true, true));
        assert!(!should_restore_alert_on_modal_cancel(false, true, true));
        assert!(!should_restore_alert_on_modal_cancel(true, false, true));
        assert!(!should_restore_alert_on_modal_cancel(true, true, false));
    }

    #[test]
    fn unified_backdrop_requires_drawing_hud_with_title_tls() {
        assert!(should_use_unified_backdrop(true, true));
        assert!(!should_use_unified_backdrop(false, true));
        assert!(!should_use_unified_backdrop(true, false));
        assert!(!should_use_unified_backdrop(false, false));
    }

    #[test]
    fn pause_label_resync_preserves_settings_entry_registration() {
        let mut pause = Some(ViseHandle {
            id: 1,
            generation: 1,
        });
        let settings = Some(ViseHandle {
            id: 2,
            generation: 1,
        });
        assert!(clear_pause_entry_for_resync(&mut pause, settings));
        assert!(pause.is_none());

        let mut pause_only = Some(ViseHandle {
            id: 3,
            generation: 1,
        });
        assert!(!clear_pause_entry_for_resync(&mut pause_only, None));
        assert!(pause_only.is_none());
    }

    #[test]
    fn show_hud_hint_clamps_title_and_body_to_255_bytes() {
        struct Captured {
            title: String,
            body: String,
        }
        unsafe extern "C" fn capture_invoke(
            ctx: *mut c_void,
            hash: u64,
            native_ctx: *mut ViseNativeCtx,
        ) -> i32 {
            assert_eq!(hash, VISE_SHOW_HINT_HASH);
            // SAFETY: test passes valid pointers to `Captured` and `ViseNativeCtx` containing C strings.
            unsafe {
                let out = &mut *ctx.cast::<Captured>();
                let nctx = &mut *native_ctx;
                let title_c = std::ffi::CStr::from_ptr(nctx.args[0] as *const i8);
                let body_c = std::ffi::CStr::from_ptr(nctx.args[1] as *const i8);
                out.title = title_c.to_str().unwrap().to_string();
                out.body = body_c.to_str().unwrap().to_string();
                nctx.return_count = 1;
                nctx.returns[0] = 1;
            }
            VISE_OK
        }

        let mut captured = Captured {
            title: String::new(),
            body: String::new(),
        };
        let host = ViseHostHeader {
            size: size_of::<ViseHostHeader>() as u32,
            abi_major: 1,
            abi_minor: 10,
            ctx: (&raw mut captured).cast::<c_void>(),
        };
        let long_title = "测".repeat(120); // 360 bytes UTF-8
        let long_body = "x".repeat(400);
        // SAFETY: `host` points to valid test state and `capture_invoke` matches `ViseInvokeNativeFn`.
        let ok = unsafe {
            show_hud_hint(
                &raw const host,
                capture_invoke,
                &long_title,
                &long_body,
                5.0,
            )
        };
        assert!(ok);
        assert!(captured.title.len() <= 255);
        assert_eq!(captured.title.len(), 255);
        assert_eq!(captured.body.len(), 255);
    }

    #[test]
    fn vise_host_info_v1_layout_matches_abi_112() {
        assert_eq!(HOST_INFO_OFF, 240);
        assert_eq!(size_of::<ViseHostInfoV1>(), 168);
        assert_eq!(std::mem::offset_of!(ViseHostInfoV1, version), 8);
        assert_eq!(std::mem::offset_of!(ViseHostInfoV1, runner_root), 24);
        assert_eq!(std::mem::offset_of!(ViseHostInfoV1, game_dir), 40);
        assert_eq!(std::mem::offset_of!(ViseHostInfoV1, feature_count), 160);

        // SAFETY: POD struct initialized with valid static UTF-8 views.
        let mut raw: ViseHostInfoV1 = unsafe { std::mem::zeroed() };
        raw.size = size_of::<ViseHostInfoV1>() as u32;
        raw.version = static_view("1.3.0");
        raw.runner_root = static_view(r"D:\runner");
        raw.game_dir = static_view(r"D:\game");
        let snap = snapshot_from_raw_host_info(&raw).expect("valid ABI 1.12 snapshot");
        assert_eq!(snap.version.as_deref(), Some("1.3.0"));
        assert_eq!(
            snap.runner_root.as_deref(),
            Some(std::path::Path::new(r"D:\runner"))
        );
        assert_eq!(
            snap.game_dir.as_deref(),
            Some(std::path::Path::new(r"D:\game"))
        );
    }
}
