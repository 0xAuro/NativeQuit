//! Busy ring shown while the game saves, drawn to look like the game's own: a white band with
//! a dark outline, cut square at its head and fading out towards its tail. It is computed here,
//! no game picture is used: the game would draw its own one below the VISE overlay.

use crate::button_icons::{CreateCanvasFn, DrawCanvasFn, UpdateCanvasFn};
use std::ffi::c_void;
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
    id: u32,
    side: u32,
    rgba: Vec<u8>,
}

/// Canvas id, side in pixels, and reused RGBA scratch buffer; an id of 0 means the host could not create it.
static CANVAS: Mutex<Option<RingCache>> = Mutex::new(None);

/// Clears the cached canvas handle and scratch buffer on plugin shutdown.
pub fn reset() {
    *CANVAS.lock().unwrap_or_else(|e| e.into_inner()) = None;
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
    let needed = (side * side * 4) as usize;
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

/// Draws the ring in the square at `x`, `y`. Hosts without canvases show no ring.
#[allow(clippy::too_many_arguments)]
pub unsafe fn draw(
    ctx: *mut c_void,
    create_canvas: Option<CreateCanvasFn>,
    update_canvas: Option<UpdateCanvasFn>,
    draw_canvas: Option<DrawCanvasFn>,
    x: f32,
    y: f32,
    size: f32,
    now_ms: u64,
    alpha: f32,
) {
    let (Some(create_fn), Some(update_fn), Some(draw_fn)) =
        (create_canvas, update_canvas, draw_canvas)
    else {
        return;
    };
    let size = size.round().max(1.0);
    let mut guard = CANVAS.lock().unwrap_or_else(|e| e.into_inner());
    let cache = guard.get_or_insert_with(|| {
        let side = size as u32;
        let id = unsafe { create_fn(ctx, side, side) };
        let rgba = if id != 0 {
            Vec::with_capacity((side * side * 4) as usize)
        } else {
            Vec::new()
        };
        RingCache { id, side, rgba }
    });
    if cache.id == 0 {
        return;
    }
    render_into(
        cache.side,
        (now_ms % TURN_MS) as f32 / TURN_MS as f32,
        &mut cache.rgba,
    );
    unsafe {
        if update_fn(
            ctx,
            cache.id,
            cache.rgba.as_ptr(),
            cache.rgba.len(),
            cache.side * 4,
        ) != 0
        {
            draw_fn(
                ctx,
                cache.id,
                x.round(),
                y.round(),
                size,
                size,
                1.0,
                1.0,
                1.0,
                alpha,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
