//! GDI-to-canvas text rasterizer for scripts outside VISE's built-in `ImGui` font atlas
//! (Chinese, Japanese, Korean). Rasterizes UTF-16 text via Windows `gdi32.dll` using
//! native system UI fonts (`Microsoft YaHei UI`, `Microsoft JhengHei UI`, `Yu Gothic UI`,
//! `Malgun Gothic`) into cached VISE ABI 1.10 RGBA8888 canvases so CJK modal labels render
//! crisply instead of `???????`. The modal's button labels and title use the same path in every
//! language, with a font close to the game's own button bar.

use std::ffi::c_void;
use std::ptr;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicU8, AtomicUsize, Ordering};
use std::sync::Mutex;

use crate::button_icons::{CanvasApi, DestroyCanvasFn};
use crate::lang::Lang;

/// Placement, font, color, and alignment settings for a text draw call.
#[derive(Clone, Copy)]
pub struct TextPaint {
    pub x: f32,
    pub y: f32,
    pub size_px: f32,
    pub weight: i32,
    pub rgba: [f32; 4],
    pub align: i32,
}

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
const TA_BASELINE: u32 = 24;
const GAME_FACE: &str = "Bahnschrift Condensed";

/// Cap live static CJK GPU canvases so two concurrent CJK toasts (`OutdatedVise` 4 static lines +
/// `ModUpdate`/`FeatureAlert` 3 static lines = 7 lines) never evict each other while staying within
/// VISE's process-wide `kMaxLiveCanvases = 16` limit alongside dynamic slots and button icons.
const MAX_CACHE_ENTRIES: usize = 8;
/// Dedicated dynamic GPU canvas slots for frequently-changing text (e.g. two concurrent toast
/// countdown timers) so ticks reuse slots via LRU instead of overwriting each other every frame.
const MAX_DYNAMIC_SLOTS: usize = 2;
/// Separate CPU-only dimension cache cap (zero GPU canvas cost) for `fit_text_px`/`layout_choices`.
const MAX_MEASURE_ENTRIES: usize = 64;
/// Matches VISE's `kMaxLiveCanvasDim = 1024`.
pub const MAX_CANVAS_DIM: u32 = 1024;
const PAD_PX: u32 = 2;

/// Text weight for button labels: narrow bold capitals with a black edge, like the game's own.
pub const STYLE_PROMPT: i32 = 3;
/// Text weight for the panel title: the same letters without the edge.
pub const STYLE_TITLE: i32 = 4;
/// Height of the capitals in a Windows font, as a share of its size.
pub const CAP_SHARE: f32 = 0.71;
/// Width of the black edge, as a share of the font size (2.5 px for 24 px capitals in game).
const EDGE_SHARE: f32 = 0.074;

/// Game-style text is placed by the middle of its capitals instead of its top.
pub fn is_game_style(weight: i32) -> bool {
    matches!(weight, STYLE_PROMPT | STYLE_TITLE)
}

/// Whether `text` is drawn on a canvas of ours rather than with VISE's built-in font.
pub fn uses_canvas(text: &str, weight: i32) -> bool {
    is_game_style(weight) || needs_canvas_text(text)
}

fn edge_px(size_px: u16, weight: i32) -> f32 {
    if weight == STYLE_PROMPT {
        (f32::from(size_px) * EDGE_SHARE).max(1.0)
    } else {
        0.0
    }
}

fn pad_px(size_px: u16, weight: i32) -> u32 {
    if weight == STYLE_PROMPT {
        edge_px(size_px, weight).ceil() as u32 + 1
    } else {
        PAD_PX
    }
}

/// The game spaces its narrow letters wider than Bahnschrift Condensed does.
fn letter_spacing(size_px: u16, weight: i32, face: &str) -> i32 {
    if is_game_style(weight) && face == GAME_FACE {
        (f32::from(size_px) * 0.07).round() as i32
    } else {
        0
    }
}

/// Paints a black edge of `radius` pixels around the white coverage stored in `rgba`'s alpha.
pub fn add_black_edge(rgba: &mut [u8], w: usize, h: usize, radius: f32) {
    if w == 0 || h == 0 || rgba.len() != w * h * 4 {
        return;
    }
    let cover: Vec<f32> = rgba
        .as_chunks::<4>()
        .0
        .iter()
        .map(|p| f32::from(p[3]) / 255.0)
        .collect();
    let reach = radius.ceil() as isize;
    let mut brush = Vec::new();
    for dy in -reach..=reach {
        for dx in -reach..=reach {
            let strength = (radius + 0.5 - (dx as f32).hypot(dy as f32)).clamp(0.0, 1.0);
            if strength > 0.0 {
                brush.push((dx, dy, strength));
            }
        }
    }
    for (i, px) in rgba.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let (x, y) = ((i % w) as isize, (i / w) as isize);
        let mut black = 0.0f32;
        for &(dx, dy, strength) in &brush {
            let (sx, sy) = (x + dx, y + dy);
            if sx >= 0 && sy >= 0 && sx < w as isize && sy < h as isize {
                black = black.max(cover[sy as usize * w + sx as usize] * strength);
            }
        }
        let white = cover[i];
        let alpha = white + black * (1.0 - white);
        let shade = if alpha > 0.0 {
            (255.0 * white / alpha).round() as u8
        } else {
            0
        };
        *px = [shade, shade, shade, (255.0 * alpha).round() as u8];
    }
}
/// Consecutive canvas creation/update/draw failures before tripping the cooldown circuit breaker.
const MAX_CREATE_RETRIES: u8 = 4;
/// Cooldown window after tripping the circuit breaker (prevents per-frame GDI raster storms on
/// External D3D11 Overlay / Frame Gen hosts where `create_canvas` or `draw_canvas` returns 0).
const BREAKER_COOLDOWN_MS: u64 = 2_000;

static FAILED_ATTEMPTS: AtomicU8 = AtomicU8::new(0);
static COOLDOWN_UNTIL_MS: AtomicU64 = AtomicU64::new(0);
static FAILURE_LOGGED: AtomicBool = AtomicBool::new(false);
static BREAKER_CTX_KEY: AtomicUsize = AtomicUsize::new(0);
static BREAKER_CTX_SET: AtomicBool = AtomicBool::new(false);

fn reset_breaker() {
    FAILED_ATTEMPTS.store(0, Ordering::Release);
    COOLDOWN_UNTIL_MS.store(0, Ordering::Release);
    FAILURE_LOGGED.store(false, Ordering::Release);
    BREAKER_CTX_SET.store(false, Ordering::Release);
    BREAKER_CTX_KEY.store(0, Ordering::Release);
}

fn sync_breaker_ctx(ctx_key: usize) {
    let prev_set = BREAKER_CTX_SET.swap(true, Ordering::AcqRel);
    let prev_ctx = BREAKER_CTX_KEY.swap(ctx_key, Ordering::AcqRel);
    if prev_set && prev_ctx != ctx_key {
        FAILED_ATTEMPTS.store(0, Ordering::Release);
        COOLDOWN_UNTIL_MS.store(0, Ordering::Release);
        FAILURE_LOGGED.store(false, Ordering::Release);
    }
}

/// Returns `false` while the CJK canvas circuit breaker is in cooldown for `draw_ctx`,
/// letting callers skip GDI measurement/rasterization and fall back to host text rendering.
pub fn canvas_available(draw_ctx: *mut c_void, now_ms: u64) -> bool {
    let ctx_key = draw_ctx as usize;
    if BREAKER_CTX_SET.load(Ordering::Acquire) && BREAKER_CTX_KEY.load(Ordering::Acquire) != ctx_key
    {
        return true;
    }
    now_ms >= COOLDOWN_UNTIL_MS.load(Ordering::Acquire)
}

#[repr(C)]
struct Size {
    cx: i32,
    cy: i32,
}

#[repr(C)]
#[expect(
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
    fn GetTextFaceW(hdc: *mut c_void, count: i32, name: *mut u16) -> i32;
    fn SetBkMode(hdc: *mut c_void, mode: i32) -> i32;
    fn SetTextColor(hdc: *mut c_void, color: u32) -> u32;
    fn SetTextAlign(hdc: *mut c_void, align: u32) -> u32;
    fn SetTextCharacterExtra(hdc: *mut c_void, extra: i32) -> i32;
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

fn font_face(lang: Lang, weight: i32) -> &'static str {
    match lang {
        Lang::Zh => "Microsoft YaHei UI",
        Lang::ZhTw => "Microsoft JhengHei UI",
        Lang::Ja => "Yu Gothic UI",
        Lang::Ko => "Malgun Gothic",
        _ if is_game_style(weight) => GAME_FACE,
        _ => "Segoe UI",
    }
}

fn gdi_weight(vise_weight: i32) -> i32 {
    match vise_weight {
        1 => FW_SEMIBOLD,
        2 | STYLE_PROMPT | STYLE_TITLE => FW_BOLD,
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

/// Applies condensed-font letter spacing only when GDI actually resolved `GAME_FACE`
/// (avoids adding extra tracking onto a wider substituted fallback font).
unsafe fn apply_letter_spacing(hdc: *mut c_void, size_px: u16, weight: i32, face: &str) {
    let extra = letter_spacing(size_px, weight, face);
    if extra == 0 {
        return;
    }
    let mut resolved = [0u16; 64];
    // SAFETY: `hdc` is valid and `resolved` has space for 64 UTF-16 code units.
    let len = unsafe { GetTextFaceW(hdc, resolved.len() as i32, resolved.as_mut_ptr()) };
    let actual_matches = if len > 0 {
        let used = (len as usize).min(resolved.len());
        let trimmed = resolved[..used].split(|&u| u == 0).next().unwrap_or(&[]);
        String::from_utf16_lossy(trimmed).eq_ignore_ascii_case(face)
    } else {
        false
    };
    // SAFETY: `hdc` is a valid GDI device context.
    unsafe { SetTextCharacterExtra(hdc, if actual_matches { extra } else { 0 }) };
}

/// Measures UTF-16 text on `hdc`, shrinking the selected font proportionally if the text would
/// exceed VISE's `kMaxLiveCanvasDim = 1024` limit. Returns `(selected_font, prev_font, size)`.
unsafe fn select_fitted_font(
    hdc: *mut c_void,
    utf16: &[u16],
    len: i32,
    size_px: u16,
    weight: i32,
    face: &str,
) -> Option<(*mut c_void, *mut c_void, Size)> {
    let mut font = make_font(size_px, weight, face);
    if font.is_null() {
        return None;
    }
    let mut sz = Size { cx: 0, cy: 0 };
    // SAFETY: `hdc` and `font` are valid GDI handles and `utf16` has `len` elements.
    let (prev_font, mut measured) = unsafe {
        let prev = SelectObject(hdc, font);
        apply_letter_spacing(hdc, size_px, weight, face);
        let ok = GetTextExtentPoint32W(hdc, utf16.as_ptr(), len, &raw mut sz);
        (prev, ok)
    };
    let max_text_w = MAX_CANVAS_DIM.saturating_sub(pad_px(size_px, weight) * 2);
    if measured != 0 && sz.cx > 0 && (sz.cx as u32) > max_text_w && size_px > 8 {
        let scaled_px = ((f32::from(size_px) * (max_text_w as f32 / sz.cx as f32)).floor() as u16)
            .clamp(8, size_px.saturating_sub(1).max(8));
        let smaller = make_font(scaled_px, weight, face);
        if !smaller.is_null() {
            // SAFETY: replaces the temporary font on `hdc`, frees the previous font, and re-measures.
            unsafe {
                SelectObject(hdc, smaller);
                DeleteObject(font);
                font = smaller;
                apply_letter_spacing(hdc, scaled_px, weight, face);
                measured = GetTextExtentPoint32W(hdc, utf16.as_ptr(), len, &raw mut sz);
            }
        }
    }
    if measured == 0 || sz.cx <= 0 || sz.cy <= 0 {
        // SAFETY: restores the original font and frees the temporary font created above.
        unsafe {
            SelectObject(hdc, prev_font);
            DeleteObject(font);
        }
        return None;
    }
    Some((font, prev_font, sz))
}

/// Game-style text hangs from a baseline one font size below the top edge, whatever the font.
fn text_height(size_px: u16, weight: i32, cell_h: u32) -> u32 {
    if is_game_style(weight) {
        (f32::from(size_px) * 1.32).ceil() as u32
    } else {
        cell_h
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
    // SAFETY: `hdc` is a live memory DC and `utf16` has length `len`.
    let Some((font, prev_font, sz)) =
        (unsafe { select_fitted_font(hdc, &utf16, len, size_px, weight, face) })
    else {
        // SAFETY: `hdc` has no selected custom objects after `select_fitted_font` cleans up.
        unsafe { DeleteDC(hdc) };
        return None;
    };

    let pad = pad_px(size_px, weight);
    let w = (sz.cx as u32).saturating_add(pad * 2).min(MAX_CANVAS_DIM);
    let text_h = text_height(size_px, weight, sz.cy as u32);
    let h = text_h.saturating_add(pad * 2).min(512);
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
    let mut rgba = unsafe {
        let prev_bmp = SelectObject(hdc, bmp);
        std::slice::from_raw_parts_mut(bits_nn.as_ptr(), byte_len).fill(0);
        SetBkMode(hdc, TRANSPARENT);
        SetTextColor(hdc, 0x00FF_FFFF);
        let mut text_y = pad as i32;
        if is_game_style(weight) {
            SetTextAlign(hdc, TA_BASELINE);
            text_y += i32::from(size_px);
        }
        TextOutW(hdc, pad as i32, text_y, utf16.as_ptr(), len);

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

    if weight == STYLE_PROMPT {
        add_black_edge(&mut rgba, w as usize, h as usize, edge_px(size_px, weight));
    }
    Some((w, h, rgba))
}

/// Top-left corner of a `w` px wide text canvas for `paint`.
fn canvas_origin(paint: &TextPaint, px: u16, w: f32) -> (f32, f32) {
    let game_style = is_game_style(paint.weight);
    let pad = pad_px(px, paint.weight) as f32;
    // Game-style widths leave out the padding, so the letters themselves touch `paint.x`.
    let side = if game_style { pad } else { 0.0 };
    let x = match paint.align {
        1 => paint.x - w * 0.5,
        2 => paint.x - w + side,
        _ => paint.x - side,
    };
    let y = if game_style {
        paint.y - pad - f32::from(px) * (1.0 - CAP_SHARE * 0.5)
    } else {
        paint.y - pad
    };
    (x.round(), y.round())
}

#[derive(Clone, PartialEq, Eq)]
struct CacheKey {
    text: String,
    size_px: u16,
    weight: i32,
    lang: u8,
}

impl CacheKey {
    fn matches(&self, text: &str, size_px: u16, weight: i32, lang: u8) -> bool {
        self.size_px == size_px && self.weight == weight && self.lang == lang && self.text == text
    }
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

struct DynamicSlot {
    key: Option<CacheKey>,
    canvas_id: u32,
    w: u32,
    h: u32,
    last_used: u64,
}

impl DynamicSlot {
    const fn empty() -> Self {
        Self {
            key: None,
            canvas_id: 0,
            w: 0,
            h: 0,
            last_used: 0,
        }
    }

    fn clear(&mut self) {
        self.key = None;
        self.canvas_id = 0;
        self.w = 0;
        self.h = 0;
        self.last_used = 0;
    }
}

struct DynamicCache {
    ctx_key: usize,
    use_clock: u64,
    slots: [DynamicSlot; MAX_DYNAMIC_SLOTS],
}

impl DynamicCache {
    const fn new() -> Self {
        Self {
            ctx_key: 0,
            use_clock: 0,
            slots: [const { DynamicSlot::empty() }; MAX_DYNAMIC_SLOTS],
        }
    }

    fn sync_ctx(&mut self, ctx_key: usize) {
        if self.ctx_key != ctx_key {
            self.ctx_key = ctx_key;
            self.use_clock = 0;
            for slot in &mut self.slots {
                slot.clear();
            }
        }
    }

    fn lookup(
        &mut self,
        text: &str,
        size_px: u16,
        weight: i32,
        lang: u8,
    ) -> Option<(u32, u32, u32)> {
        let idx = self.slots.iter().position(|slot| {
            slot.canvas_id != 0
                && slot
                    .key
                    .as_ref()
                    .is_some_and(|k| k.matches(text, size_px, weight, lang))
        })?;
        self.use_clock = self.use_clock.saturating_add(1);
        let slot = &mut self.slots[idx];
        slot.last_used = self.use_clock;
        Some((slot.canvas_id, slot.w, slot.h))
    }

    fn select_victim_slot(&self) -> usize {
        let mut best_idx = 0;
        for (idx, slot) in self.slots.iter().enumerate().skip(1) {
            let best = &self.slots[best_idx];
            let slot_live = slot.canvas_id != 0;
            let best_live = best.canvas_id != 0;
            if (!slot_live && best_live)
                || (slot_live == best_live && slot.last_used < best.last_used)
            {
                best_idx = idx;
            }
        }
        best_idx
    }

    fn take_victim(&mut self) -> (usize, u32, u32, u32) {
        let idx = self.select_victim_slot();
        let slot = &mut self.slots[idx];
        let old = (idx, slot.canvas_id, slot.w, slot.h);
        slot.clear();
        old
    }

    fn store(
        &mut self,
        preferred_idx: usize,
        key: CacheKey,
        canvas_id: u32,
        w: u32,
        h: u32,
    ) -> u32 {
        let idx = if preferred_idx < self.slots.len() && self.slots[preferred_idx].canvas_id == 0 {
            preferred_idx
        } else {
            self.select_victim_slot()
        };
        let evicted_id = self.slots[idx].canvas_id;
        self.use_clock = self.use_clock.saturating_add(1);
        self.slots[idx] = DynamicSlot {
            key: Some(key),
            canvas_id,
            w,
            h,
            last_used: self.use_clock,
        };
        evicted_id
    }

    fn clear_canvas(&mut self, ctx_key: usize, canvas_id: u32) {
        if self.ctx_key != ctx_key {
            return;
        }
        for slot in &mut self.slots {
            if slot.canvas_id == canvas_id {
                slot.clear();
            }
        }
    }

    fn drain_ids(&mut self, out: &mut Vec<u32>) {
        self.use_clock = 0;
        for slot in &mut self.slots {
            if slot.canvas_id != 0 {
                out.push(slot.canvas_id);
                slot.clear();
            }
        }
    }

    fn reset(&mut self) {
        self.ctx_key = 0;
        self.use_clock = 0;
        for slot in &mut self.slots {
            slot.clear();
        }
    }
}

struct MeasuredEntry {
    key: CacheKey,
    w: f32,
    h: f32,
}

static CACHE: Mutex<CanvasCache> = Mutex::new(CanvasCache {
    ctx_key: 0,
    entries: Vec::new(),
});

static DYNAMIC_CACHE: Mutex<DynamicCache> = Mutex::new(DynamicCache::new());

static MEASURE_CACHE: Mutex<Vec<MeasuredEntry>> = Mutex::new(Vec::new());

unsafe fn release_canvases_only(draw_ctx: *mut c_void, destroy_canvas: Option<DestroyCanvasFn>) {
    let mut to_destroy = Vec::new();
    {
        let mut cache = CACHE
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        for entry in cache.entries.drain(..) {
            if entry.canvas_id != 0 {
                to_destroy.push(entry.canvas_id);
            }
        }
    }
    {
        let mut dyn_cache = DYNAMIC_CACHE
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        dyn_cache.drain_ids(&mut to_destroy);
    }
    if let Some(destroy_fn) = destroy_canvas {
        for id in to_destroy {
            // SAFETY: `id` was created on `draw_ctx` and removed from the cache above.
            unsafe { destroy_fn(draw_ctx, id) };
        }
    }
}

/// `immediate` skips the retries. Button labels need it: they sit next to each other, so they all
/// have to fall back to VISE's font together, with the widths measured in that font.
unsafe fn record_canvas_failure(
    draw_ctx: *mut c_void,
    destroy_canvas: Option<DestroyCanvasFn>,
    now_ms: u64,
    immediate: bool,
    reason: &str,
) {
    let attempts = FAILED_ATTEMPTS
        .fetch_add(1, Ordering::AcqRel)
        .saturating_add(1);
    if !FAILURE_LOGGED.swap(true, Ordering::AcqRel) {
        crate::log::line_nonblocking(&format!(
            "NativeQuit: CJK canvas {reason} (attempts={attempts}, immediate={immediate})"
        ));
    }
    if immediate || attempts >= MAX_CREATE_RETRIES {
        COOLDOWN_UNTIL_MS.store(
            now_ms.saturating_add(BREAKER_COOLDOWN_MS),
            Ordering::Release,
        );
        // SAFETY: `draw_ctx` and `destroy_canvas` belong to the active VISE draw callback.
        unsafe { release_canvases_only(draw_ctx, destroy_canvas) };
    }
}

/// Destroys all live CJK GPU canvases owned by this module (called on modal/toast close or
/// shutdown so we return slots to VISE's process-wide 16-canvas pool).
pub unsafe fn release_all(draw_ctx: *mut c_void, destroy_canvas: Option<DestroyCanvasFn>) {
    // SAFETY: `draw_ctx` and `destroy_canvas` belong to the active draw or shutdown teardown.
    unsafe { release_canvases_only(draw_ctx, destroy_canvas) };
    reset_breaker();
}

/// Clears cached canvas handles on plugin shutdown so re-initialization never reuses stale IDs.
pub fn reset() {
    let mut cache = CACHE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    cache.ctx_key = 0;
    cache.entries.clear();
    let mut dyn_cache = DYNAMIC_CACHE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    dyn_cache.reset();
    MEASURE_CACHE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .clear();
    reset_breaker();
}

/// Measures a CJK/non-Latin string using GDI (memoized in a CPU-only dimension cache so
/// per-frame `fit_text_px`/`layout_choices` calls never re-create GDI DCs/fonts).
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
            let side = if is_game_style(weight) {
                pad_px(px, weight) * 2
            } else {
                0
            };
            return (hit.w.saturating_sub(side) as f32, hit.h as f32);
        }
    }
    if let Ok(mcache) = MEASURE_CACHE.lock() {
        if let Some(hit) = mcache.iter().find(|e| {
            e.key.size_px == px
                && e.key.weight == weight
                && e.key.lang == lang.index()
                && e.key.text == text
        }) {
            return (hit.w, hit.h);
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
    let font = make_font(px, weight, font_face(lang, weight));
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
        apply_letter_spacing(hdc, px, weight, font_face(lang, weight));
        let ok = GetTextExtentPoint32W(hdc, utf16.as_ptr(), len, &raw mut sz);
        SelectObject(hdc, prev);
        DeleteObject(font);
        DeleteDC(hdc);
        ok
    };
    if ok != 0 && sz.cx > 0 && sz.cy > 0 {
        let res = (
            (sz.cx as u32 + if is_game_style(weight) { 0 } else { PAD_PX * 2 }) as f32,
            (sz.cy as u32 + PAD_PX * 2) as f32,
        );
        if let Ok(mut mcache) = MEASURE_CACHE.lock() {
            if mcache.len() >= MAX_MEASURE_ENTRIES {
                mcache.remove(0);
            }
            mcache.push(MeasuredEntry {
                key: CacheKey {
                    text: text.to_owned(),
                    size_px: px,
                    weight,
                    lang: lang.index(),
                },
                w: res.0,
                h: res.1,
            });
        }
        res
    } else {
        (0.0, size_px)
    }
}

unsafe fn upload_dynamic_canvas(
    api: CanvasApi,
    old: (u32, u32, u32),
    rgba: &[u8],
    w: u32,
    h: u32,
    now_ms: u64,
) -> Option<(u32, bool)> {
    let (old_cid, old_w, old_h) = old;
    let mut cid = old_cid;
    let mut created_now = false;
    if cid != 0 && (old_w != w || old_h != h) {
        if let Some(destroy_fn) = api.destroy_canvas {
            // SAFETY: `cid` was created on `api.ctx`, removed from `DYNAMIC_CACHE`, and dimensions changed.
            unsafe { destroy_fn(api.ctx, cid) };
        }
        cid = 0;
    }
    if cid == 0 {
        // SAFETY: `api.ctx` and `api.create_canvas` are valid for this draw callback.
        cid = unsafe { (api.create_canvas)(api.ctx, w, h) };
        if cid == 0 {
            // SAFETY: `api.ctx` and `api.destroy_canvas` belong to this draw callback.
            unsafe {
                record_canvas_failure(
                    api.ctx,
                    api.destroy_canvas,
                    now_ms,
                    false,
                    "create_canvas returned 0",
                );
            }
            return None;
        }
        created_now = true;
    }
    // SAFETY: `rgba` has `w * h * 4` bytes and `cid` is a live canvas on `api.ctx`.
    if unsafe { (api.update_canvas)(api.ctx, cid, rgba.as_ptr(), rgba.len(), w * 4) } == 0 {
        if let Some(destroy_fn) = api.destroy_canvas {
            // SAFETY: `cid` is not cached and failed upload; release it immediately.
            unsafe { destroy_fn(api.ctx, cid) };
        }
        // SAFETY: `api.ctx` and `api.destroy_canvas` belong to this draw callback.
        unsafe {
            record_canvas_failure(
                api.ctx,
                api.destroy_canvas,
                now_ms,
                false,
                "update_canvas returned 0",
            );
        }
        return None;
    }
    Some((cid, created_now))
}

unsafe fn acquire_dynamic_canvas(
    api: CanvasApi,
    text: &str,
    px: u16,
    weight: i32,
    lang: Lang,
    now_ms: u64,
) -> Option<(u32, u32, u32, bool)> {
    let ctx_key = api.ctx as usize;
    {
        let mut cache = DYNAMIC_CACHE
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        cache.sync_ctx(ctx_key);
        if let Some((cid, w, h)) = cache.lookup(text, px, weight, lang.index()) {
            return Some((cid, w, h, false));
        }
    }

    let (w, h, rgba) = rasterize_text_rgba(text, px, weight, font_face(lang, weight))?;
    let (victim_idx, old_cid, old_w, old_h) = {
        let mut cache = DYNAMIC_CACHE
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        cache.sync_ctx(ctx_key);
        if let Some((cid, hit_w, hit_h)) = cache.lookup(text, px, weight, lang.index()) {
            return Some((cid, hit_w, hit_h, false));
        }
        cache.take_victim()
    };

    // SAFETY: `api` holds validated callbacks for this frame and `old_cid` was detached above.
    let (cid, created_now) =
        unsafe { upload_dynamic_canvas(api, (old_cid, old_w, old_h), &rgba, w, h, now_ms)? };
    let key = CacheKey {
        text: text.to_owned(),
        size_px: px,
        weight,
        lang: lang.index(),
    };
    let (evicted_id, ctx_changed) = {
        let mut cache = DYNAMIC_CACHE
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if cache.ctx_key == ctx_key {
            (cache.store(victim_idx, key, cid, w, h), false)
        } else {
            (cid, true)
        }
    };
    if evicted_id != 0 {
        if let Some(destroy_fn) = api.destroy_canvas {
            // SAFETY: `evicted_id` was created on `api.ctx` and superseded.
            unsafe { destroy_fn(api.ctx, evicted_id) };
        }
    }
    (!ctx_changed).then_some((cid, w, h, created_now))
}

/// Draws frequently-changing CJK strings (such as per-second toast countdowns) using a small
/// dedicated LRU pool (`MAX_DYNAMIC_SLOTS`) so concurrent countdown ticks reuse their own
/// canvases without churning each other or the static text cache.
pub unsafe fn draw_dynamic_text(api: CanvasApi, text: &str, paint: TextPaint, now_ms: u64) -> bool {
    if text.is_empty() {
        return true;
    }
    let draw_ctx = api.ctx;
    let draw_canvas = api.draw_canvas;
    let destroy_canvas = api.destroy_canvas;
    let [r, g, b, a] = paint.rgba;
    let ctx_key = draw_ctx as usize;
    sync_breaker_ctx(ctx_key);
    if now_ms < COOLDOWN_UNTIL_MS.load(Ordering::Acquire) {
        return false;
    }
    let lang = crate::lang::current();
    let px = paint.size_px.round().clamp(8.0, 256.0) as u16;
    // SAFETY: `api` holds validated callbacks belonging to the active VISE draw frame.
    let Some((canvas_id, w, h, freshly_created)) =
        (unsafe { acquire_dynamic_canvas(api, text, px, paint.weight, lang, now_ms) })
    else {
        return false;
    };

    let wf = w as f32;
    let hf = h as f32;
    let (draw_x, draw_y) = canvas_origin(&paint, px, wf);
    // SAFETY: `draw_ctx`, `draw_canvas`, and `canvas_id` are valid for the active draw callback.
    let drawn =
        unsafe { draw_canvas(draw_ctx, canvas_id, draw_x, draw_y, wf, hf, r, g, b, a) != 0 };
    if drawn {
        FAILED_ATTEMPTS.store(0, Ordering::Release);
        return true;
    }
    {
        let mut cache = DYNAMIC_CACHE
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        cache.clear_canvas(ctx_key, canvas_id);
    }
    if let Some(destroy_fn) = destroy_canvas {
        // SAFETY: `canvas_id` failed draw and was cleared from `DYNAMIC_CACHE`; destroy to avoid leaking slots.
        unsafe { destroy_fn(draw_ctx, canvas_id) };
    }
    // SAFETY: `draw_ctx` and `destroy_canvas` belong to this draw callback.
    unsafe {
        record_canvas_failure(
            draw_ctx,
            destroy_canvas,
            now_ms,
            freshly_created,
            "draw_canvas returned 0",
        );
    }
    false
}

unsafe fn acquire_cached_canvas(
    api: CanvasApi,
    text: &str,
    px: u16,
    weight: i32,
    lang: Lang,
    now_ms: u64,
) -> Option<(u32, u32, u32, bool)> {
    let draw_ctx = api.ctx;
    let create_canvas = api.create_canvas;
    let update_canvas = api.update_canvas;
    let destroy_canvas = api.destroy_canvas;
    let ctx_key = draw_ctx as usize;
    let cached = {
        let mut cache = CACHE.lock().ok()?;
        if cache.ctx_key != ctx_key {
            cache.ctx_key = ctx_key;
            cache.entries.clear();
        }
        cache
            .entries
            .iter()
            .position(|e| {
                e.key.size_px == px
                    && e.key.weight == weight
                    && e.key.lang == lang.index()
                    && e.key.text == text
            })
            .map(|pos| {
                let entry = cache.entries.remove(pos);
                let hit = (entry.canvas_id, entry.w, entry.h);
                cache.entries.push(entry);
                hit
            })
    };
    if let Some((id, w, h)) = cached {
        return Some((id, w, h, false));
    }
    let (w, h, rgba) = rasterize_text_rgba(text, px, weight, font_face(lang, weight))?;
    // SAFETY: `draw_ctx` and `create_canvas` are valid for the active VISE draw callback.
    let id = unsafe { create_canvas(draw_ctx, w, h) };
    if id == 0 {
        // SAFETY: `draw_ctx` and `destroy_canvas` belong to this draw callback.
        unsafe {
            record_canvas_failure(
                draw_ctx,
                destroy_canvas,
                now_ms,
                is_game_style(weight),
                "create_canvas returned 0",
            );
        }
        return None;
    }
    // SAFETY: `rgba` holds `w * h * 4` initialized bytes and `id` was created on `draw_ctx`.
    let updated = unsafe { update_canvas(draw_ctx, id, rgba.as_ptr(), rgba.len(), w * 4) };
    if updated == 0 {
        if let Some(destroy_fn) = destroy_canvas {
            // SAFETY: `id` was created on `draw_ctx` and failed upload.
            unsafe { destroy_fn(draw_ctx, id) };
        }
        // SAFETY: `draw_ctx` and `destroy_canvas` belong to this draw callback.
        unsafe {
            record_canvas_failure(
                draw_ctx,
                destroy_canvas,
                now_ms,
                is_game_style(weight),
                "update_canvas returned 0",
            );
        }
        return None;
    }
    let mut evicted_id = 0u32;
    let mut ctx_changed = false;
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
            ctx_changed = true;
        }
    }
    if evicted_id != 0 {
        if let Some(destroy_fn) = destroy_canvas {
            // SAFETY: `evicted_id` was created on `draw_ctx` and evicted or superseded.
            unsafe { destroy_fn(draw_ctx, evicted_id) };
        }
    }
    (!ctx_changed).then_some((id, w, h, true))
}

/// Draws `text` via a cached VISE ABI 1.10 RGBA8888 canvas. Returns `true` if drawn.
pub unsafe fn draw_text(api: CanvasApi, text: &str, paint: TextPaint, now_ms: u64) -> bool {
    if text.is_empty() {
        return true;
    }
    let draw_ctx = api.ctx;
    let draw_canvas = api.draw_canvas;
    let destroy_canvas = api.destroy_canvas;
    let [r, g, b, a] = paint.rgba;
    let ctx_key = draw_ctx as usize;
    sync_breaker_ctx(ctx_key);
    if now_ms < COOLDOWN_UNTIL_MS.load(Ordering::Acquire) {
        return false;
    }
    let lang = crate::lang::current();
    let px = paint.size_px.round().clamp(8.0, 256.0) as u16;
    // SAFETY: `api` holds validated callbacks belonging to the active VISE draw frame.
    let Some((canvas_id, w, h, freshly_created)) =
        (unsafe { acquire_cached_canvas(api, text, px, paint.weight, lang, now_ms) })
    else {
        return false;
    };

    let wf = w as f32;
    let hf = h as f32;
    let (draw_x, draw_y) = canvas_origin(&paint, px, wf);
    // SAFETY: `draw_ctx`, `draw_canvas`, and `canvas_id` are valid for the active draw callback.
    let drawn =
        unsafe { draw_canvas(draw_ctx, canvas_id, draw_x, draw_y, wf, hf, r, g, b, a) != 0 };
    if drawn {
        FAILED_ATTEMPTS.store(0, Ordering::Release);
        return true;
    }
    // Evict and destroy stale canvas ID so global VISE slots never leak.
    if let Ok(mut cache) = CACHE.lock() {
        if cache.ctx_key == ctx_key {
            cache.entries.retain(|e| e.canvas_id != canvas_id);
        }
    }
    if let Some(destroy_fn) = destroy_canvas {
        // SAFETY: `canvas_id` failed draw and was evicted above; destroy to prevent slot leaks.
        unsafe { destroy_fn(draw_ctx, canvas_id) };
    }
    // SAFETY: `draw_ctx` and `destroy_canvas` belong to this draw callback.
    unsafe {
        record_canvas_failure(
            draw_ctx,
            destroy_canvas,
            now_ms,
            freshly_created,
            "draw_canvas returned 0",
        );
    }
    false
}

#[cfg(test)]
mod tests {
    use std::sync::PoisonError;

    use super::*;

    static CACHE_TEST_LOCK: Mutex<()> = Mutex::new(());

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
    fn rasterizes_traditional_chinese_text_with_jhenghei() {
        assert_eq!(font_face(Lang::ZhTw, 1), "Microsoft JhengHei UI");
        assert_eq!(font_face(Lang::ZhTw, STYLE_PROMPT), "Microsoft JhengHei UI");
        let (w, h, rgba) = rasterize_text_rgba("儲存並結束", 28, 1, "Microsoft JhengHei UI")
            .expect("rasterize zh-tw");
        assert!(w > 20 && h >= 20);
        assert_eq!(rgba.len(), (w as usize) * (h as usize) * 4);
        let lit_pixels = rgba.as_chunks::<4>().0.iter().filter(|p| p[3] > 32).count();
        assert!(
            lit_pixels > 50,
            "expected rendered Traditional Chinese glyphs, got {lit_pixels} lit pixels"
        );
    }

    #[test]
    fn button_labels_are_white_letters_with_a_black_edge_placed_by_their_middle() {
        for (text, face) in [("QUITTER", GAME_FACE), ("保存", "Microsoft YaHei UI")] {
            let px = 34;
            let (w, h, rgba) =
                rasterize_text_rgba(text, px, STYLE_PROMPT, face).expect("rasterize label");
            let row = |y: u32| {
                rgba[(y * w * 4) as usize..((y + 1) * w * 4) as usize]
                    .as_chunks::<4>()
                    .0
            };
            let lit: Vec<u32> = (0..h)
                .filter(|&y| row(y).iter().any(|p| p[3] > 200 && p[0] > 200))
                .collect();
            let (top, bottom) = (lit[0], lit[lit.len() - 1]);
            assert!(
                row(top - 1).iter().any(|p| p[3] > 100 && p[0] < 100),
                "{text} edge"
            );
            assert!(row(0).iter().all(|p| p[3] == 0), "{text} not clipped");
            assert!(row(h - 1).iter().all(|p| p[3] == 0), "{text} not clipped");
            let paint = TextPaint {
                x: 500.0,
                y: 100.0,
                size_px: f32::from(px),
                weight: STYLE_PROMPT,
                rgba: [1.0; 4],
                align: 2,
            };
            let (_, y) = canvas_origin(&paint, px, w as f32);
            let middle = y + (top + bottom + 1) as f32 * 0.5;
            assert!((middle - 100.0).abs() <= 3.0, "{text} middle at {middle}");
        }
    }

    #[test]
    fn a_label_without_canvas_sends_all_labels_to_the_host_font() {
        unsafe extern "C" fn no_canvas(_: *mut c_void, _: u32, _: u32) -> u32 {
            0
        }
        unsafe extern "C" fn update(_: *mut c_void, _: u32, _: *const u8, _: usize, _: u32) -> i32 {
            1
        }
        unsafe extern "C" fn draw(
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
        let _test_guard = CACHE_TEST_LOCK
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        reset();
        let ctx = 0xBEEFusize as *mut c_void;
        let api = CanvasApi {
            ctx,
            create_canvas: no_canvas,
            update_canvas: update,
            draw_canvas: draw,
            destroy_canvas: None,
        };
        let paint = TextPaint {
            x: 0.0,
            y: 50.0,
            size_px: 25.0,
            weight: STYLE_PROMPT,
            rgba: [1.0; 4],
            align: 2,
        };
        assert!(canvas_available(ctx, 1_000));
        // SAFETY: mock callbacks never dereference `ctx` and match the VISE ABI signatures.
        assert!(!unsafe { draw_text(api, "CANCEL", paint, 1_000) });
        assert!(!canvas_available(ctx, 1_001));
        reset();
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

        let _test_guard = CACHE_TEST_LOCK
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        reset();
        let ctx = 0xCAFEusize as *mut c_void;
        for idx in 0..(MAX_CACHE_ENTRIES + 2) {
            let label = format!("退出{idx}");
            let api = CanvasApi {
                ctx,
                create_canvas: mock_create,
                update_canvas: mock_update,
                draw_canvas: mock_draw,
                destroy_canvas: Some(mock_destroy),
            };
            let paint = TextPaint {
                x: 0.0,
                y: 0.0,
                size_px: 20.0,
                weight: 0,
                rgba: [1.0, 1.0, 1.0, 1.0],
                align: 0,
            };
            // SAFETY: mock callbacks never dereference `ctx` and match the VISE ABI signatures.
            assert!(unsafe { draw_text(api, &label, paint, 1_000) });
        }
        assert_eq!(DESTROYED_COUNT.load(Ordering::Relaxed), 2);
        assert_eq!(LAST_DESTROYED.load(Ordering::Relaxed), 2);
        reset();
        assert!(CACHE.lock().unwrap().entries.is_empty());
    }

    #[test]
    fn long_cjk_lines_clamp_within_1024_px_and_evict_on_draw_reset() {
        use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

        static NEXT_ID: AtomicU32 = AtomicU32::new(100);
        static FAIL_DRAW: AtomicBool = AtomicBool::new(false);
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
            i32::from(!FAIL_DRAW.load(Ordering::Relaxed))
        }

        let long = "保存できませんでした。もう一度お試しいただくか、保存せずに終了してください。"
            .repeat(3);
        let (w, h, _) = rasterize_text_rgba(&long, 32, 0, "Yu Gothic UI").expect("rasterize long");
        assert!(
            w <= MAX_CANVAS_DIM && h <= 512,
            "expected <= {MAX_CANVAS_DIM}px width, got {w}x{h}"
        );

        let _test_guard = CACHE_TEST_LOCK
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        reset();
        let ctx = ptr::null_mut();
        let call = |now_ms: u64| {
            let api = CanvasApi {
                ctx,
                create_canvas: mock_create,
                update_canvas: mock_update,
                draw_canvas: mock_draw,
                destroy_canvas: None,
            };
            let paint = TextPaint {
                x: 0.0,
                y: 0.0,
                size_px: 20.0,
                weight: 0,
                rgba: [1.0, 1.0, 1.0, 1.0],
                align: 0,
            };
            // SAFETY: mock callbacks match VISE ABI signatures and do not dereference `ctx`.
            unsafe { draw_text(api, "退出", paint, now_ms) }
        };
        assert!(call(1_000));
        FAIL_DRAW.store(true, Ordering::Relaxed);
        assert!(!call(1_016));
        // Stale ID was evicted despite `ctx == null`, so next frame recreates and succeeds.
        FAIL_DRAW.store(false, Ordering::Relaxed);
        assert!(call(1_032));
        assert!(NEXT_ID.load(Ordering::Relaxed) >= 102);
        reset();
    }

    #[test]
    fn external_overlay_draw_failure_trips_breaker_with_zero_leaked_canvases() {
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

        let _test_guard = CACHE_TEST_LOCK
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        reset();
        CREATED.store(0, Ordering::Relaxed);
        DESTROYED.store(0, Ordering::Relaxed);
        let ctx = 0xBEEFusize as *mut c_void;
        let call = |dynamic: bool, label: &str, now_ms: u64| {
            let api = CanvasApi {
                ctx,
                create_canvas: mock_create,
                update_canvas: mock_update,
                draw_canvas: mock_draw_fail,
                destroy_canvas: Some(mock_destroy),
            };
            let paint = TextPaint {
                x: 0.0,
                y: 0.0,
                size_px: if dynamic { 16.0 } else { 24.0 },
                weight: i32::from(!dynamic),
                rgba: [1.0, 1.0, 1.0, 1.0],
                align: 0,
            };
            // SAFETY: mock callbacks match VISE ABI signatures and never dereference `ctx`.
            unsafe {
                if dynamic {
                    draw_dynamic_text(api, label, paint, now_ms)
                } else {
                    draw_text(api, label, paint, now_ms)
                }
            }
        };

        // First call creates a canvas and draw_canvas returns 0 -> immediately destroyed & trips 2s cooldown.
        assert!(!call(false, "退出游戏", 5_000));
        assert!(!canvas_available(ctx, 5_500));
        // Subsequent calls within the 2s cooldown do not allocate or rasterize anything.
        assert!(!call(false, "保存并退出", 6_000));
        assert!(!call(true, "5秒", 6_500));
        assert_eq!(CREATED.load(Ordering::Relaxed), 1);
        assert_eq!(DESTROYED.load(Ordering::Relaxed), 1);
        // After cooldown expires, canvas_available becomes true again.
        assert!(canvas_available(ctx, 7_000));
        reset();
    }

    #[test]
    fn cache_slot_sizing_covers_concurrent_cjk_toasts_within_vise_budget() {
        // 8 static + 2 dynamic = 10 CJK canvases max, staying within VISE's 16-canvas budget
        // even alongside up to 5 button icons and 1 save spinner ring.
        const {
            assert!(MAX_CACHE_ENTRIES == 8);
            assert!(MAX_DYNAMIC_SLOTS == 2);
            assert!(MAX_CACHE_ENTRIES + MAX_DYNAMIC_SLOTS <= 10);
        }
    }

    unsafe extern "C" fn mock_draw_ok(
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

    fn test_paint(size_px: f32, align: i32) -> TextPaint {
        TextPaint {
            x: 0.0,
            y: 0.0,
            size_px,
            weight: 0,
            rgba: [1.0; 4],
            align,
        }
    }

    #[test]
    fn static_cache_holds_eight_lines_without_thrashing_across_frames() {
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
        unsafe extern "C" fn mock_destroy(_: *mut c_void, id: u32) {
            if id != 0 {
                DESTROYED.fetch_add(1, Ordering::Relaxed);
            }
        }

        let _test_guard = CACHE_TEST_LOCK
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        reset();
        CREATED.store(0, Ordering::Relaxed);
        DESTROYED.store(0, Ordering::Relaxed);

        let ctx = 0xD00Dusize as *mut c_void;
        let api = CanvasApi {
            ctx,
            create_canvas: mock_create,
            update_canvas: mock_update,
            draw_canvas: mock_draw_ok,
            destroy_canvas: Some(mock_destroy),
        };
        let paint = test_paint(18.0, 0);
        let lines = [
            "需要更新 VISE",
            "已安装 VISE 1.2.0，建议升级到 1.2.2",
            "请前往发布页下载最新运行库",
            "请求插件：NativeQuit",
            "发现 NativeQuit 更新",
            "新版本 v0.6.1 现已发布",
            "前往发布页获取更新说明",
            "退出界面随机背景现已启用",
        ];

        // 5 consecutive frames drawing all 8 static CJK lines must create once and never evict.
        for frame in 0..5u64 {
            for line in lines {
                // SAFETY: mock callbacks never dereference `ctx` and match the VISE ABI signatures.
                assert!(unsafe { draw_text(api, line, paint, 1_000 + frame * 16) });
            }
        }
        assert_eq!(CREATED.load(Ordering::Relaxed), 8);
        assert_eq!(DESTROYED.load(Ordering::Relaxed), 0);

        // Drawing a 9th distinct static line evicts the oldest (1st) entry cleanly.
        // SAFETY: mock callbacks never dereference `ctx` and match the VISE ABI signatures.
        assert!(unsafe { draw_text(api, "第九条静态文本", paint, 1_200) });
        assert_eq!(CREATED.load(Ordering::Relaxed), 9);
        assert_eq!(DESTROYED.load(Ordering::Relaxed), 1);

        // Releasing all destroys every remaining live canvas with zero leaks.
        // SAFETY: mock destroy callback matches VISE ABI and never dereferences `ctx`.
        unsafe { release_all(ctx, Some(mock_destroy)) };
        assert_eq!(DESTROYED.load(Ordering::Relaxed), 9);
        reset();
    }

    #[test]
    fn dynamic_cache_holds_two_concurrent_timers_without_thrashing_and_evicts_lru() {
        use std::sync::atomic::{AtomicU32, Ordering};

        static CREATED: AtomicU32 = AtomicU32::new(0);
        static UPDATED: AtomicU32 = AtomicU32::new(0);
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
            UPDATED.fetch_add(1, Ordering::Relaxed);
            1
        }
        unsafe extern "C" fn mock_destroy(_: *mut c_void, id: u32) {
            if id != 0 {
                DESTROYED.fetch_add(1, Ordering::Relaxed);
            }
        }

        let _test_guard = CACHE_TEST_LOCK
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        reset();
        CREATED.store(0, Ordering::Relaxed);
        UPDATED.store(0, Ordering::Relaxed);
        DESTROYED.store(0, Ordering::Relaxed);

        let ctx = 0xFACEusize as *mut c_void;
        let api = CanvasApi {
            ctx,
            create_canvas: mock_create,
            update_canvas: mock_update,
            draw_canvas: mock_draw_ok,
            destroy_canvas: Some(mock_destroy),
        };
        let paint = test_paint(15.0, 2);

        // Two concurrent countdown timers rendered across 4 frames must hit cache with zero churn.
        for frame in 0..4u64 {
            // SAFETY: mock callbacks never dereference `ctx` and match the VISE ABI signatures.
            assert!(unsafe { draw_dynamic_text(api, "14秒", paint, 2_000 + frame * 16) });
            // SAFETY: mock callbacks never dereference `ctx` and match the VISE ABI signatures.
            assert!(unsafe { draw_dynamic_text(api, "12秒", paint, 2_000 + frame * 16) });
        }
        assert_eq!(CREATED.load(Ordering::Relaxed), 2);
        assert_eq!(UPDATED.load(Ordering::Relaxed), 2);
        assert_eq!(DESTROYED.load(Ordering::Relaxed), 0);

        // Toast A ticks from "14秒" -> "13秒": evicts/reuses LRU slot ("14秒") while keeping "12秒" warm.
        // SAFETY: mock callbacks never dereference `ctx` and match the VISE ABI signatures.
        assert!(unsafe { draw_dynamic_text(api, "13秒", paint, 3_000) });
        let updates_after_tick_a = UPDATED.load(Ordering::Relaxed);
        assert_eq!(updates_after_tick_a, 3);
        // SAFETY: mock callbacks never dereference `ctx` and match the VISE ABI signatures.
        assert!(unsafe { draw_dynamic_text(api, "12秒", paint, 3_000) });
        assert_eq!(UPDATED.load(Ordering::Relaxed), updates_after_tick_a);

        // Wider dynamic string forces dimension reallocation on LRU slot ("13秒"), keeping "12秒" warm.
        let created_before = CREATED.load(Ordering::Relaxed);
        let destroyed_before = DESTROYED.load(Ordering::Relaxed);
        // SAFETY: mock callbacks never dereference `ctx` and match the VISE ABI signatures.
        assert!(unsafe { draw_dynamic_text(api, "剩余倒计时 120 秒", paint, 4_000) });
        assert_eq!(CREATED.load(Ordering::Relaxed), created_before + 1);
        assert_eq!(DESTROYED.load(Ordering::Relaxed), destroyed_before + 1);
        let updates_after_wide = UPDATED.load(Ordering::Relaxed);
        // SAFETY: mock callbacks never dereference `ctx` and match the VISE ABI signatures.
        assert!(unsafe { draw_dynamic_text(api, "12秒", paint, 4_000) });
        assert_eq!(UPDATED.load(Ordering::Relaxed), updates_after_wide);

        // Shutdown release destroys all remaining live dynamic canvases (zero leaks).
        // SAFETY: mock destroy callback matches VISE ABI and never dereferences `ctx`.
        unsafe { release_all(ctx, Some(mock_destroy)) };
        assert_eq!(
            DESTROYED.load(Ordering::Relaxed),
            CREATED.load(Ordering::Relaxed)
        );
        reset();
        assert!(DYNAMIC_CACHE
            .lock()
            .unwrap()
            .slots
            .iter()
            .all(|s| s.canvas_id == 0 && s.key.is_none()));
    }

    #[test]
    fn dynamic_cache_lru_selection_prefers_empty_then_oldest_slot() {
        let make_key = |text: &str| CacheKey {
            text: text.to_owned(),
            size_px: 15,
            weight: 0,
            lang: Lang::Zh.index(),
        };

        let mut cache = DynamicCache::new();
        cache.sync_ctx(0x1111);
        assert_eq!(cache.select_victim_slot(), 0);

        // Fill slot 0 -> empty slot 1 must be chosen next.
        assert_eq!(cache.store(0, make_key("14秒"), 10, 40, 20), 0);
        assert_eq!(cache.select_victim_slot(), 1);

        // Fill slot 1 -> oldest slot 0 (clock 1 < 2) must be chosen next.
        assert_eq!(cache.store(1, make_key("12秒"), 11, 40, 20), 0);
        assert_eq!(cache.select_victim_slot(), 0);

        // Touch slot 0 via lookup -> slot 1 becomes LRU (clock 2 < 3).
        assert_eq!(
            cache.lookup("14秒", 15, 0, Lang::Zh.index()),
            Some((10, 40, 20))
        );
        assert_eq!(cache.select_victim_slot(), 1);

        // Clear slot 0 -> empty slot 0 must be preferred over live slot 1.
        cache.clear_canvas(0x1111, 10);
        assert_eq!(cache.select_victim_slot(), 0);

        // Drain collects only remaining live canvas IDs and clears all slots.
        let mut drained = Vec::new();
        cache.drain_ids(&mut drained);
        assert_eq!(drained, vec![11]);
        assert!(cache.slots.iter().all(|s| s.canvas_id == 0));

        // Context switch clears stale handles from prior context.
        assert_eq!(cache.store(0, make_key("5秒"), 20, 32, 20), 0);
        cache.sync_ctx(0x2222);
        assert!(cache.slots.iter().all(|s| s.canvas_id == 0));
    }

    #[test]
    fn dynamic_cache_update_failure_destroys_failed_slot_without_leaks() {
        use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

        static CREATED: AtomicU32 = AtomicU32::new(0);
        static DESTROYED: AtomicU32 = AtomicU32::new(0);
        static FAIL_UPDATE: AtomicBool = AtomicBool::new(false);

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
            i32::from(!FAIL_UPDATE.load(Ordering::Relaxed))
        }
        unsafe extern "C" fn mock_destroy(_: *mut c_void, id: u32) {
            if id != 0 {
                DESTROYED.fetch_add(1, Ordering::Relaxed);
            }
        }

        let _test_guard = CACHE_TEST_LOCK
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        reset();
        CREATED.store(0, Ordering::Relaxed);
        DESTROYED.store(0, Ordering::Relaxed);
        FAIL_UPDATE.store(false, Ordering::Relaxed);

        let ctx = 0xC0DEusize as *mut c_void;
        let api = CanvasApi {
            ctx,
            create_canvas: mock_create,
            update_canvas: mock_update,
            draw_canvas: mock_draw_ok,
            destroy_canvas: Some(mock_destroy),
        };
        let paint = test_paint(15.0, 2);

        // Populate both dynamic slots.
        // SAFETY: mock callbacks never dereference `ctx` and match the VISE ABI signatures.
        assert!(unsafe { draw_dynamic_text(api, "14秒", paint, 10_000) });
        // SAFETY: mock callbacks never dereference `ctx` and match the VISE ABI signatures.
        assert!(unsafe { draw_dynamic_text(api, "12秒", paint, 10_000) });
        assert_eq!(CREATED.load(Ordering::Relaxed), 2);
        assert_eq!(DESTROYED.load(Ordering::Relaxed), 0);

        // Next tick fails `update_canvas`: the victim slot handle must be destroyed immediately.
        FAIL_UPDATE.store(true, Ordering::Relaxed);
        // SAFETY: mock callbacks never dereference `ctx` and match the VISE ABI signatures.
        assert!(!unsafe { draw_dynamic_text(api, "13秒", paint, 11_000) });
        assert_eq!(DESTROYED.load(Ordering::Relaxed), 1);

        // Releasing all destroys the surviving slot so total destroyed == total created.
        // SAFETY: mock destroy callback matches VISE ABI and never dereferences `ctx`.
        unsafe { release_all(ctx, Some(mock_destroy)) };
        assert_eq!(
            DESTROYED.load(Ordering::Relaxed),
            CREATED.load(Ordering::Relaxed)
        );
        reset();
    }
}
