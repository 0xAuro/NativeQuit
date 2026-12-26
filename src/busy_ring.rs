//! Busy ring shown while the game saves, drawn to look like the game's own: a white band with
//! a dark outline, cut square at its head and fading out towards its tail. It is computed here,
//! no game picture is used: the game would draw its own one below the VISE overlay.

use crate::button_icons::{CreateCanvasFn, DestroyCanvasFn, DrawCanvasFn, UpdateCanvasFn};
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

pub const TURN_MS: u64 = 1100;

/// Everything below is measured on a ring that fits a square of this side.
const BASE_SIZE: f32 = 64.0;
const BAND_RADIUS: f32 = 22.05;
const BAND_HALF_WIDTH: f32 = 4.25;
const OUTLINE: f32 = 1.85;
/// Degrees behind the head: full up to the first, gone at the second.
const FADE_FROM: f32 = 106.0;
const FADE_TO: f32 = 218.0;
const BAND_ALPHA: f32 = 0.80;
const OUTLINE_ALPHA: f32 = 0.95;
const OUTLINE_SHADE: f32 = 34.0;

struct RingCache {
    ctx_key: usize,
    id: u32,
    side: u32,
    rgba: Vec<u8>,
    failed_attempts: u8,
}

const MAX_CREATE_RETRIES: u8 = 8;

/// Canvas context, id, side in pixels, retry count, and reused RGBA scratch buffer.
static CANVAS: Mutex<Option<RingCache>> = Mutex::new(None);
static FAILURE_LOGGED: AtomicBool = AtomicBool::new(false);

/// Destroys the live busy-ring GPU canvas when leaving the saving panel or closing the modal.
pub unsafe fn release(ctx: *mut c_void, destroy_canvas: Option<DestroyCanvasFn>) {
    let old_id = {
        let mut guard = CANVAS
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        guard.as_mut().map_or(0, |c| {
            c.failed_attempts = 0;
            std::mem::replace(&mut c.id, 0)
        })
    };
    if old_id != 0 {
        if let Some(destroy_fn) = destroy_canvas {
            // SAFETY: `old_id` was created on `ctx` and detached from `CANVAS` above.
            unsafe { destroy_fn(ctx, old_id) };
        }
    }
}

/// Clears the cached canvas handle and scratch buffer on plugin shutdown.
pub fn reset() {
    *CANVAS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = None;
    FAILURE_LOGGED.store(false, Ordering::Release);
}

/// Shade (0..=255) and opacity (0..=1) at a point relative to the centre, in base units.
/// `texel` is the size of one pixel in those units, over which edges are smoothed.
fn sample(x: f32, y: f32, head_deg: f32, texel: f32) -> (f32, f32) {
    let radius = x.hypot(y);
    let behind = (head_deg - y.atan2(x).to_degrees()).rem_euclid(360.0);
    // Distance past the square cut of the head, negative on the band.
    let past_head = if behind > 270.0 {
        radius * (360.0 - behind).to_radians().sin()
    } else {
        f32::NEG_INFINITY
    };
    let tail = if past_head > f32::NEG_INFINITY {
        1.0
    } else {
        ((FADE_TO - behind) / (FADE_TO - FADE_FROM)).clamp(0.0, 1.0)
    };
    let cover = |grow: f32| {
        let side = BAND_HALF_WIDTH + grow - (radius - BAND_RADIUS).abs();
        let end = grow - past_head;
        (side.min(end) / texel + 0.5).clamp(0.0, 1.0)
    };
    let band = cover(0.0);
    let shade = OUTLINE_SHADE + (255.0 - OUTLINE_SHADE) * band;
    let alpha = OUTLINE_ALPHA + (BAND_ALPHA - OUTLINE_ALPHA) * band;
    (shade, alpha * cover(OUTLINE) * tail)
}

fn render_into(side: u32, turn: f32, rgba: &mut Vec<u8>) {
    let texel = BASE_SIZE / side as f32;
    let head_deg = turn * 360.0;
    let at = |i: u32| (i as f32 + 0.5) * texel - BASE_SIZE * 0.5;
    rgba.clear();
    let needed = (side as usize)
        .saturating_mul(side as usize)
        .saturating_mul(4);
    if rgba.capacity() < needed {
        rgba.reserve(needed - rgba.capacity());
    }
    for row in 0..side {
        for col in 0..side {
            let (shade, alpha) = sample(at(col), at(row), head_deg, texel);
            let shade = shade.round() as u8;
            rgba.extend_from_slice(&[shade, shade, shade, (alpha * 255.0).round() as u8]);
        }
    }
}

unsafe fn ensure_ring_canvas(
    cache: &mut RingCache,
    ctx: *mut c_void,
    create_fn: CreateCanvasFn,
    destroy_canvas: Option<DestroyCanvasFn>,
    dim_px: u32,
) -> Option<bool> {
    let ctx_key = ctx as usize;
    if cache.ctx_key != ctx_key {
        cache.ctx_key = ctx_key;
        cache.id = 0;
        cache.side = dim_px;
        cache.failed_attempts = 0;
    } else if cache.side != dim_px {
        if cache.id != 0 {
            if let Some(destroy_fn) = destroy_canvas {
                // SAFETY: `ctx` and `destroy_fn` belong to the active VISE draw callback and
                // `cache.id` was created on this context.
                unsafe { destroy_fn(ctx, cache.id) };
            }
            cache.id = 0;
        }
        cache.side = dim_px;
        cache.failed_attempts = 0;
    }
    if cache.id != 0 {
        return Some(false);
    }
    if cache.failed_attempts >= MAX_CREATE_RETRIES {
        return None;
    }
    // SAFETY: `ctx` and `create_fn` are valid for the active draw callback.
    let id = unsafe { create_fn(ctx, dim_px, dim_px) };
    if id == 0 {
        cache.failed_attempts = cache.failed_attempts.saturating_add(1);
        if !FAILURE_LOGGED.swap(true, Ordering::AcqRel) {
            crate::log::line_nonblocking(&format!(
                "NativeQuit: busy ring create_canvas returned 0 (side={dim_px})"
            ));
        }
        return None;
    }
    cache.id = id;
    Some(true)
}

/// Draws the ring in the square at `x`, `y`. Returns `true` when drawn via canvas.
#[allow(
    clippy::too_many_arguments,
    reason = "mirrors VISE canvas FFI callback parameters alongside geometry and alpha"
)]
pub unsafe fn draw(
    ctx: *mut c_void,
    create_canvas: Option<CreateCanvasFn>,
    update_canvas: Option<UpdateCanvasFn>,
    draw_canvas: Option<DrawCanvasFn>,
    destroy_canvas: Option<DestroyCanvasFn>,
    x: f32,
    y: f32,
    size: f32,
    now_ms: u64,
    alpha: f32,
) -> bool {
    let ctx_key = ctx as usize;
    let (Some(create_fn), Some(update_fn), Some(draw_fn)) =
        (create_canvas, update_canvas, draw_canvas)
    else {
        return false;
    };
    let pixel_size = size.round().max(1.0);
    let dim_px = pixel_size as u32;
    let mut guard = CANVAS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let cache = guard.get_or_insert_with(|| RingCache {
        ctx_key,
        id: 0,
        side: dim_px,
        rgba: Vec::new(),
        failed_attempts: 0,
    });
    // SAFETY: `ctx`, `create_fn`, and `destroy_canvas` belong to the active VISE draw callback.
    let Some(freshly_created) =
        (unsafe { ensure_ring_canvas(cache, ctx, create_fn, destroy_canvas, dim_px) })
    else {
        return false;
    };
    render_into(
        cache.side,
        (now_ms % TURN_MS) as f32 / TURN_MS as f32,
        &mut cache.rgba,
    );
    // SAFETY: `cache.rgba` holds `cache.side * cache.side * 4` initialized bytes and `cache.id`
    // is a live canvas created on `ctx`.
    let updated = unsafe {
        update_fn(
            ctx,
            cache.id,
            cache.rgba.as_ptr(),
            cache.rgba.len(),
            cache.side * 4,
        ) != 0
    };
    if !updated {
        let dead_id = std::mem::replace(&mut cache.id, 0);
        if dead_id != 0 {
            if let Some(destroy_fn) = destroy_canvas {
                // SAFETY: `dead_id` was created on `ctx` and failed upload; destroy it immediately.
                unsafe { destroy_fn(ctx, dead_id) };
            }
        }
        cache.failed_attempts = cache.failed_attempts.saturating_add(1);
        if !FAILURE_LOGGED.swap(true, Ordering::AcqRel) {
            crate::log::line_nonblocking("NativeQuit: busy ring update_canvas returned 0");
        }
        return false;
    }
    // SAFETY: `ctx`, `draw_fn`, and `cache.id` are valid for this draw frame.
    let drawn = unsafe {
        draw_fn(
            ctx,
            cache.id,
            x.round(),
            y.round(),
            pixel_size,
            pixel_size,
            1.0,
            1.0,
            1.0,
            alpha,
        ) != 0
    };
    if drawn {
        cache.failed_attempts = 0;
    } else {
        let dead_id = std::mem::replace(&mut cache.id, 0);
        if dead_id != 0 {
            if let Some(destroy_fn) = destroy_canvas {
                // SAFETY: `dead_id` was created on `ctx` and failed draw; destroy it to avoid leaking slots.
                unsafe { destroy_fn(ctx, dead_id) };
            }
        }
        cache.failed_attempts = if freshly_created {
            MAX_CREATE_RETRIES
        } else {
            cache.failed_attempts.saturating_add(1)
        };
        if !FAILURE_LOGGED.swap(true, Ordering::AcqRel) {
            crate::log::line_nonblocking("NativeQuit: busy ring draw_canvas returned 0");
        }
    }
    drawn
}

/// Draws the matching continuous outlined tapering arc using `draw_rect` stamps
/// when the host cannot allocate an ABI 1.10 canvas (same geometry and fade as the canvas ring).
#[allow(
    clippy::too_many_arguments,
    reason = "matches VISE fallback draw callback parameters alongside ring geometry"
)]
pub unsafe fn draw_fallback(
    ctx: *mut c_void,
    draw_rect: unsafe extern "C" fn(*mut c_void, f32, f32, f32, f32, f32, f32, f32, f32, f32),
    x: f32,
    y: f32,
    size: f32,
    now_ms: u64,
    alpha: f32,
) {
    const STEPS: usize = 72;
    let size = size.round().max(1.0);
    let unit = size / BASE_SIZE;
    let cx = x + size * 0.5;
    let cy = y + size * 0.5;
    let radius = BAND_RADIUS * unit;
    let head_deg = (now_ms % TURN_MS) as f32 / TURN_MS as f32 * 360.0;
    let d_out = (BAND_HALF_WIDTH + OUTLINE) * 2.0 * unit;
    let d_in = BAND_HALF_WIDTH * 2.0 * unit;
    let out_shade = OUTLINE_SHADE / 255.0;

    // Pass 1: dark outline band behind the white arc.
    for i in (0..=STEPS).rev() {
        let behind = FADE_TO * (i as f32 / STEPS as f32);
        let tail = ((FADE_TO - behind) / (FADE_TO - FADE_FROM)).clamp(0.0, 1.0);
        let target_a = OUTLINE_ALPHA * tail * alpha;
        if target_a <= 0.01 {
            continue;
        }
        // Compensate for overlapping circular stamps so the fade matches the canvas ring.
        let stamp_a = (1.0 - (1.0 - target_a.min(0.999)).powf(0.32)).clamp(0.0, 1.0);
        let (sin, cos) = (head_deg - behind).to_radians().sin_cos();
        let dx = cx + radius * cos - d_out * 0.5;
        let dy = cy + radius * sin - d_out * 0.5;
        // SAFETY: `ctx` and `draw_rect` are valid for the active VISE draw callback.
        unsafe {
            draw_rect(
                ctx,
                dx,
                dy,
                d_out,
                d_out,
                out_shade,
                out_shade,
                out_shade,
                stamp_a,
                d_out * 0.5,
            );
        }
    }
    // Pass 2: inner white band on top of the outline.
    for i in (0..=STEPS).rev() {
        let behind = FADE_TO * (i as f32 / STEPS as f32);
        let tail = ((FADE_TO - behind) / (FADE_TO - FADE_FROM)).clamp(0.0, 1.0);
        let target_a = BAND_ALPHA * tail * alpha;
        if target_a <= 0.01 {
            continue;
        }
        let stamp_a = (1.0 - (1.0 - target_a.min(0.999)).powf(0.32)).clamp(0.0, 1.0);
        let (sin, cos) = (head_deg - behind).to_radians().sin_cos();
        let dx = cx + radius * cos - d_in * 0.5;
        let dy = cy + radius * sin - d_in * 0.5;
        // SAFETY: `ctx` and `draw_rect` are valid for the active VISE draw callback.
        unsafe {
            draw_rect(ctx, dx, dy, d_in, d_in, 1.0, 1.0, 1.0, stamp_a, d_in * 0.5);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::PoisonError;

    static RING_TEST_LOCK: Mutex<()> = Mutex::new(());

    fn render(side: u32, turn: f32) -> Vec<u8> {
        let mut rgba = Vec::new();
        render_into(side, turn, &mut rgba);
        rgba
    }

    fn on_band(deg: f32, head_deg: f32) -> (f32, f32) {
        let (sin, cos) = deg.to_radians().sin_cos();
        sample(BAND_RADIUS * cos, BAND_RADIUS * sin, head_deg, 1.0)
    }

    #[test]
    fn band_is_full_behind_the_head_then_fades_to_a_gap() {
        for head in [0.0, 90.0, 180.0, 300.0] {
            assert_eq!(on_band(head - 60.0, head), (255.0, BAND_ALPHA));
            let mid_tail = on_band(head - 162.0, head).1;
            assert!((mid_tail - BAND_ALPHA * 0.5).abs() < 0.01);
            assert_eq!(on_band(head - 230.0, head).1, 0.0);
            assert_eq!(on_band(head + 20.0, head).1, 0.0);
        }
    }

    #[test]
    fn head_and_sides_have_a_dark_outline() {
        assert_eq!(on_band(3.0, 0.0).0, OUTLINE_SHADE);
        let outside = BAND_RADIUS + BAND_HALF_WIDTH + 1.0;
        assert_eq!(sample(0.0, -outside, 0.0, 1.0).0, OUTLINE_SHADE);
    }

    #[test]
    fn picture_has_the_canvas_size_and_clear_corners() {
        let rgba = render(44, 0.25);
        assert_eq!(rgba.len(), 44 * 44 * 4);
        assert_eq!(rgba[3], 0);
        assert_ne!(rgba, render(44, 0.5));
    }

    #[test]
    fn draw_recreates_canvas_across_resolution_or_context_changes_and_retries_zero_id() {
        use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

        static NEXT_ID: AtomicU32 = AtomicU32::new(1);
        static LAST_SIDE: AtomicU32 = AtomicU32::new(0);
        static DRAWN_ID: AtomicU32 = AtomicU32::new(0);
        static FAIL_CREATE: AtomicBool = AtomicBool::new(false);

        unsafe extern "C" fn mock_create(_: *mut c_void, w: u32, h: u32) -> u32 {
            assert_eq!(w, h);
            if FAIL_CREATE.load(Ordering::Relaxed) {
                return 0;
            }
            LAST_SIDE.store(w, Ordering::Relaxed);
            NEXT_ID.fetch_add(1, Ordering::Relaxed)
        }
        unsafe extern "C" fn mock_update(
            _: *mut c_void,
            _: u32,
            _: *const u8,
            len: usize,
            pitch: u32,
        ) -> i32 {
            let side = LAST_SIDE.load(Ordering::Relaxed);
            assert_eq!(pitch, side * 4);
            assert_eq!(len, (side * side * 4) as usize);
            1
        }
        unsafe extern "C" fn mock_draw(
            _: *mut c_void,
            id: u32,
            _: f32,
            _: f32,
            _: f32,
            _: f32,
            _: f32,
            _: f32,
            _: f32,
            _: f32,
        ) -> i32 {
            DRAWN_ID.store(id, Ordering::Relaxed);
            1
        }

        let draw_mock = |ctx: *mut c_void, size: f32, now_ms: u64| {
            // SAFETY: mock callbacks never dereference `ctx` and match the VISE ABI signatures.
            unsafe {
                draw(
                    ctx,
                    Some(mock_create),
                    Some(mock_update),
                    Some(mock_draw),
                    None,
                    10.0,
                    20.0,
                    size,
                    now_ms,
                    1.0,
                )
            }
        };

        let _guard = RING_TEST_LOCK
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        reset();
        let ctx1 = 0x100usize as *mut c_void;
        let ctx2 = 0x200usize as *mut c_void;

        // Transient create failure must not permanently disable future frames.
        FAIL_CREATE.store(true, Ordering::Relaxed);
        assert!(!draw_mock(ctx1, 44.0, 0));
        assert_eq!(DRAWN_ID.load(Ordering::Relaxed), 0);

        FAIL_CREATE.store(false, Ordering::Relaxed);
        assert!(draw_mock(ctx1, 44.0, 100));
        let first_id = DRAWN_ID.load(Ordering::Relaxed);
        assert_ne!(first_id, 0);
        assert_eq!(LAST_SIDE.load(Ordering::Relaxed), 44);

        // Same ctx and size reuses the canvas.
        assert!(draw_mock(ctx1, 44.0, 200));
        assert_eq!(DRAWN_ID.load(Ordering::Relaxed), first_id);

        // Resolution change (44px -> 72px) allocates a fresh canvas of the new size.
        assert!(draw_mock(ctx1, 72.0, 300));
        let resized_id = DRAWN_ID.load(Ordering::Relaxed);
        assert_ne!(resized_id, first_id);
        assert_eq!(LAST_SIDE.load(Ordering::Relaxed), 72);

        // Draw context recreation allocates a fresh canvas even at the same size.
        assert!(draw_mock(ctx2, 72.0, 400));
        assert_ne!(DRAWN_ID.load(Ordering::Relaxed), resized_id);

        // Hosts may pass a null opaque draw context pointer; the canvas API must still run.
        assert!(draw_mock(std::ptr::null_mut(), 72.0, 500));
        reset();
    }

    #[test]
    fn failed_draw_destroys_fresh_canvas_and_resets_after_release() {
        use std::sync::atomic::{AtomicU32, Ordering};

        static CREATED: AtomicU32 = AtomicU32::new(0);
        static DESTROYED: AtomicU32 = AtomicU32::new(0);

        unsafe extern "C" fn mock_create(_: *mut c_void, _: u32, _: u32) -> u32 {
            CREATED.fetch_add(1, Ordering::Relaxed) + 1
        }
        unsafe extern "C" fn mock_update(
            _: *mut c_void,
            _: u32,
            _: *const u8,
            _: usize,
            _: u32,
        ) -> i32 {
            1
        }
        unsafe extern "C" fn mock_draw_fail(
            _: *mut c_void,
            _: u32,
            _: f32,
            _: f32,
            _: f32,
            _: f32,
            _: f32,
            _: f32,
            _: f32,
            _: f32,
        ) -> i32 {
            0
        }
        unsafe extern "C" fn mock_destroy(_: *mut c_void, id: u32) {
            if id != 0 {
                DESTROYED.fetch_add(1, Ordering::Relaxed);
            }
        }

        let _guard = RING_TEST_LOCK
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        reset();
        CREATED.store(0, Ordering::Relaxed);
        DESTROYED.store(0, Ordering::Relaxed);
        let ctx = 0x400usize as *mut c_void;

        // SAFETY: mock callbacks never dereference `ctx`.
        unsafe {
            assert!(!draw(
                ctx,
                Some(mock_create),
                Some(mock_update),
                Some(mock_draw_fail),
                Some(mock_destroy),
                0.0,
                0.0,
                44.0,
                0,
                1.0,
            ));
            // Breaker stays tripped so subsequent frames don't churn canvases.
            assert!(!draw(
                ctx,
                Some(mock_create),
                Some(mock_update),
                Some(mock_draw_fail),
                Some(mock_destroy),
                0.0,
                0.0,
                44.0,
                16,
                1.0,
            ));
            assert_eq!(CREATED.load(Ordering::Relaxed), 1);
            assert_eq!(DESTROYED.load(Ordering::Relaxed), 1);
            // `release` resets `failed_attempts` so the next modal open retries once cleanly.
            release(ctx, Some(mock_destroy));
            assert!(!draw(
                ctx,
                Some(mock_create),
                Some(mock_update),
                Some(mock_draw_fail),
                Some(mock_destroy),
                0.0,
                0.0,
                44.0,
                32,
                1.0,
            ));
        }
        assert_eq!(CREATED.load(Ordering::Relaxed), 2);
        assert_eq!(DESTROYED.load(Ordering::Relaxed), 2);
        reset();
    }
}
