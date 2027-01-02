//! Lazy background thumbnail loader and single-slot GPU canvas manager for the live exit-background
//! preview card shown in the native VISE Settings page.
//!
//! Zero disk I/O or texture decoding ever happens on `on_hud`. Thumbnails are decoded on demand
//! from the player's own `data\ttdb\ui\ttdb_ui.ttpf` on a single lazily spawned worker thread,
//! cached in CPU RAM, and uploaded to at most one live VISE GPU canvas (released immediately when
//! the preview fades out) so we stay well within VISE's process-wide 16-canvas budget.

use std::collections::HashSet;
use std::ffi::{c_void, OsString};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::thread::JoinHandle;

use crate::bg_ttpf::{ThumbnailRgba, TtpfStore};
use crate::button_icons::{CanvasApi, DestroyCanvasFn};
use crate::config;
use crate::log;
use crate::native_alert::{self, MAX_BACKGROUND_COUNT};

const BG_COUNT: usize = MAX_BACKGROUND_COUNT as usize;
const FADE_IN_MS: f32 = 140.0;
const FADE_OUT_MS: f32 = 160.0;
const MAX_GPU_FAILURES: u8 = 4;

/// Pixel rectangle in viewport coordinates.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

/// Complete layout geometry for the right-hand preview card.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PreviewCardLayout {
    pub card: Rect,
    pub header_y: f32,
    pub title_x: f32,
    pub index_x: f32,
    pub title_size_px: f32,
    pub image_well: Rect,
    pub image_dest: Rect,
    pub footer_y: f32,
    pub badge_dot: Rect,
    pub badge_text_x: f32,
    pub badge_size_px: f32,
}

/// Snapshot prepared on `on_hud` for rendering the preview card on this frame.
pub struct PreviewFrame {
    pub bg: u8,
    pub alpha: f32,
    pub in_pool: bool,
    pub thumb: Option<Arc<ThumbnailRgba>>,
    pub loading: bool,
}

#[derive(Clone)]
enum CacheSlot {
    Empty,
    Loading,
    Ready(Arc<ThumbnailRgba>),
    Failed,
}

struct WorkerShared {
    stop: bool,
    desired_bg: Option<u8>,
    store_unavailable: bool,
    search_roots: Vec<PathBuf>,
    slots: [CacheSlot; BG_COUNT],
}

impl WorkerShared {
    const fn new() -> Self {
        Self {
            stop: false,
            desired_bg: None,
            store_unavailable: false,
            search_roots: Vec::new(),
            slots: [const { CacheSlot::Empty }; BG_COUNT],
        }
    }
}

struct WorkerState {
    shared: Arc<(Mutex<WorkerShared>, Condvar)>,
    thread: Option<JoinHandle<()>>,
}

struct FadeState {
    last_bg: u8,
    alpha: f32,
    last_ms: u64,
}

impl FadeState {
    const fn new() -> Self {
        Self {
            last_bg: 0,
            alpha: 0.0,
            last_ms: 0,
        }
    }

    fn step(&mut self, hovered_bg: Option<u8>, now_ms: u64) -> Option<(u8, f32)> {
        let dt_ms = if self.last_ms == 0 {
            16.0
        } else {
            now_ms.saturating_sub(self.last_ms).min(100) as f32
        };
        self.last_ms = now_ms;

        if let Some(bg) = hovered_bg.filter(|&b| (1..=MAX_BACKGROUND_COUNT).contains(&b)) {
            self.last_bg = bg;
            self.alpha = (self.alpha + dt_ms / FADE_IN_MS).clamp(0.0, 1.0);
            Some((bg, ease_out_cubic(self.alpha)))
        } else if self.last_bg != 0 && self.alpha > 0.0 {
            self.alpha = (self.alpha - dt_ms / FADE_OUT_MS).max(0.0);
            if self.alpha <= 0.001 {
                self.alpha = 0.0;
                self.last_bg = 0;
                None
            } else {
                Some((self.last_bg, ease_out_cubic(self.alpha)))
            }
        } else {
            self.alpha = 0.0;
            self.last_bg = 0;
            None
        }
    }
}

fn ease_out_cubic(t: f32) -> f32 {
    let inv = 1.0 - t.clamp(0.0, 1.0);
    1.0 - inv * inv * inv
}

struct GpuPreviewSlot {
    ctx_key: usize,
    ctx_set: bool,
    canvas_id: u32,
    width: u32,
    height: u32,
    uploaded_bg: u8,
    failed_attempts: u8,
}

impl GpuPreviewSlot {
    const fn new() -> Self {
        Self {
            ctx_key: 0,
            ctx_set: false,
            canvas_id: 0,
            width: 0,
            height: 0,
            uploaded_bg: 0,
            failed_attempts: 0,
        }
    }
}

static WORKER: Mutex<Option<WorkerState>> = Mutex::new(None);
static PLUGIN_DIR: Mutex<Option<PathBuf>> = Mutex::new(None);
static FADE: Mutex<FadeState> = Mutex::new(FadeState::new());
static GPU_SLOT: Mutex<GpuPreviewSlot> = Mutex::new(GpuPreviewSlot::new());

/// Records the plugin directory for runner-agnostic `ttdb_ui.ttpf` discovery.
pub(crate) fn init(plugin_dir: Option<&Path>) {
    let mut dir = PLUGIN_DIR.lock().unwrap_or_else(PoisonError::into_inner);
    *dir = plugin_dir.map(Path::to_path_buf);
}

/// Pure: builds the ordered list of candidate `ttdb_ui.ttpf` locations from base roots.
///
/// Checks `<root>\data\ttdb\ui\ttdb_ui.ttpf` across up to 4 ancestors of each root as well as
/// immediate child directories (covering layouts where the executable or plugins directory lives
/// in a sibling folder next to the game data directory).
pub(crate) fn find_ttpf_in_roots(roots: &[PathBuf]) -> Option<PathBuf> {
    let rel = Path::new("data")
        .join("ttdb")
        .join("ui")
        .join("ttdb_ui.ttpf");
    let mut visited = HashSet::new();
    let mut dirs_to_check = Vec::new();

    for root in roots {
        let mut cur = Some(root.as_path());
        for _ in 0..=4 {
            let Some(dir) = cur else {
                break;
            };
            if visited.insert(dir.to_path_buf()) {
                dirs_to_check.push(dir.to_path_buf());
            }
            cur = dir.parent();
        }
    }

    // First pass: direct `<dir>\data\ttdb\ui\ttdb_ui.ttpf`.
    for dir in &dirs_to_check {
        let candidate = dir.join(&rel);
        if candidate.is_file() {
            return Some(candidate);
        }
    }

    // Second pass: one-level child `<dir>\*\data\ttdb\ui\ttdb_ui.ttpf`.
    for dir in &dirs_to_check {
        let Ok(entries) = std::fs::read_dir(dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_dir() {
                continue;
            }
            let candidate = path.join(&rel);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }

    None
}

fn push_unique_root(roots: &mut Vec<PathBuf>, dir: PathBuf) {
    if !dir.as_os_str().is_empty() && !roots.contains(&dir) {
        roots.push(dir);
    }
}

/// Pure: extracts candidate game directories from environment variables without hardcoding any
/// runner-specific names. Prioritizes `VISE_GAME_DIR`, then any `*_GAME_DIR` directly and any
/// `*_GAME_EXE` via its parent directory.
pub(crate) fn collect_env_game_roots<I>(vars: I) -> Vec<PathBuf>
where
    I: IntoIterator<Item = (OsString, OsString)>,
{
    let mut vise_primary = Vec::new();
    let mut others = Vec::new();
    for (k, v) in vars {
        let Some(key) = k.to_str() else {
            continue;
        };
        let val = v.to_string_lossy();
        let trimmed = val.trim();
        if trimmed.is_empty() {
            continue;
        }
        if key.eq_ignore_ascii_case("VISE_GAME_DIR") {
            push_unique_root(&mut vise_primary, PathBuf::from(trimmed));
        } else if key.len() > 9 && key[key.len() - 9..].eq_ignore_ascii_case("_GAME_DIR") {
            push_unique_root(&mut others, PathBuf::from(trimmed));
        } else if key.len() > 9 && key[key.len() - 9..].eq_ignore_ascii_case("_GAME_EXE") {
            if let Some(parent) = Path::new(trimmed).parent() {
                push_unique_root(&mut others, parent.to_path_buf());
            }
        }
    }
    for dir in others {
        push_unique_root(&mut vise_primary, dir);
    }
    vise_primary
}

/// Pure: reads a single-line `game-dir.txt` path hint from `dir` when present.
pub(crate) fn read_game_dir_hint(dir: &Path) -> Option<PathBuf> {
    let text = crate::read_bounded_utf8(&dir.join("game-dir.txt"), 4096).ok()?;
    let line = text
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty() && !l.starts_with('#'))?;
    Some(PathBuf::from(line))
}

fn collect_search_roots() -> Vec<PathBuf> {
    let mut roots = Vec::new();
    let host_info = crate::host_info_snapshot();
    if let Some(game_dir) = host_info.as_ref().and_then(|i| i.game_dir.clone()) {
        push_unique_root(&mut roots, game_dir);
    }
    for env_root in collect_env_game_roots(std::env::vars_os()) {
        push_unique_root(&mut roots, env_root);
    }

    let runner_root = host_info.and_then(|i| i.runner_root);
    let core_dir = crate::update_check::loaded_vise_core_dir();
    let plugin_dir = PLUGIN_DIR
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone();
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf));

    let mut hint_bases = Vec::new();
    if let Some(r) = runner_root.clone() {
        push_unique_root(&mut hint_bases, r);
    }
    if let Some(c) = core_dir.clone() {
        push_unique_root(&mut hint_bases, c);
    }
    if let Some(p) = plugin_dir.as_deref() {
        for anc in p.ancestors().take(4) {
            push_unique_root(&mut hint_bases, anc.to_path_buf());
        }
    }
    if let Some(e) = exe_dir.clone() {
        push_unique_root(&mut hint_bases, e);
    }
    for base in &hint_bases {
        if let Some(hinted) = read_game_dir_hint(base) {
            push_unique_root(&mut roots, hinted);
        }
    }

    if let Some(r) = runner_root {
        push_unique_root(&mut roots, r);
    }
    if let Some(c) = core_dir {
        push_unique_root(&mut roots, c);
    }
    if let Some(p) = plugin_dir {
        push_unique_root(&mut roots, p);
    }
    if let Some(e) = exe_dir {
        push_unique_root(&mut roots, e);
    }
    if let Ok(cwd) = std::env::current_dir() {
        push_unique_root(&mut roots, cwd);
    }
    roots
}

/// Pure: returns the `(top_rgb, bottom_rgb)` vertical backdrop gradient matching how the game's
/// full-screen alert colors the canvas behind each silhouette family (pink, coastal blue, purple).
pub(crate) const fn backdrop_gradient_for_bg(bg: u8) -> ([f32; 3], [f32; 3]) {
    match bg {
        // Pink-magenta backdrops (Barbed-Wire Fence, Palm Trees Pink, Heels & Cash).
        1..=3 => ([0.780, 0.400, 0.580], [0.460, 0.215, 0.380]),
        // Coastal teal-to-navy backdrops matching the game's blue alert screen (4..=6, 20).
        4..=6 | 20 => ([0.153, 0.396, 0.494], [0.157, 0.227, 0.369]),
        // Deep purple backdrops matching the game's pink/purple alert theme (7..=19).
        _ => ([0.620, 0.350, 0.560], [0.330, 0.190, 0.380]),
    }
}

/// Pure: fits an image of size `(img_w, img_h)` inside `well` right-aligned (matching the game's
/// right-anchored alert backdrop framing). Portrait `1024x2048` textures (`img_h > img_w`) are
/// stored 2x horizontally compressed in `ttdb_ui.ttpf`, so their display width is doubled back to
/// natural `1:1` proportions before fitting.
pub(crate) fn fit_aspect_rect(well: Rect, img_w: u32, img_h: u32) -> Rect {
    if img_w == 0 || img_h == 0 || well.w <= 0.0 || well.h <= 0.0 {
        return well;
    }
    let iw = if img_h > img_w {
        (img_w as f32) * 2.0
    } else {
        img_w as f32
    };
    let ih = img_h as f32;
    let scale = (well.w / iw).min(well.h / ih);
    let dw = (iw * scale).round().max(1.0);
    let dh = (ih * scale).round().max(1.0);
    Rect {
        x: (well.x + well.w - dw).round(),
        y: (well.y + (well.h - dh) * 0.5).round(),
        w: dw,
        h: dh,
    }
}

/// Pure: computes the right-hand preview card layout aligned beneath VISE's right-column setting
/// description (`x ≈ 61.4%..95.5%`, `y ≈ 43%..82%`) so it never overlaps the hint text above or
/// the bottom prompt bar below.
pub(crate) fn compute_card_layout(
    vp_w: f32,
    vp_h: f32,
    img_w: u32,
    img_h: u32,
) -> PreviewCardLayout {
    let scale = (vp_h / 1080.0).clamp(0.65, 2.0);
    let pad = (14.0 * scale).round();
    let header_h = (34.0 * scale).round();
    let footer_h = (30.0 * scale).round();
    let col_left = (vp_w * 0.614).round();
    let right_margin = (vp_w * 0.045).max(24.0 * scale).round();
    let avail_w = (vp_w - right_margin - col_left).max(260.0 * scale);
    let card_w = avail_w.clamp(300.0 * scale, 680.0 * scale).round();
    let well_w = (card_w - pad * 2.0).max(160.0);
    let well_h = (well_w * 0.50)
        .clamp(140.0 * scale, (vp_h * 0.34).max(150.0))
        .round();
    let card_h = pad + header_h + well_h + footer_h + pad;
    let card_x = col_left
        .min((vp_w - right_margin - card_w).max(vp_w * 0.54))
        .round();
    let bottom_clearance = (92.0 * scale).round();
    let max_y = (vp_h - card_h - bottom_clearance).max(24.0);
    let card_y = (vp_h * 0.43).min(max_y).round();

    let image_well = Rect {
        x: card_x + pad,
        y: card_y + pad + header_h,
        w: well_w,
        h: well_h,
    };
    let image_dest = fit_aspect_rect(image_well, img_w, img_h);
    let dot_sz = (10.0 * scale).round().max(6.0);
    let footer_top = image_well.y + image_well.h + (8.0 * scale).round();

    PreviewCardLayout {
        card: Rect {
            x: card_x,
            y: card_y,
            w: card_w,
            h: card_h,
        },
        header_y: card_y + pad + (4.0 * scale).round(),
        title_x: card_x + pad,
        index_x: card_x + card_w - pad,
        title_size_px: (20.0 * scale).round().clamp(14.0, 34.0),
        image_well,
        image_dest,
        footer_y: footer_top,
        badge_dot: Rect {
            x: card_x + pad,
            y: footer_top + (5.0 * scale).round(),
            w: dot_sz,
            h: dot_sz,
        },
        badge_text_x: card_x + pad + dot_sz + (8.0 * scale).round(),
        badge_size_px: (15.0 * scale).round().clamp(12.0, 26.0),
    }
}

fn ensure_worker_started() -> Option<Arc<(Mutex<WorkerShared>, Condvar)>> {
    let mut guard = WORKER.try_lock().ok()?;
    if let Some(state) = guard.as_ref() {
        return Some(Arc::clone(&state.shared));
    }
    let mut init_shared = WorkerShared::new();
    init_shared.search_roots = collect_search_roots();
    let shared = Arc::new((Mutex::new(init_shared), Condvar::new()));
    let worker_shared = Arc::clone(&shared);
    let handle = std::thread::Builder::new()
        .name("nq-bg-preview".to_string())
        .spawn(move || worker_loop(&worker_shared))
        .ok()?;
    *guard = Some(WorkerState {
        shared: Arc::clone(&shared),
        thread: Some(handle),
    });
    Some(shared)
}

fn worker_loop(shared: &(Mutex<WorkerShared>, Condvar)) {
    let (mu, cv) = shared;
    let mut store: Option<TtpfStore> = None;
    let mut tried_open = false;

    loop {
        let (bg, roots) = {
            let mut st = mu.lock().unwrap_or_else(PoisonError::into_inner);
            while !st.stop && st.desired_bg.is_none() {
                st = cv.wait(st).unwrap_or_else(PoisonError::into_inner);
            }
            if st.stop {
                return;
            }
            let next_bg = st.desired_bg.take();
            let roots = if tried_open {
                Vec::new()
            } else {
                st.search_roots.clone()
            };
            (next_bg, roots)
        };

        let Some(bg) = bg else {
            continue;
        };
        if !tried_open {
            tried_open = true;
            store = open_ui_store(&roots);
            if store.is_none() {
                let mut st = mu.lock().unwrap_or_else(PoisonError::into_inner);
                st.store_unavailable = true;
                st.slots.fill(CacheSlot::Failed);
                continue;
            }
        }

        let Some(active_store) = store.as_mut() else {
            continue;
        };
        let decoded = native_alert::background_tex64(bg)
            .ok_or("unknown background index")
            .and_then(|key| active_store.decode_thumbnail(key));

        let idx = usize::from(bg.saturating_sub(1));
        let mut st = mu.lock().unwrap_or_else(PoisonError::into_inner);
        if idx < st.slots.len() {
            match decoded {
                Ok(thumb) => st.slots[idx] = CacheSlot::Ready(Arc::new(thumb)),
                Err(why) => {
                    log::line_nonblocking(&format!(
                        "NativeQuit: background #{bg} preview decode failed: {why}"
                    ));
                    st.slots[idx] = CacheSlot::Failed;
                }
            }
        }
    }
}

fn open_ui_store(roots: &[PathBuf]) -> Option<TtpfStore> {
    let Some(path) = find_ttpf_in_roots(roots) else {
        log::line_nonblocking("NativeQuit: ttdb_ui.ttpf not found; live previews unavailable");
        return None;
    };
    match TtpfStore::open(&path) {
        Ok(store) => {
            log::line_nonblocking("NativeQuit: opened ttdb_ui.ttpf for background previews");
            Some(store)
        }
        Err(why) => {
            log::line_nonblocking(&format!(
                "NativeQuit: failed to open ttdb_ui.ttpf ({why}); live previews unavailable"
            ));
            None
        }
    }
}

fn query_or_request_thumbnail(bg: u8) -> (Option<Arc<ThumbnailRgba>>, bool) {
    let idx = usize::from(bg.saturating_sub(1));
    if idx >= BG_COUNT {
        return (None, false);
    }
    let Some(shared) = ensure_worker_started() else {
        return (None, false);
    };
    let (mu, cv) = &*shared;
    let Ok(mut st) = mu.try_lock() else {
        return (None, true);
    };
    if st.store_unavailable {
        return (None, false);
    }
    match &st.slots[idx] {
        CacheSlot::Ready(thumb) => (Some(Arc::clone(thumb)), false),
        CacheSlot::Failed => (None, false),
        CacheSlot::Loading => {
            st.desired_bg = Some(bg);
            cv.notify_one();
            (None, true)
        }
        CacheSlot::Empty => {
            st.slots[idx] = CacheSlot::Loading;
            st.desired_bg = Some(bg);
            cv.notify_one();
            (None, true)
        }
    }
}

/// Steps fade state and queries cached thumbnails for `on_hud` without blocking.
///
/// Returns `None` once the preview is fully hidden (callers should then release the single GPU
/// preview canvas via `release_canvas_if_active`).
pub(crate) fn prepare_frame(
    hovered_bg: Option<u8>,
    pool_mask: u32,
    now_ms: u64,
) -> Option<PreviewFrame> {
    let (bg, alpha) = {
        let mut fade = FADE.lock().unwrap_or_else(PoisonError::into_inner);
        fade.step(hovered_bg, now_ms)?
    };
    let (thumb, loading) = query_or_request_thumbnail(bg);
    let bit = config::bg_pool_bit(bg);
    let in_pool = bit != 0 && (pool_mask & bit) != 0;
    Some(PreviewFrame {
        bg,
        alpha,
        in_pool,
        thumb,
        loading,
    })
}

/// Draws `thumb` into `dest` using the single reusable VISE GPU canvas slot.
///
/// # Safety
/// `api` must hold valid VISE ABI 1.10 canvas callbacks for the active `on_hud` frame.
pub(crate) unsafe fn draw_thumbnail_canvas(
    api: CanvasApi,
    bg: u8,
    thumb: &ThumbnailRgba,
    dest: Rect,
    alpha: f32,
) -> bool {
    let Ok(mut slot) = GPU_SLOT.try_lock() else {
        return false;
    };
    let ctx_key = api.ctx as usize;
    if slot.ctx_set && slot.ctx_key != ctx_key {
        slot.canvas_id = 0;
        slot.width = 0;
        slot.height = 0;
        slot.uploaded_bg = 0;
        slot.failed_attempts = 0;
    }
    slot.ctx_key = ctx_key;
    slot.ctx_set = true;

    if slot.failed_attempts >= MAX_GPU_FAILURES {
        return false;
    }

    let need_recreate =
        slot.canvas_id == 0 || slot.width != thumb.width || slot.height != thumb.height;
    let need_upload = need_recreate || slot.uploaded_bg != bg;

    if need_recreate {
        if slot.canvas_id != 0 {
            if let Some(destroy) = api.destroy_canvas {
                // SAFETY: `slot.canvas_id` was created on this same `api.ctx`.
                unsafe { destroy(api.ctx, slot.canvas_id) };
            }
            slot.canvas_id = 0;
        }
        // SAFETY: `api.create_canvas` is valid for the active draw frame.
        let id = unsafe { (api.create_canvas)(api.ctx, thumb.width, thumb.height) };
        if id == 0 {
            slot.failed_attempts = slot.failed_attempts.saturating_add(1);
            return false;
        }
        slot.canvas_id = id;
        slot.width = thumb.width;
        slot.height = thumb.height;
        slot.uploaded_bg = 0;
    }

    if need_upload {
        let stride = thumb.width.saturating_mul(4);
        // SAFETY: `thumb.rgba` holds `width * height * 4` valid RGBA8888 bytes.
        let ok = unsafe {
            (api.update_canvas)(
                api.ctx,
                slot.canvas_id,
                thumb.rgba.as_ptr(),
                thumb.rgba.len(),
                stride,
            )
        };
        if ok == 0 {
            slot.failed_attempts = slot.failed_attempts.saturating_add(1);
            return false;
        }
        slot.uploaded_bg = bg;
    }

    // SAFETY: `slot.canvas_id` is a live uploaded canvas belonging to `api.ctx`.
    let drawn = unsafe {
        (api.draw_canvas)(
            api.ctx,
            slot.canvas_id,
            dest.x,
            dest.y,
            dest.w,
            dest.h,
            1.0,
            1.0,
            1.0,
            alpha,
        )
    };
    if drawn == 0 {
        slot.failed_attempts = slot.failed_attempts.saturating_add(1);
        return false;
    }
    slot.failed_attempts = 0;
    true
}

/// Destroys the single live preview GPU canvas when the preview card is hidden or shutting down,
/// returning the slot to VISE's process-wide 16-canvas pool.
///
/// # Safety
/// If `destroy_fn` is `Some`, `ctx` must match the VISE draw context that owns the canvas.
pub(crate) unsafe fn release_gpu_canvas(ctx: *mut c_void, destroy_fn: Option<DestroyCanvasFn>) {
    let Ok(mut slot) = GPU_SLOT.try_lock() else {
        return;
    };
    if slot.canvas_id != 0 {
        if let Some(destroy) = destroy_fn {
            if !slot.ctx_set || slot.ctx_key == ctx as usize {
                // SAFETY: `slot.canvas_id` belongs to `ctx`.
                unsafe { destroy(ctx, slot.canvas_id) };
            }
        }
        slot.canvas_id = 0;
        slot.width = 0;
        slot.height = 0;
        slot.uploaded_bg = 0;
    }
    slot.failed_attempts = 0;
}

/// Stops the background thumbnail worker cleanly on plugin shutdown / hot-reload.
pub(crate) fn shutdown(join_bg: bool) {
    {
        let mut fade = FADE.lock().unwrap_or_else(PoisonError::into_inner);
        *fade = FadeState::new();
    }
    let state = WORKER.lock().unwrap_or_else(PoisonError::into_inner).take();
    if let Some(mut state) = state {
        let (mu, cv) = &*state.shared;
        {
            let mut st = mu.lock().unwrap_or_else(PoisonError::into_inner);
            st.stop = true;
        }
        cv.notify_all();
        if join_bg {
            if let Some(handle) = state.thread.take() {
                let _ = handle.join();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fit_aspect_rect_preserves_landscape_portrait_and_square_ratios() {
        let well = Rect {
            x: 100.0,
            y: 200.0,
            w: 400.0,
            h: 220.0,
        };
        // 2:1 landscape (512x256) fits width-bound at 400x200 right-aligned (filling width).
        let land = fit_aspect_rect(well, 512, 256);
        assert_eq!(land.w, 400.0);
        assert_eq!(land.h, 200.0);
        assert_eq!(land.x, 100.0);
        assert_eq!(land.y, 210.0);

        // Anamorphic portrait (256x512 -> 1:1 display) fits height-bound at 220x220 right-aligned.
        let port = fit_aspect_rect(well, 256, 512);
        assert_eq!(port.w, 220.0);
        assert_eq!(port.h, 220.0);
        assert_eq!(port.x, 280.0);
        assert_eq!(port.y, 200.0);

        // 1:1 square (256x256) fits height-bound at 220x220 right-aligned.
        let sq = fit_aspect_rect(well, 256, 256);
        assert_eq!(sq.w, 220.0);
        assert_eq!(sq.h, 220.0);
        assert_eq!(sq.x, 280.0);
        assert_eq!(sq.y, 200.0);
    }

    #[test]
    fn card_layout_stays_on_right_side_and_inside_viewport() {
        for &(vw, vh) in &[(1280.0, 720.0), (1920.0, 1080.0), (3840.0, 2160.0)] {
            let layout = compute_card_layout(vw, vh, 512, 256);
            assert!(layout.card.x >= vw * 0.60);
            assert!(layout.card.x + layout.card.w <= vw);
            assert!(layout.card.y >= vh * 0.40);
            assert!(layout.card.y + layout.card.h <= vh * 0.92);
            assert!(layout.image_dest.x >= layout.image_well.x);
            assert!(layout.image_dest.y >= layout.image_well.y);
            assert!(
                layout.image_dest.x + layout.image_dest.w
                    <= layout.image_well.x + layout.image_well.w + 0.5
            );
            assert!(
                layout.image_dest.y + layout.image_dest.h
                    <= layout.image_well.y + layout.image_well.h + 0.5
            );
        }
    }

    #[test]
    fn fade_state_ramps_in_switches_seamlessly_and_fades_out() {
        let mut fade = FadeState::new();
        assert_eq!(fade.step(None, 1000), None);

        let (bg1, a1) = fade.step(Some(2), 1016).unwrap();
        assert_eq!(bg1, 2);
        assert!(a1 > 0.0 && a1 < 1.0);

        // Reach full opacity (per-step dt is capped at 100 ms to avoid frame-spike jumps).
        let _ = fade.step(Some(2), 1100).unwrap();
        let (bg2, a2) = fade.step(Some(2), 1200).unwrap();
        assert_eq!(bg2, 2);
        assert!((a2 - 1.0).abs() < 1e-4);

        // Switching directly to another background keeps full opacity without dip.
        let (bg3, a3) = fade.step(Some(14), 1216).unwrap();
        assert_eq!(bg3, 14);
        assert!((a3 - 1.0).abs() < 1e-4);

        // Hovering away fades out and eventually returns None.
        let (bg4, a4) = fade.step(None, 1266).unwrap();
        assert_eq!(bg4, 14);
        assert!(a4 > 0.0 && a4 < 1.0);
        let _ = fade.step(None, 1366);
        assert_eq!(fade.step(None, 1466), None);
    }

    #[test]
    fn find_ttpf_discovers_sibling_game_data_directory() {
        let base = std::env::temp_dir().join(format!("nq_ttpf_probe_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let ttpf = base
            .join("game_files")
            .join("data")
            .join("ttdb")
            .join("ui")
            .join("ttdb_ui.ttpf");
        let plugins_dir = base.join("runner").join("plugins");
        std::fs::create_dir_all(ttpf.parent().unwrap()).unwrap();
        std::fs::create_dir_all(&plugins_dir).unwrap();
        std::fs::write(&ttpf, b"RDS5").unwrap();

        let found = find_ttpf_in_roots(&[plugins_dir]);
        assert_eq!(found, Some(ttpf));
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn collect_env_game_roots_handles_generic_dir_and_exe_vars() {
        let vars = vec![
            (OsString::from("UNRELATED"), OsString::from(r"C:\skip")),
            (
                OsString::from("RUNNER_GAME_DIR"),
                OsString::from(r"D:\SeparatedGame"),
            ),
            (
                OsString::from("HOST_GAME_EXE"),
                OsString::from(r"E:\AltGame\title.exe"),
            ),
            (
                OsString::from("VISE_GAME_DIR"),
                OsString::from(r"C:\PrimaryGame"),
            ),
        ];
        let roots = collect_env_game_roots(vars);
        assert_eq!(
            roots,
            vec![
                PathBuf::from(r"C:\PrimaryGame"),
                PathBuf::from(r"D:\SeparatedGame"),
                PathBuf::from(r"E:\AltGame"),
            ]
        );
    }

    #[test]
    fn read_game_dir_hint_reads_first_non_comment_line() {
        let base = std::env::temp_dir().join(format!("nq_game_dir_hint_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).unwrap();
        std::fs::write(
            base.join("game-dir.txt"),
            "# comment\n\n  D:\\TitleFiles  \n",
        )
        .unwrap();
        assert_eq!(
            read_game_dir_hint(&base),
            Some(PathBuf::from(r"D:\TitleFiles"))
        );
        let _ = std::fs::remove_dir_all(&base);
    }
}
