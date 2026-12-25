//! GDI-to-canvas text rasterizer for scripts outside VISE's built-in `ImGui` font atlas
//! (Chinese, Japanese, Korean). Rasterizes UTF-16 text via Windows `gdi32.dll` using
//! native system UI fonts (`Microsoft YaHei UI`, `Yu Gothic UI`, `Malgun Gothic`) into
//! cached VISE ABI 1.10 RGBA8888 canvases so CJK modal labels render crisply instead of
//! `???????`.

use std::ffi::c_void;
use std::ptr;
use std::sync::Mutex;

use crate::button_icons::{CreateCanvasFn, DestroyCanvasFn, DrawCanvasFn, UpdateCanvasFn};
use crate::lang::Lang;

const BI_RGB: u32 = 0;
const DIB_RGB_COLORS: u32 = 0;
const TRANSPARENT: i32 = 1;
const DEFAULT_CHARSET: u32 = 1;
const OUT_TT_PRECIS: u32 = 4;
const CLIP_DEFAULT_PRECIS: u32 = 0;
const ANTIALIASED_QUALITY: u32 = 4;
const DEFAULT_PITCH: u32 = 0;
const FF_DONTCARE: u32 = 0;
const FW_NORMAL: i32 = 400;
const FW_SEMIBOLD: i32 = 600;
const FW_BOLD: i32 = 700;

const MAX_CACHE_ENTRIES: usize = 64;
const PAD_PX: u32 = 2;

#[repr(C)]
struct Size {
    cx: i32,
    cy: i32,
}

#[repr(C)]
#[allow(
    clippy::struct_field_names,
    reason = "matches Win32 BITMAPINFOHEADER C ABI field names"
)]
struct BitmapInfoHeader {
    bi_size: u32,
    bi_width: i32,
    bi_height: i32,
    bi_planes: u16,
    bi_bit_count: u16,
    bi_compression: u32,
    bi_size_image: u32,
    bi_x_pels_per_meter: i32,
    bi_y_pels_per_meter: i32,
    bi_clr_used: u32,
    bi_clr_important: u32,
}

#[repr(C)]
struct BitmapInfo {
    header: BitmapInfoHeader,
    colors: [u32; 1],
}

#[link(name = "gdi32")]
extern "system" {
    fn CreateCompatibleDC(hdc: *mut c_void) -> *mut c_void;
    fn DeleteDC(hdc: *mut c_void) -> i32;
    fn SelectObject(hdc: *mut c_void, obj: *mut c_void) -> *mut c_void;
    fn DeleteObject(obj: *mut c_void) -> i32;
    fn CreateFontW(
        height: i32,
        width: i32,
        escapement: i32,
        orientation: i32,
        weight: i32,
        italic: u32,
        underline: u32,
        strike_out: u32,
        char_set: u32,
        out_precision: u32,
        clip_precision: u32,
        quality: u32,
        pitch_and_family: u32,
        face_name: *const u16,
    ) -> *mut c_void;
    fn CreateDIBSection(
        hdc: *mut c_void,
        pbmi: *const BitmapInfo,
        usage: u32,
        ppv_bits: *mut *mut c_void,
        h_section: *mut c_void,
        offset: u32,
    ) -> *mut c_void;
    fn GetTextExtentPoint32W(hdc: *mut c_void, text: *const u16, len: i32, sz: *mut Size) -> i32;
    fn SetBkMode(hdc: *mut c_void, mode: i32) -> i32;
    fn SetTextColor(hdc: *mut c_void, color: u32) -> u32;
    fn TextOutW(hdc: *mut c_void, x: i32, y: i32, text: *const u16, len: i32) -> i32;
}

/// Returns `true` if `text` contains any codepoint outside VISE's built-in `ImGui` font
/// ranges (`0x0020..=0x024F` Latin, `0x0400..=0x04FF` Cyrillic, `0x2000..=0x206F`
/// General Punctuation), such as Chinese, Japanese, or Korean glyphs.
pub fn needs_canvas_text(text: &str) -> bool {
    text.chars().any(|ch| {
        let cp = ch as u32;
        if cp < 0x20 {
            return false;
        }
        !matches!(cp, 0x0020..=0x024F | 0x0400..=0x04FF | 0x2000..=0x206F)
    })
}

fn font_face_for_lang(lang: Lang) -> &'static str {
    match lang {
        Lang::Zh => "Microsoft YaHei UI",
        Lang::Ja => "Yu Gothic UI",
        Lang::Ko => "Malgun Gothic",
        _ => "Segoe UI",
    }
}

fn gdi_weight(vise_weight: i32) -> i32 {
    match vise_weight {
        1 => FW_BOLD,
        2 => FW_SEMIBOLD,
        _ => FW_NORMAL,
    }
}

fn make_font(size_px: u16, weight: i32, face: &str) -> *mut c_void {
    let mut face_w: Vec<u16> = face.encode_utf16().collect();
    face_w.push(0);
    // SAFETY: `face_w` is NUL-terminated UTF-16 and all font parameters are valid GDI constants.
    unsafe {
        CreateFontW(
            -(i32::from(size_px.max(8))),
            0,
            0,
            0,
            gdi_weight(weight),
            0,
            0,
            0,
            DEFAULT_CHARSET,
            OUT_TT_PRECIS,
            CLIP_DEFAULT_PRECIS,
            ANTIALIASED_QUALITY,
            DEFAULT_PITCH | FF_DONTCARE,
            face_w.as_ptr(),
        )
    }
}

/// Rasterizes `text` into a tightly fitted RGBA8888 white-with-alpha pixel buffer.
pub fn rasterize_text_rgba(
    text: &str,
    size_px: u16,
    weight: i32,
    face: &str,
) -> Option<(u32, u32, Vec<u8>)> {
    if text.is_empty() {
        return None;
    }
    let utf16: Vec<u16> = text.encode_utf16().collect();
    let len = i32::try_from(utf16.len()).ok()?;
    // SAFETY: passing null creates a memory DC compatible with the current screen; cleaned up
    // before returning on every path.
    let hdc = unsafe { CreateCompatibleDC(ptr::null_mut()) };
    if hdc.is_null() {
        return None;
    }
    let font = make_font(size_px, weight, face);
    if font.is_null() {
        // SAFETY: `hdc` was created by `CreateCompatibleDC` above and has no selected custom GDI
        // objects.
        unsafe { DeleteDC(hdc) };
        return None;
    }
    let mut sz = Size { cx: 0, cy: 0 };
    // SAFETY: `hdc` and `font` are valid GDI handles and `utf16` has `len` elements.
    let (prev_font, measured) = unsafe {
        let prev = SelectObject(hdc, font);
        let ok = GetTextExtentPoint32W(hdc, utf16.as_ptr(), len, &raw mut sz);
        (prev, ok)
    };
    if measured == 0 || sz.cx <= 0 || sz.cy <= 0 {
        // SAFETY: restores the original font and frees the temporary font and DC created above.
        unsafe {
            SelectObject(hdc, prev_font);
            DeleteObject(font);
            DeleteDC(hdc);
        }
        return None;
    }

    let w = (sz.cx as u32).saturating_add(PAD_PX * 2).min(2048);
    let h = (sz.cy as u32).saturating_add(PAD_PX * 2).min(512);
    let bmi = BitmapInfo {
        header: BitmapInfoHeader {
            bi_size: size_of::<BitmapInfoHeader>() as u32,
            bi_width: w as i32,
            bi_height: -(h as i32),
            bi_planes: 1,
            bi_bit_count: 32,
            bi_compression: BI_RGB,
            bi_size_image: 0,
            bi_x_pels_per_meter: 0,
            bi_y_pels_per_meter: 0,
            bi_clr_used: 0,
            bi_clr_important: 0,
        },
        colors: [0],
    };

    let mut bits_slot = std::mem::MaybeUninit::<*mut c_void>::uninit();
    // SAFETY: `bmi` is a valid top-down 32bpp `BITMAPINFO` header and `bits_slot` receives the
    // DIB pixel buffer pointer when `CreateDIBSection` succeeds.
    let (bmp, bits_nn) = unsafe {
        let bmp = CreateDIBSection(
            hdc,
            &raw const bmi,
            DIB_RGB_COLORS,
            bits_slot.as_mut_ptr(),
            ptr::null_mut(),
            0,
        );
        let bits = if bmp.is_null() {
            None
        } else {
            ptr::NonNull::new(bits_slot.assume_init().cast::<u8>())
        };
        (bmp, bits)
    };
    let Some(bits_nn) = bits_nn else {
        // SAFETY: releases any allocated DIB, restores the original font, and destroys font + DC.
        unsafe {
            if !bmp.is_null() {
                DeleteObject(bmp);
            }
            SelectObject(hdc, prev_font);
            DeleteObject(font);
            DeleteDC(hdc);
        }
        return None;
    };

    let pixel_count = (w as usize) * (h as usize);
    let byte_len = pixel_count * 4;
    // SAFETY: `bits_nn` points to the live `w * h * 4` byte DIB section owned by `bmp` until
    // `DeleteObject(bmp)` is called at the end of this block.
    let rgba = unsafe {
        let prev_bmp = SelectObject(hdc, bmp);
        std::slice::from_raw_parts_mut(bits_nn.as_ptr(), byte_len).fill(0);
        SetBkMode(hdc, TRANSPARENT);
        SetTextColor(hdc, 0x00FF_FFFF);
        TextOutW(hdc, PAD_PX as i32, PAD_PX as i32, utf16.as_ptr(), len);

        let src = std::slice::from_raw_parts(bits_nn.as_ptr(), byte_len);
        let mut out = vec![0u8; byte_len];
        for i in 0..pixel_count {
            let base = i * 4;
            let cov = src[base].max(src[base + 1]).max(src[base + 2]);
            out[base] = 255;
            out[base + 1] = 255;
            out[base + 2] = 255;
            out[base + 3] = cov;
        }
        SelectObject(hdc, prev_bmp);
        DeleteObject(bmp);
        SelectObject(hdc, prev_font);
        DeleteObject(font);
        DeleteDC(hdc);
        out
    };

    Some((w, h, rgba))
}

#[derive(Clone, PartialEq, Eq)]
struct CacheKey {
    text: String,
    size_px: u16,
    weight: i32,
    lang: u8,
}

struct CachedCanvas {
    key: CacheKey,
    canvas_id: u32,
    w: u32,
    h: u32,
}

struct CanvasCache {
    ctx_key: usize,
    entries: Vec<CachedCanvas>,
}

static CACHE: Mutex<CanvasCache> = Mutex::new(CanvasCache {
    ctx_key: 0,
    entries: Vec::new(),
});

/// Clears cached canvas handles on plugin shutdown so re-initialization never reuses stale IDs.
pub fn reset() {
    let mut cache = CACHE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    cache.ctx_key = 0;
    cache.entries.clear();
}

/// Measures a CJK/non-Latin string using GDI so modal buttons and cards size accurately.
pub fn measure_text(text: &str, size_px: f32, weight: i32) -> (f32, f32) {
    let lang = crate::lang::current();
    let px = size_px.round().clamp(8.0, 256.0) as u16;
    if let Ok(cache) = CACHE.lock() {
        if let Some(hit) = cache.entries.iter().find(|e| {
            e.key.size_px == px
                && e.key.weight == weight
                && e.key.lang == lang.index()
                && e.key.text == text
        }) {
            return (hit.w as f32, hit.h as f32);
        }
    }
    let utf16: Vec<u16> = text.encode_utf16().collect();
    let Ok(len) = i32::try_from(utf16.len()) else {
        return (0.0, size_px);
    };
    // SAFETY: creates a temporary compatible memory DC cleaned up before returning.
    let hdc = unsafe { CreateCompatibleDC(ptr::null_mut()) };
    if hdc.is_null() {
        return (0.0, size_px);
    }
    let font = make_font(px, weight, font_face_for_lang(lang));
    if font.is_null() {
        // SAFETY: `hdc` was created above and has no selected custom GDI objects.
        unsafe { DeleteDC(hdc) };
        return (0.0, size_px);
    }
    let mut sz = Size { cx: 0, cy: 0 };
    // SAFETY: `hdc` and `font` are valid GDI handles, `utf16` has `len` elements, and all GDI
    // resources are restored/destroyed before returning.
    let ok = unsafe {
        let prev = SelectObject(hdc, font);
        let ok = GetTextExtentPoint32W(hdc, utf16.as_ptr(), len, &raw mut sz);
        SelectObject(hdc, prev);
        DeleteObject(font);
        DeleteDC(hdc);
        ok
    };
    if ok != 0 && sz.cx > 0 && sz.cy > 0 {
        (
            (sz.cx as u32 + PAD_PX * 2) as f32,
            (sz.cy as u32 + PAD_PX * 2) as f32,
        )
    } else {
        (0.0, size_px)
    }
}

/// Draws `text` via a cached VISE ABI 1.10 RGBA8888 canvas. Returns `true` if drawn.
#[allow(
    clippy::too_many_arguments,
    reason = "mirrors VISE text draw API parameters alongside canvas FFI function pointers"
)]
pub unsafe fn draw_text(
    draw_ctx: *mut c_void,
    create_canvas: CreateCanvasFn,
    update_canvas: UpdateCanvasFn,
    draw_canvas: DrawCanvasFn,
    destroy_canvas: Option<DestroyCanvasFn>,
    text: &str,
    x: f32,
    y: f32,
    size_px: f32,
    weight: i32,
    r: f32,
    g: f32,
    b: f32,
    a: f32,
    align: i32,
) -> bool {
    if text.is_empty() {
        return true;
    }
    let lang = crate::lang::current();
    let px = size_px.round().clamp(8.0, 256.0) as u16;
    let ctx_key = draw_ctx as usize;

    let cached = {
        let Ok(mut cache) = CACHE.lock() else {
            return false;
        };
        if cache.ctx_key != ctx_key {
            cache.ctx_key = ctx_key;
            cache.entries.clear();
        }
        cache
            .entries
            .iter()
            .find(|e| {
                e.key.size_px == px
                    && e.key.weight == weight
                    && e.key.lang == lang.index()
                    && e.key.text == text
            })
            .map(|hit| (hit.canvas_id, hit.w, hit.h))
    };

    let (canvas_id, w, h) = if let Some(hit) = cached {
        hit
    } else {
        let Some((w, h, rgba)) = rasterize_text_rgba(text, px, weight, font_face_for_lang(lang))
        else {
            return false;
        };
        // SAFETY: `draw_ctx` and `create_canvas` are valid for the active VISE draw callback.
        let id = unsafe { create_canvas(draw_ctx, w, h) };
        if id == 0 {
            return false;
        }
        // SAFETY: `rgba` holds `w * h * 4` initialized bytes and `id` was created on `draw_ctx`.
        let updated = unsafe { update_canvas(draw_ctx, id, rgba.as_ptr(), rgba.len(), w * 4) };
        if updated == 0 {
            if let Some(destroy_fn) = destroy_canvas {
                // SAFETY: `id` was created on `draw_ctx` and failed upload.
                unsafe { destroy_fn(draw_ctx, id) };
            }
            return false;
        }
        let mut evicted_id = 0u32;
        if let Ok(mut cache) = CACHE.lock() {
            if cache.ctx_key == ctx_key {
                if cache.entries.len() >= MAX_CACHE_ENTRIES {
                    evicted_id = cache.entries.remove(0).canvas_id;
                }
                cache.entries.push(CachedCanvas {
                    key: CacheKey {
                        text: text.to_owned(),
                        size_px: px,
                        weight,
                        lang: lang.index(),
                    },
                    canvas_id: id,
                    w,
                    h,
                });
            } else {
                evicted_id = id;
            }
        }
        if evicted_id != 0 && evicted_id != id {
            if let Some(destroy_fn) = destroy_canvas {
                // SAFETY: `evicted_id` was previously created on `draw_ctx` and evicted from cache.
                unsafe { destroy_fn(draw_ctx, evicted_id) };
            }
        }
        (id, w, h)
    };

    let wf = w as f32;
    let hf = h as f32;
    let draw_x = match align {
        1 => (x - wf * 0.5).round(),
        2 => (x - wf).round(),
        _ => x.round(),
    };
    let draw_y = (y - PAD_PX as f32).round();
    // SAFETY: `draw_ctx`, `draw_canvas`, and `canvas_id` are valid for the active draw callback.
    unsafe { draw_canvas(draw_ctx, canvas_id, draw_x, draw_y, wf, hf, r, g, b, a) != 0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_cjk_and_keeps_latin_cyrillic_on_native_path() {
        assert!(!needs_canvas_text("Quit Game"));
        assert!(!needs_canvas_text("Выйти из игры"));
        assert!(!needs_canvas_text("Sair do jogo — confirmar"));
        assert!(needs_canvas_text("退出游戏"));
        assert!(needs_canvas_text("ゲームを終了"));
        assert!(needs_canvas_text("게임 종료"));
    }

    #[test]
    fn rasterizes_chinese_text_into_non_empty_alpha_mask() {
        let (w, h, rgba) =
            rasterize_text_rgba("保存并退出", 28, 1, "Microsoft YaHei UI").expect("rasterize zh");
        assert!(w > 20 && h >= 20);
        assert_eq!(rgba.len(), (w as usize) * (h as usize) * 4);
        let lit_pixels = rgba.as_chunks::<4>().0.iter().filter(|p| p[3] > 32).count();
        assert!(
            lit_pixels > 50,
            "expected rendered Chinese glyphs, got {lit_pixels} lit pixels"
        );
    }

    #[test]
    fn measures_chinese_text_width() {
        let (w, h) = measure_text("确认退出游戏？", 32.0, 1);
        assert!(w > 40.0 && h >= 24.0);
    }

    #[test]
    fn cache_eviction_destroys_evicted_gpu_canvas_and_reset_clears_entries() {
        use std::sync::atomic::{AtomicU32, Ordering};

        static NEXT_ID: AtomicU32 = AtomicU32::new(1);
        static DESTROYED_COUNT: AtomicU32 = AtomicU32::new(0);
        static LAST_DESTROYED: AtomicU32 = AtomicU32::new(0);

        unsafe extern "C" fn mock_create(_: *mut c_void, _: u32, _: u32) -> u32 {
            NEXT_ID.fetch_add(1, Ordering::Relaxed)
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
        unsafe extern "C" fn mock_draw(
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
            1
        }
        unsafe extern "C" fn mock_destroy(_: *mut c_void, id: u32) {
            DESTROYED_COUNT.fetch_add(1, Ordering::Relaxed);
            LAST_DESTROYED.store(id, Ordering::Relaxed);
        }

        reset();
        let ctx = 0xCAFEusize as *mut c_void;
        for idx in 0..(MAX_CACHE_ENTRIES + 2) {
            let label = format!("退出{idx}");
            // SAFETY: mock callbacks never dereference `ctx` and match the VISE ABI signatures.
            assert!(unsafe {
                draw_text(
                    ctx,
                    mock_create,
                    mock_update,
                    mock_draw,
                    Some(mock_destroy),
                    &label,
                    0.0,
                    0.0,
                    20.0,
                    0,
                    1.0,
                    1.0,
                    1.0,
                    1.0,
                    0,
                )
            });
        }
        assert_eq!(DESTROYED_COUNT.load(Ordering::Relaxed), 2);
        assert_eq!(LAST_DESTROYED.load(Ordering::Relaxed), 2);
        reset();
        assert!(CACHE.lock().unwrap().entries.is_empty());
    }
}
