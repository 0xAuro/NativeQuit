//! Runtime reader for `ttdb_ui.ttpf` UI textures used to display live exit-background previews.
//!
//! Reads the player's own local texture store on demand (no game textures are bundled with the
//! plugin). Supports `RDS5`/`ETPF` indexing, stored and RFC 1950/1951 `zlib` chunks, Gfx10 mip-0
//! detiling, and `BC7` / `BC1` block decoding directly into downscaled RGBA8888 thumbnails.
//!
//! Gfx10 tiling / mip layout and BC7 / BC1 block decoding follow `bcpack-rs`
//! (<https://github.com/Ahmet-Dedeler/bcpack-rs>, MIT OR Apache-2.0; see `THIRD-PARTY.txt`).

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

/// Maximum chunk table entries accepted from an `RDS5` header (guards against corrupt files).
const MAX_ENTRIES: u32 = 1 << 22;
/// Maximum `ETPF` texture descriptors accepted.
const MAX_TEXTURES: u32 = 1 << 21;
/// Maximum single chunk size (compressed or unpacked).
const MAX_CHUNK_BYTES: u64 = 64 << 20;
/// Maximum supported texture width or height.
const MAX_SIDE: u32 = 4096;
/// Maximum target thumbnail side (stays well below VISE's 1024 px canvas limit).
const MAX_THUMB_SIDE: u32 = 512;

/// Decoded RGBA8888 straight-alpha thumbnail ready for upload to a VISE HUD canvas.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ThumbnailRgba {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

#[derive(Clone, Copy)]
struct TexDesc {
    key: u64,
    d0: u32,
    d1: u32,
    d2: u32,
}

#[derive(Clone, Copy)]
struct ChunkMeta {
    off: u64,
    flen: u64,
    vstart: u64,
    vlen: u64,
    codec: u32,
}

#[derive(Clone, Copy)]
struct ChunkSpan {
    chunk: usize,
    from: u64,
    to: u64,
}

#[derive(Clone, Copy)]
struct MipPlace {
    w: u32,
    h: u32,
    off: u64,
    len: u64,
    pw: u32,
    ph: u32,
    ox: u32,
    oy: u32,
}

/// Opened `RDS5`/`ETPF` UI texture store.
pub struct TtpfStore {
    file: File,
    file_size: u64,
    ent: Vec<u32>,
    vstart: Vec<u64>,
    tex: Vec<TexDesc>,
}

fn rd32(buf: &[u8], off: usize) -> Option<u32> {
    let bytes: [u8; 4] = buf.get(off..off + 4)?.try_into().ok()?;
    Some(u32::from_le_bytes(bytes))
}

fn rd64(buf: &[u8], off: usize) -> Option<u64> {
    let bytes: [u8; 8] = buf.get(off..off + 8)?.try_into().ok()?;
    Some(u64::from_le_bytes(bytes))
}

fn read_exact_at(file: &mut File, off: u64, len: usize) -> Result<Vec<u8>, &'static str> {
    file.seek(SeekFrom::Start(off))
        .map_err(|_| "failed to seek texture store")?;
    let mut buf = vec![0u8; len];
    file.read_exact(&mut buf)
        .map_err(|_| "failed to read texture store")?;
    Ok(buf)
}

impl TtpfStore {
    /// Opens and indexes an `RDS5`/`ETPF` texture store at `path`.
    pub fn open(path: &Path) -> Result<Self, &'static str> {
        let mut file = File::open(path).map_err(|_| "cannot open texture store")?;
        let file_size = file
            .metadata()
            .map_err(|_| "cannot stat texture store")?
            .len();
        if file_size < 0x18 {
            return Err("texture store too short");
        }
        let hd = read_exact_at(&mut file, 0, 0x18)?;
        if &hd[..4] != b"RDS5" {
            return Err("not an RDS5 texture store");
        }
        let n = rd32(&hd, 4).ok_or("bad RDS5 header")?;
        let etpf = u64::from(rd32(&hd, 16).ok_or("bad RDS5 header")?) << 8;
        if !(2..=MAX_ENTRIES).contains(&n) {
            return Err("bad RDS5 chunk count");
        }
        let tbl_bytes = u64::from(n) * 8;
        if 0x18 + tbl_bytes > file_size {
            return Err("RDS5 chunk table exceeds file size");
        }
        let tbl = read_exact_at(&mut file, 0x18, tbl_bytes as usize)?;
        let (ent, vstart) = parse_chunk_table(&tbl, n as usize)?;
        let tex = read_etpf_index(&mut file, file_size, etpf)?;
        Ok(Self {
            file,
            file_size,
            ent,
            vstart,
            tex,
        })
    }

    fn find_tex(&self, key: u64) -> Option<TexDesc> {
        let idx = self.tex.binary_search_by_key(&key, |d| d.key).ok()?;
        self.tex.get(idx).copied()
    }

    fn chunk_at(&self, idx: usize) -> Result<ChunkMeta, &'static str> {
        if idx + 1 >= self.vstart.len() {
            return Err("chunk index out of range");
        }
        let a = self.ent[2 * idx];
        let b = self.ent[2 * idx + 1];
        let a2 = self.ent[2 * idx + 2];
        let off = u64::from(a & 0x03FF_FFFF) << 8;
        let end = u64::from(a2 & 0x03FF_FFFF) << 8;
        let v = self.vstart[idx];
        let vend = self.vstart[idx + 1];
        let pad = u64::from(b >> 20);
        if end < off || vend < v || pad > end - off || end > self.file_size {
            return Err("invalid chunk extent");
        }
        let flen = end - off;
        let vlen = vend - v;
        if flen > MAX_CHUNK_BYTES || vlen > MAX_CHUNK_BYTES {
            return Err("chunk exceeds size limit");
        }
        Ok(ChunkMeta {
            off,
            flen,
            vstart: v,
            vlen,
            codec: (a >> 24) & 0x3C,
        })
    }

    fn locate_spans(&self, a: u64, b: u64) -> Result<Vec<ChunkSpan>, &'static str> {
        if self.vstart.len() < 2 {
            return Err("store has no chunks");
        }
        let chunks = self.vstart.len() - 1;
        let mut pos = a;
        let mut spans = Vec::new();
        while pos < b {
            let i = self.vstart[..chunks].partition_point(|&v| v <= pos);
            if i == 0 {
                return Err("texture lies before first chunk");
            }
            let c = self.chunk_at(i - 1)?;
            if c.vlen == 0 || pos < c.vstart || pos >= c.vstart + c.vlen {
                return Err("texture range not covered by chunks");
            }
            let end = b.min(c.vstart + c.vlen);
            spans.push(ChunkSpan {
                chunk: i - 1,
                from: pos - c.vstart,
                to: end - c.vstart,
            });
            pos = end;
            if spans.len() > 4096 {
                return Err("texture spans too many chunks");
            }
        }
        Ok(spans)
    }

    fn read_chunk_unpacked(&mut self, idx: usize) -> Result<Vec<u8>, &'static str> {
        let c = self.chunk_at(idx)?;
        let raw = if c.flen > 0 {
            read_exact_at(&mut self.file, c.off, c.flen as usize)?
        } else {
            Vec::new()
        };
        let vlen = c.vlen as usize;
        match c.codec {
            0x00 => {
                if raw.len() < vlen {
                    return Err("stored chunk shorter than expected");
                }
                Ok(raw[..vlen].to_vec())
            }
            0x20 => {
                if vlen == 0 {
                    return Ok(Vec::new());
                }
                inflate_zlib(&raw, vlen)
            }
            _ => Err("unsupported chunk codec"),
        }
    }

    /// Decodes texture `key` into a downscaled RGBA8888 thumbnail (`<= 512 px` per side).
    pub fn decode_thumbnail(&mut self, key: u64) -> Result<ThumbnailRgba, &'static str> {
        let td = self.find_tex(key).ok_or("texture key not found")?;
        let meta = parse_tex_meta(td)?;
        let (place, stride) = mip_level0(
            meta.elem,
            meta.tile_mode,
            meta.w,
            meta.h,
            meta.mips,
            meta.non_tail,
        )
        .ok_or("unsupported mip layout")?;
        if place.len > MAX_CHUNK_BYTES || stride > (1u64 << 36) {
            return Err("texture allocation too large");
        }
        let _ = self.locate_spans(meta.vstart, meta.vstart.saturating_add(stride))?;
        let spans = self.locate_spans(
            meta.vstart.saturating_add(place.off),
            meta.vstart
                .saturating_add(place.off)
                .saturating_add(place.len),
        )?;
        let mut gfx10 = Vec::with_capacity(place.len as usize);
        for sp in spans {
            let chunk = self.read_chunk_unpacked(sp.chunk)?;
            let from = sp.from as usize;
            let to = sp.to as usize;
            let slice = chunk
                .get(from..to)
                .ok_or("decoded range exceeds chunk bounds")?;
            gfx10.extend_from_slice(slice);
        }
        let (blocks, bw, bh) = detile_checked(meta.elem, &gfx10, place, meta.tile_mode)?;
        decode_blocks_to_thumbnail(&blocks, bw, bh, meta)
    }
}

#[derive(Clone, Copy)]
struct TexMeta {
    w: u32,
    h: u32,
    mips: u32,
    non_tail: u32,
    tile_mode: u32,
    vstart: u64,
    elem: usize,
    bc7: bool,
}

fn parse_tex_meta(td: TexDesc) -> Result<TexMeta, &'static str> {
    let w = (td.d0 & 0x3FFF) + 1;
    let h = ((td.d0 >> 14) & 0x3FFF) + 1;
    let mips = ((td.d0 >> 28) + (td.d1 & 7)).max(1);
    let non_tail = td.d1 & 7;
    let dimension = (td.d1 >> 21) & 3;
    let dxgi = (td.d1 & 0x3FF) >> 3;
    let array_size = ((td.d1 >> 10) & 0x7FF) + 1;
    let tile_mode = (td.d1 >> 24) & 0xF;
    let vstart = u64::from(td.d2 & 0x001F_FFFF) << 12;

    let (elem, bc7) = match dxgi {
        70..=72 => (8, false),
        97..=99 => (16, true),
        _ => return Err("unsupported DXGI texture format"),
    };
    if dimension != 1 || array_size != 1 || tile_mode > 3 {
        return Err("unsupported texture layout");
    }
    if w > MAX_SIDE || h > MAX_SIDE {
        return Err("texture dimensions exceed limit");
    }
    let max_mips = 32 - w.max(h).leading_zeros();
    if mips > max_mips {
        return Err("invalid mip count");
    }
    Ok(TexMeta {
        w,
        h,
        mips,
        non_tail,
        tile_mode,
        vstart,
        elem,
        bc7,
    })
}

fn parse_chunk_table(tbl: &[u8], n: usize) -> Result<(Vec<u32>, Vec<u64>), &'static str> {
    let mut ent = Vec::with_capacity(n * 2);
    let mut vstart = Vec::with_capacity(n);
    for i in 0..n {
        let a = rd32(tbl, 8 * i).ok_or("truncated chunk table")?;
        let b = rd32(tbl, 8 * i + 4).ok_or("truncated chunk table")?;
        ent.push(a);
        ent.push(b);
        vstart.push((u64::from(a >> 30) | (u64::from(b & 0x000F_FFFF) << 2)) << 12);
    }
    Ok((ent, vstart))
}

fn read_etpf_index(
    file: &mut File,
    file_size: u64,
    etpf: u64,
) -> Result<Vec<TexDesc>, &'static str> {
    if etpf.saturating_add(16) > file_size {
        return Err("missing ETPF header");
    }
    let eh = read_exact_at(file, etpf, 16)?;
    if &eh[..4] != b"ETPF" {
        return Err("invalid ETPF magic");
    }
    let count = rd32(&eh, 8).ok_or("bad ETPF count")?;
    let idx_bytes = u64::from(count).saturating_mul(24);
    if count == 0
        || count > MAX_TEXTURES
        || etpf.saturating_add(16).saturating_add(idx_bytes) > file_size
    {
        return Err("bad ETPF index size");
    }
    let idx = read_exact_at(file, etpf + 16, idx_bytes as usize)?;
    let n = count as usize;
    let mut tex = Vec::with_capacity(n);
    for i in 0..n {
        let d_off = 16 * i;
        let k_off = 16 * n + 8 * i;
        tex.push(TexDesc {
            key: rd64(&idx, k_off).ok_or("truncated ETPF keys")?,
            d0: rd32(&idx, d_off).ok_or("truncated ETPF desc")?,
            d1: rd32(&idx, d_off + 4).ok_or("truncated ETPF desc")?,
            d2: rd32(&idx, d_off + 8).ok_or("truncated ETPF desc")?,
        });
    }
    tex.sort_by_key(|d| d.key);
    Ok(tex)
}

// ============================================================================
// Direct block-averaged RGBA8888 thumbnail decoding
// ============================================================================

/// Computes the block-aligned downscale factor (`block_step * 4` pixels per output pixel)
/// so both thumbnail dimensions fit within `MAX_THUMB_SIDE` (`512`).
fn choose_block_step(bw: usize, bh: usize) -> usize {
    let max_b = bw.max(bh);
    let max_out = MAX_THUMB_SIDE as usize;
    max_b.div_ceil(max_out).max(1)
}

fn average_block_rgba(px: &[[u8; 4]; 16]) -> [u32; 4] {
    let mut sum = [0u32; 4];
    for p in px {
        sum[0] += u32::from(p[0]);
        sum[1] += u32::from(p[1]);
        sum[2] += u32::from(p[2]);
        sum[3] += u32::from(p[3]);
    }
    sum
}

fn decode_blocks_to_thumbnail(
    blocks: &[u8],
    bw: usize,
    bh: usize,
    meta: TexMeta,
) -> Result<ThumbnailRgba, &'static str> {
    if bw == 0 || bh == 0 {
        return Err("empty texture blocks");
    }
    let step = choose_block_step(bw, bh);
    let out_w = (bw / step).max(1);
    let out_h = (bh / step).max(1);
    let mut rgba = vec![0u8; out_w * out_h * 4];
    let samples = (step * step * 16) as u32;
    let half = samples / 2;

    for oy in 0..out_h {
        for ox in 0..out_w {
            let mut sum = [0u32; 4];
            for sy in 0..step {
                let by = (oy * step + sy).min(bh - 1);
                for sx in 0..step {
                    let bx = (ox * step + sx).min(bw - 1);
                    let off = (by * bw + bx) * meta.elem;
                    let blk = blocks
                        .get(off..off + meta.elem)
                        .ok_or("block slice out of range")?;
                    let px = if meta.bc7 {
                        bc7_decode_block(blk)
                    } else {
                        bc1_decode_block(blk)
                    };
                    let bsum = average_block_rgba(&px);
                    for k in 0..4 {
                        sum[k] += bsum[k];
                    }
                }
            }
            let dst = (oy * out_w + ox) * 4;
            for k in 0..4 {
                rgba[dst + k] = ((sum[k] + half) / samples).min(255) as u8;
            }
        }
    }

    Ok(ThumbnailRgba {
        width: out_w as u32,
        height: out_h as u32,
        rgba,
    })
}

// ============================================================================
// RFC 1950 / 1951 zlib inflate
// ============================================================================

const FAST_BITS: usize = 10;
const FAST_MASK: usize = (1 << FAST_BITS) - 1;

const LEN_BASE: [u16; 29] = [
    3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115, 131,
    163, 195, 227, 258,
];
const LEN_EXTRA: [u8; 29] = [
    0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0,
];
const DIST_BASE: [u16; 30] = [
    1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537,
    2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577,
];
const DIST_EXTRA: [u8; 30] = [
    0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13,
    13,
];
const CL_ORDER: [usize; 19] = [
    16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15,
];

struct BitReader<'a> {
    src: &'a [u8],
    pos: usize,
    buf: u64,
    cnt: u32,
}

impl<'a> BitReader<'a> {
    const fn new(src: &'a [u8]) -> Self {
        Self {
            src,
            pos: 0,
            buf: 0,
            cnt: 0,
        }
    }

    fn refill(&mut self) {
        while self.cnt <= 56 && self.pos < self.src.len() {
            self.buf |= u64::from(self.src[self.pos]) << self.cnt;
            self.pos += 1;
            self.cnt += 8;
        }
    }

    fn take(&mut self, bits: u32) -> Option<u32> {
        if bits == 0 {
            return Some(0);
        }
        if self.cnt < bits {
            self.refill();
        }
        if self.cnt < bits {
            return None;
        }
        let mask = if bits == 32 {
            u64::from(u32::MAX)
        } else {
            (1u64 << bits) - 1
        };
        let v = (self.buf & mask) as u32;
        self.buf >>= bits;
        self.cnt -= bits;
        Some(v)
    }

    fn align_byte(&mut self) {
        let drop = self.cnt & 7;
        self.buf >>= drop;
        self.cnt -= drop;
    }
}

struct HuffTable {
    count: [u16; 16],
    sym: [u16; 288],
    fast: [u16; 1 << FAST_BITS],
}

impl HuffTable {
    fn new_empty() -> Box<Self> {
        Box::new(Self {
            count: [0; 16],
            sym: [0; 288],
            fast: [0; 1 << FAST_BITS],
        })
    }

    fn build(&mut self, lens: &[u8]) -> bool {
        self.count.fill(0);
        for &l in lens {
            if usize::from(l) >= self.count.len() {
                return false;
            }
            self.count[usize::from(l)] += 1;
        }
        let mut left: i32 = 1;
        for &cnt in self.count.iter().skip(1) {
            left = (left << 1) - i32::from(cnt);
            if left < 0 {
                return false;
            }
        }
        let mut offs = [0u16; 16];
        for l in 1..15 {
            offs[l + 1] = offs[l] + self.count[l];
        }
        for (s, &l) in lens.iter().enumerate() {
            if l != 0 {
                let slot = usize::from(offs[usize::from(l)]);
                offs[usize::from(l)] += 1;
                if slot >= self.sym.len() {
                    return false;
                }
                self.sym[slot] = s as u16;
            }
        }
        self.build_fast_table(lens);
        true
    }

    fn build_fast_table(&mut self, lens: &[u8]) {
        self.fast.fill(0);
        self.count[0] = 0;
        let mut code = 0u32;
        let mut next = [0u32; 16];
        for l in 1..16 {
            code = (code + u32::from(self.count[l - 1])) << 1;
            next[l] = code;
        }
        for (s, &l_u8) in lens.iter().enumerate() {
            let l = usize::from(l_u8);
            if l == 0 {
                continue;
            }
            let c = next[l];
            next[l] += 1;
            if l <= FAST_BITS {
                let mut rev = 0usize;
                for i in 0..l {
                    rev |= (((c >> i) & 1) as usize) << (l - 1 - i);
                }
                let entry = ((l as u16) << 9) | (s as u16);
                let step = 1usize << l;
                let mut k = rev;
                while k < (1 << FAST_BITS) {
                    self.fast[k] = entry;
                    k += step;
                }
            }
        }
    }

    fn decode(&self, br: &mut BitReader<'_>) -> Option<usize> {
        if br.cnt < 15 {
            br.refill();
        }
        let e = self.fast[(br.buf as usize) & FAST_MASK];
        if e != 0 {
            let l = u32::from(e >> 9);
            if l > br.cnt {
                return None;
            }
            br.buf >>= l;
            br.cnt -= l;
            return Some(usize::from(e & 511));
        }
        let mut code: i32 = 0;
        let mut first: i32 = 0;
        let mut index: i32 = 0;
        for l in 1..16u32 {
            if l > br.cnt {
                return None;
            }
            code |= ((br.buf >> (l - 1)) & 1) as i32;
            let c = i32::from(self.count[l as usize]);
            if code - c < first {
                br.buf >>= l;
                br.cnt -= l;
                let pos = (index + (code - first)) as usize;
                return self.sym.get(pos).map(|&v| usize::from(v));
            }
            index += c;
            first = (first + c) << 1;
            code <<= 1;
        }
        None
    }
}

fn inflate_stored_block(
    br: &mut BitReader<'_>,
    out: &mut Vec<u8>,
    cap: usize,
) -> Result<(), &'static str> {
    br.align_byte();
    let len = br.take(16).ok_or("zlib stream truncated")?;
    let nlen = br.take(16).ok_or("zlib stream truncated")?;
    if (len ^ 0xFFFF) != nlen {
        return Err("bad zlib stored block");
    }
    for _ in 0..len {
        if out.len() >= cap {
            break;
        }
        let b = br.take(8).ok_or("zlib stream truncated")?;
        out.push(b as u8);
    }
    Ok(())
}

fn read_dynamic_trees(
    br: &mut BitReader<'_>,
    lit: &mut HuffTable,
    dist: &mut HuffTable,
) -> Result<(), &'static str> {
    let nlit = br.take(5).ok_or("zlib stream truncated")? as usize + 257;
    let ndist = br.take(5).ok_or("zlib stream truncated")? as usize + 1;
    let hc = br.take(4).ok_or("zlib stream truncated")? as usize + 4;
    if nlit > 286 || ndist > 30 {
        return Err("bad zlib dynamic header");
    }
    let mut cl = [0u8; 19];
    for i in 0..hc {
        cl[CL_ORDER[i]] = br.take(3).ok_or("zlib stream truncated")? as u8;
    }
    if !lit.build(&cl) {
        return Err("bad zlib code-length tree");
    }
    let total = nlit + ndist;
    let mut lens = [0u8; 320];
    let mut i = 0usize;
    while i < total {
        let s = lit.decode(br).ok_or("bad zlib code lengths")?;
        let (fill, rep) = decode_cl_run(br, s, i, &lens)?;
        if i + rep > total {
            return Err("zlib code lengths overflow");
        }
        for slot in &mut lens[i..i + rep] {
            *slot = fill;
        }
        i += rep;
    }
    if lens[256] == 0 {
        return Err("zlib block missing end-of-block symbol");
    }
    let mut dist_lens = [0u8; 30];
    dist_lens[..ndist].copy_from_slice(&lens[nlit..nlit + ndist]);
    if !lit.build(&lens[..nlit]) || !dist.build(&dist_lens[..ndist]) {
        return Err("bad zlib Huffman tree");
    }
    Ok(())
}

fn decode_cl_run(
    br: &mut BitReader<'_>,
    sym: usize,
    pos: usize,
    lens: &[u8; 320],
) -> Result<(u8, usize), &'static str> {
    match sym {
        0..=15 => Ok((sym as u8, 1)),
        16 => {
            if pos == 0 {
                return Err("bad zlib repeat code");
            }
            let extra = br.take(2).ok_or("zlib stream truncated")? as usize;
            Ok((lens[pos - 1], 3 + extra))
        }
        17 => {
            let extra = br.take(3).ok_or("zlib stream truncated")? as usize;
            Ok((0, 3 + extra))
        }
        18 => {
            let extra = br.take(7).ok_or("zlib stream truncated")? as usize;
            Ok((0, 11 + extra))
        }
        _ => Err("bad zlib code-length symbol"),
    }
}

fn build_fixed_trees(lit: &mut HuffTable, dist: &mut HuffTable) -> Result<(), &'static str> {
    let mut lit_lens = [0u8; 288];
    lit_lens[..144].fill(8);
    lit_lens[144..256].fill(9);
    lit_lens[256..280].fill(7);
    lit_lens[280..288].fill(8);
    let dist_lens = [5u8; 30];
    if !lit.build(&lit_lens) || !dist.build(&dist_lens) {
        return Err("failed to build fixed Huffman tables");
    }
    Ok(())
}

fn inflate_huffman_block(
    br: &mut BitReader<'_>,
    lit: &HuffTable,
    dist: &HuffTable,
    out: &mut Vec<u8>,
    cap: usize,
) -> Result<(), &'static str> {
    while out.len() < cap {
        let sym = lit.decode(br).ok_or("bad zlib literal/length symbol")?;
        if sym < 256 {
            out.push(sym as u8);
            continue;
        }
        if sym == 256 {
            return Ok(());
        }
        let lidx = sym - 257;
        if lidx >= LEN_BASE.len() {
            return Err("bad zlib length code");
        }
        let extra_len = br
            .take(u32::from(LEN_EXTRA[lidx]))
            .ok_or("zlib stream truncated")? as usize;
        let run_len = (usize::from(LEN_BASE[lidx]) + extra_len).min(cap - out.len());
        let didx = dist.decode(br).ok_or("bad zlib distance symbol")?;
        if didx >= DIST_BASE.len() {
            return Err("bad zlib distance code");
        }
        let extra_dist = br
            .take(u32::from(DIST_EXTRA[didx]))
            .ok_or("zlib stream truncated")? as usize;
        let back = usize::from(DIST_BASE[didx]) + extra_dist;
        if back == 0 || back > out.len() {
            return Err("zlib distance before output start");
        }
        for _ in 0..run_len {
            let b = out[out.len() - back];
            out.push(b);
        }
    }
    Ok(())
}

/// Inflates an RFC 1950 `zlib` stream into exactly `cap` output bytes.
pub(crate) fn inflate_zlib(src: &[u8], cap: usize) -> Result<Vec<u8>, &'static str> {
    if src.len() < 2 {
        return Err("zlib stream too short");
    }
    let cmf = u16::from(src[0]);
    let flg = u16::from(src[1]);
    if (cmf & 15) != 8
        || (cmf >> 4) > 7
        || !((cmf << 8) | flg).is_multiple_of(31)
        || (flg & 0x20) != 0
    {
        return Err("invalid zlib header");
    }
    let mut br = BitReader::new(&src[2..]);
    let mut out = Vec::with_capacity(cap);
    let mut lit = HuffTable::new_empty();
    let mut dist = HuffTable::new_empty();
    loop {
        let is_final = br.take(1).ok_or("zlib stream truncated")?;
        let btype = br.take(2).ok_or("zlib stream truncated")?;
        match btype {
            0 => inflate_stored_block(&mut br, &mut out, cap)?,
            1 => {
                build_fixed_trees(&mut lit, &mut dist)?;
                inflate_huffman_block(&mut br, &lit, &dist, &mut out, cap)?;
            }
            2 => {
                read_dynamic_trees(&mut br, &mut lit, &mut dist)?;
                inflate_huffman_block(&mut br, &lit, &dist, &mut out, cap)?;
            }
            _ => return Err("bad zlib block type"),
        }
        if out.len() >= cap {
            return Ok(out);
        }
        if is_final != 0 {
            return Err("zlib stream ended before expected size");
        }
    }
}

// ============================================================================
// Gfx10 mip-0 placement and detiling (bcpack-rs src/ttpf.rs)
// ============================================================================

const fn block_pattern(elem: usize, tile_mode: u32) -> &'static [u8] {
    if elem == 8 {
        if tile_mode == 0 {
            b"xyxxyyxyxyxyx"
        } else {
            b"xyyxxyxyx"
        }
    } else if tile_mode == 0 {
        b"xyxyyxyxyxyx"
    } else {
        b"yyxxyxyx"
    }
}

fn tile_dims(pat: &[u8]) -> (u32, u32) {
    let mut xs = 0u32;
    for &b in pat {
        xs += u32::from(b == b'x');
    }
    let ys = (pat.len() as u32) - xs;
    (1u32 << xs, 1u32 << ys)
}

fn mip_level0(
    elem: usize,
    tile_mode: u32,
    w: u32,
    h: u32,
    mips: u32,
    non_tail: u32,
) -> Option<(MipPlace, u64)> {
    if non_tail > mips
        || w == 0
        || h == 0
        || w > 16384
        || h > 16384
        || mips == 0
        || mips > 32
        || tile_mode > 3
    {
        return None;
    }
    let pat = block_pattern(elem, tile_mode);
    let (bw, bh) = tile_dims(pat);
    let tw = bw * 4;
    let th = bh * 4;
    let tile_bytes = u64::from(bw) * u64::from(bh) * (elem as u64);
    let max_in_tail = if tile_mode == 0 { 12 } else { 8 };
    let elw = |i: u32| (w >> i).max(1).div_ceil(4);
    let elh = |i: u32| (h >> i).max(1).div_ceil(4);
    let tail = (non_tail..mips)
        .find(|&i| elw(i) <= bw / 2 && elh(i) <= bh && mips - i <= max_in_tail)
        .unwrap_or(mips);

    let mut pos = 0u64;
    let mut place0 = None;
    if tail < mips {
        pos = tile_bytes;
        let mw = (64 / elem) as u32;
        for i in tail..mips {
            let (ox, oy) = tail_slot_offset(max_in_tail - 1 - (i - tail), mw);
            if ox + elw(i) > bw || oy + elh(i) > bh {
                return None;
            }
            if i == 0 {
                place0 = Some(MipPlace {
                    w,
                    h,
                    off: 0,
                    len: tile_bytes,
                    pw: tw,
                    ph: th,
                    ox: ox * 4,
                    oy: oy * 4,
                });
            }
        }
    }
    for i in (0..tail).rev() {
        let nx = elw(i).div_ceil(bw);
        let ny = elh(i).div_ceil(bh);
        let ln = u64::from(nx) * u64::from(ny) * tile_bytes;
        if i == 0 {
            place0 = Some(MipPlace {
                w,
                h,
                off: pos,
                len: ln,
                pw: nx * tw,
                ph: ny * th,
                ox: 0,
                oy: 0,
            });
        }
        pos = pos.checked_add(ln)?;
    }
    Some((place0?, pos))
}

fn tail_slot_offset(slot: u32, mw: u32) -> (u32, u32) {
    let at = if slot > 6 { 16u32 << slot } else { slot << 8 };
    let morton = at >> 8;
    let mut mx = 0u32;
    let mut my = 0u32;
    for bit in 0..8u32 {
        my |= ((morton >> (2 * bit)) & 1) << bit;
        mx |= ((morton >> (2 * bit + 1)) & 1) << bit;
    }
    (mx * mw, my * 4)
}

fn build_tile_lut(pat: &[u8]) -> (Vec<usize>, Vec<usize>) {
    let count = 1usize << pat.len();
    let mut lx = vec![0usize; count];
    let mut ly = vec![0usize; count];
    for j in 0..count {
        let mut x = 0usize;
        let mut y = 0usize;
        let mut xi = 0u32;
        let mut yi = 0u32;
        for (b, &axis) in pat.iter().enumerate() {
            let bit = (j >> b) & 1;
            if axis == b'x' {
                x |= bit << xi;
                xi += 1;
            } else {
                y |= bit << yi;
                yi += 1;
            }
        }
        lx[j] = x;
        ly[j] = y;
    }
    (lx, ly)
}

fn detile_checked(
    elem: usize,
    data: &[u8],
    pl: MipPlace,
    tile_mode: u32,
) -> Result<(Vec<u8>, usize, usize), &'static str> {
    let pwb = (pl.pw / 4) as usize;
    let phb = (pl.ph / 4) as usize;
    let bw = pl.w.div_ceil(4) as usize;
    let bh = pl.h.div_ceil(4) as usize;
    let ox = (pl.ox / 4) as usize;
    let oy = (pl.oy / 4) as usize;
    if !pl.pw.is_multiple_of(4)
        || !pl.ph.is_multiple_of(4)
        || !pl.ox.is_multiple_of(4)
        || !pl.oy.is_multiple_of(4)
        || pwb * phb * elem != data.len()
        || ox + bw > pwb
        || oy + bh > phb
        || data.is_empty()
    {
        return Err("invalid tiled mip dimensions");
    }
    let n = data.len() / elem;
    let bits = (usize::BITS - 1 - n.leading_zeros()) as usize;
    let full_pat = block_pattern(elem, tile_mode);
    let pat = &full_pat[..full_pat.len().min(bits)];
    let (tile_w, tile_h) = tile_dims(pat);
    let (tw, th) = (tile_w as usize, tile_h as usize);
    let (lx, ly) = build_tile_lut(pat);
    let tl = pat.len();
    let mask = (1usize << tl) - 1;
    let tpr = pwb.div_ceil(tw).max(1);

    let mut lin = vec![0u8; pwb * phb * elem];
    for i in 0..n {
        let k = i >> tl;
        let x = (k % tpr) * tw + lx[i & mask];
        let y = (k / tpr) * th + ly[i & mask];
        if x >= pwb || y >= phb {
            return Err("tiled allocation out of grid bounds");
        }
        let dst = (y * pwb + x) * elem;
        lin[dst..dst + elem].copy_from_slice(&data[i * elem..(i + 1) * elem]);
    }
    let mut out = vec![0u8; bw * bh * elem];
    for y in 0..bh {
        let src = ((y + oy) * pwb + ox) * elem;
        let dst = y * bw * elem;
        out[dst..dst + bw * elem].copy_from_slice(&lin[src..src + bw * elem]);
    }
    Ok((out, bw, bh))
}

// ============================================================================
// BC7 and BC1 block pixel decoders (bcpack-rs src/bc7.rs & src/pixels.rs)
// ============================================================================

const SUBSETS: [usize; 8] = [3, 2, 3, 2, 1, 1, 1, 2];
const CHANNEL_BITS: [[u8; 4]; 8] = [
    [4, 4, 4, 0],
    [6, 6, 6, 0],
    [5, 5, 5, 0],
    [7, 7, 7, 0],
    [5, 5, 5, 6],
    [7, 7, 7, 8],
    [7, 7, 7, 7],
    [5, 5, 5, 5],
];
const INDEX_BITS: [[u8; 2]; 8] = [
    [3, 0],
    [3, 0],
    [2, 0],
    [2, 0],
    [3, 2],
    [2, 2],
    [4, 0],
    [2, 0],
];
const PARTITION_BITS: [u32; 8] = [4, 6, 6, 6, 0, 0, 0, 6];
const ANCHOR_2: [u8; 64] = [
    15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 2, 8, 2, 2, 8, 8, 15, 2, 8,
    2, 2, 8, 8, 2, 2, 15, 15, 6, 8, 2, 8, 15, 15, 2, 8, 2, 2, 2, 15, 15, 6, 6, 2, 6, 8, 15, 15, 2,
    2, 15, 15, 15, 15, 15, 2, 2, 15,
];
const ANCHOR_3A: [u8; 64] = [
    3, 3, 15, 15, 8, 3, 15, 15, 8, 8, 6, 6, 6, 5, 3, 3, 3, 3, 8, 15, 3, 3, 6, 10, 5, 8, 8, 6, 8, 5,
    15, 15, 8, 15, 3, 5, 6, 10, 8, 15, 15, 3, 15, 5, 15, 15, 15, 15, 3, 15, 5, 5, 5, 8, 5, 10, 5,
    10, 8, 13, 15, 12, 3, 3,
];
const ANCHOR_3B: [u8; 64] = [
    15, 8, 8, 3, 15, 15, 3, 8, 15, 15, 15, 15, 15, 15, 15, 8, 15, 8, 15, 3, 15, 8, 15, 8, 3, 15, 6,
    10, 15, 15, 10, 8, 15, 3, 15, 10, 10, 8, 9, 10, 6, 15, 8, 15, 3, 6, 6, 8, 15, 3, 15, 15, 15,
    15, 15, 15, 15, 15, 15, 15, 3, 15, 15, 8,
];
const WEIGHTS_2: [u8; 4] = [0, 21, 43, 64];
const WEIGHTS_3: [u8; 8] = [0, 9, 18, 27, 37, 46, 55, 64];
const WEIGHTS_4: [u8; 16] = [0, 4, 9, 13, 17, 21, 26, 30, 34, 38, 43, 47, 51, 55, 60, 64];
const PARTITION_2: [u32; 64] = [
    0x5050_5050,
    0x4040_4040,
    0x5454_5454,
    0x5450_5040,
    0x5040_4000,
    0x5554_5450,
    0x5554_5040,
    0x5450_4000,
    0x5040_0000,
    0x5555_5450,
    0x5554_4000,
    0x5440_0000,
    0x5555_5440,
    0x5555_0000,
    0x5555_5500,
    0x5500_0000,
    0x5515_0100,
    0x0000_4054,
    0x1501_0000,
    0x0040_5054,
    0x0000_4050,
    0x1505_0100,
    0x0501_0000,
    0x4050_5054,
    0x0040_4050,
    0x0501_0100,
    0x1414_1414,
    0x0514_1450,
    0x0115_5440,
    0x0055_5500,
    0x1501_4054,
    0x0541_4150,
    0x4444_4444,
    0x5500_5500,
    0x1144_1144,
    0x0505_5050,
    0x0550_0550,
    0x1111_4444,
    0x4114_4114,
    0x4411_1144,
    0x1505_5054,
    0x0105_5040,
    0x0504_1050,
    0x0545_5150,
    0x1441_4114,
    0x5005_0550,
    0x4141_1414,
    0x0014_1400,
    0x0004_1504,
    0x0010_5410,
    0x1054_1000,
    0x0415_0400,
    0x5041_0514,
    0x4105_1450,
    0x0541_5014,
    0x1405_4150,
    0x4105_0514,
    0x4150_5014,
    0x4001_1554,
    0x5415_0140,
    0x5050_5500,
    0x0055_5050,
    0x1515_1010,
    0x5454_0404,
];
const PARTITION_3: [u32; 64] = [
    0xAA68_5050,
    0x6A5A_5040,
    0x5A5A_4200,
    0x5450_A0A8,
    0xA5A5_0000,
    0xA0A0_5050,
    0x5555_A0A0,
    0x5A5A_5050,
    0xAA55_0000,
    0xAA55_5500,
    0xAAAA_5500,
    0x9090_9090,
    0x9494_9494,
    0xA4A4_A4A4,
    0xA9A5_9450,
    0x2A0A_4250,
    0xA594_5040,
    0x0A42_5054,
    0xA5A5_A500,
    0x55A0_A0A0,
    0xA8A8_5454,
    0x6A6A_4040,
    0xA4A4_5000,
    0x1A1A_0500,
    0x0050_A4A4,
    0xAAA5_9090,
    0x1469_6914,
    0x6969_1400,
    0xA085_85A0,
    0xAA82_1414,
    0x50A4_A450,
    0x6A5A_0200,
    0xA9A5_8000,
    0x5090_A0A8,
    0xA8A0_9050,
    0x2424_2424,
    0x00AA_5500,
    0x2492_4924,
    0x2449_9224,
    0x50A5_0A50,
    0x500A_A550,
    0xAAAA_4444,
    0x6666_0000,
    0xA5A0_A5A0,
    0x50A0_50A0,
    0x6928_6928,
    0x44AA_AA44,
    0x6666_6600,
    0xAA44_4444,
    0x54A8_54A8,
    0x9580_9580,
    0x9696_9600,
    0xA854_54A8,
    0x8095_9580,
    0xAA14_1414,
    0x9696_0000,
    0xAAAA_1414,
    0xA050_50A0,
    0xA0A5_A5A0,
    0x9600_0000,
    0x4080_4080,
    0xA9A8_A9A8,
    0xAAAA_AA44,
    0x2A4A_5254,
];

struct Bits128 {
    lo: u64,
    hi: u64,
    at: u32,
}

impl Bits128 {
    fn take(&mut self, n: u32) -> u32 {
        let mut x = 0u32;
        if n > 0 && self.at < 128 {
            let v = if self.at >= 64 {
                self.hi >> (self.at - 64)
            } else if self.at == 0 {
                self.lo
            } else {
                (self.lo >> self.at) | (self.hi << (64 - self.at))
            };
            x = (v & ((1u64 << n) - 1)) as u32;
        }
        self.at += n;
        x
    }
}

#[derive(Clone, Copy)]
struct Bc7Ctl {
    mode: usize,
    partition: usize,
    rotation: usize,
    index_selection: u8,
}

impl Bc7Ctl {
    const fn has_pbits(self) -> bool {
        matches!(self.mode, 0 | 1 | 3 | 6 | 7)
    }

    fn precision(self) -> [u8; 4] {
        let mut p = CHANNEL_BITS[self.mode];
        if self.rotation != 0 {
            p.swap(3, self.rotation - 1);
        } else if self.has_pbits() {
            p[0] += 1;
        }
        p
    }

    const fn anchors(self) -> u16 {
        let part = self.partition & 63;
        match SUBSETS[self.mode] {
            2 => 1 | (1u16 << ANCHOR_2[part]),
            3 => 1 | (1u16 << ANCHOR_3A[part]) | (1u16 << ANCHOR_3B[part]),
            _ => 1,
        }
    }
}

struct Bc7State {
    ep: [[u8; 8]; 3],
    ix: [[u8; 16]; 2],
}

fn channel_order(rotation: usize) -> [usize; 4] {
    let mut o = [0, 1, 2, 3];
    if rotation != 0 {
        o.swap(3, rotation - 1);
    }
    o
}

fn bc7_unpack(block: &[u8]) -> Option<(Bc7Ctl, Bc7State)> {
    let lo = rd64(block, 0)?;
    let hi = rd64(block, 8)?;
    let low = block[0];
    if low == 0 {
        return None;
    }
    let mode = low.trailing_zeros() as usize;
    let mut r = Bits128 {
        lo,
        hi,
        at: (mode + 1) as u32,
    };
    let partition = r.take(PARTITION_BITS[mode]) as usize;
    let rotation = if mode == 4 || mode == 5 {
        r.take(2) as usize
    } else {
        0
    };
    let index_selection = if mode == 4 { r.take(1) as u8 } else { 0 };
    let ctl = Bc7Ctl {
        mode,
        partition,
        rotation,
        index_selection,
    };
    let st = bc7_unpack_state(&mut r, ctl);
    Some((ctl, st))
}

fn bc7_unpack_state(r: &mut Bits128, ctl: Bc7Ctl) -> Bc7State {
    let subsets = SUBSETS[ctl.mode];
    let prec = ctl.precision();
    let order = channel_order(ctl.rotation);
    let mut raw = [[0u32; 8]; 3];
    for ch in order {
        let p = u32::from(prec[ch]);
        if p == 0 {
            continue;
        }
        let drop = u32::from(ch == 0 && ctl.has_pbits());
        for e in 0..(2 * subsets) {
            raw[e / 2][2 * ch + (e % 2)] = r.take(p - drop) << drop;
        }
    }
    if ctl.mode == 1 {
        for row in raw.iter_mut().take(subsets) {
            let b = r.take(1);
            row[0] |= b;
            row[1] |= b;
        }
    } else if ctl.has_pbits() {
        for e in 0..(2 * subsets) {
            raw[e / 2][e % 2] |= r.take(1);
        }
    }
    let mut st = Bc7State {
        ep: [[0; 8]; 3],
        ix: [[0; 16]; 2],
    };
    for row in 0..subsets {
        for col in 0..8 {
            let p = prec[col / 2];
            if p != 0 {
                st.ep[row][col] = (raw[row][col] << (8 - p)) as u8;
            }
        }
    }
    read_bc7_indices(r, ctl, &mut st.ix);
    st
}

fn read_bc7_indices(r: &mut Bits128, ctl: Bc7Ctl, ix: &mut [[u8; 16]; 2]) {
    let anchors = ctl.anchors();
    let mut read_set = |set_idx: usize| {
        let b = u32::from(INDEX_BITS[ctl.mode][set_idx]);
        for (p, slot) in ix[set_idx].iter_mut().enumerate() {
            let anchor = u32::from((anchors >> p) & 1);
            *slot = (r.take(b - anchor) << (4 - b)) as u8;
        }
    };
    match ctl.mode {
        4 => {
            read_set(1);
            read_set(0);
        }
        5 => {
            read_set(0);
            read_set(1);
        }
        _ => read_set(0),
    }
}

fn bc7_ep8(ctl: Bc7Ctl, st: &Bc7State, row: usize, ch: usize, k: usize) -> u8 {
    let rep = |top: u32, p: u8| -> u8 {
        if p >= 8 {
            top as u8
        } else {
            (top | (top >> p)) as u8
        }
    };
    let prec = ctl.precision();
    let raw = u32::from(st.ep[row][2 * ch + k]);
    if !ctl.has_pbits() {
        let p = prec[ch];
        return if p == 0 { 255 } else { rep(raw, p) };
    }
    if ch == 0 {
        return rep(raw, prec[0]);
    }
    let base = prec[ch];
    if base == 0 {
        return 255;
    }
    let pbit = (u32::from(st.ep[row][k]) >> (8 - prec[0])) & 1;
    let v = raw >> (8 - base);
    let full = ((v << 1) | pbit) << (8 - base - 1);
    rep(full & 0xFF, base + 1)
}

fn bc7_weight(bits: u8, ix: usize) -> u32 {
    match bits {
        2 => u32::from(WEIGHTS_2[ix]),
        3 => u32::from(WEIGHTS_3[ix]),
        _ => u32::from(WEIGHTS_4[ix]),
    }
}

/// Decodes a single 16-byte `BC7` block into 16 RGBA8888 pixels in raster order.
pub(crate) fn bc7_decode_block(block: &[u8]) -> [[u8; 4]; 16] {
    const SCALAR_OF: [usize; 4] = [3, 0, 1, 2];
    let Some((ctl, st)) = bc7_unpack(block) else {
        return [[0; 4]; 16];
    };
    let subsets = SUBSETS[ctl.mode];
    let bits = INDEX_BITS[ctl.mode];
    let mut ep = [[[0u32; 2]; 4]; 3];
    for (row, subset_ep) in ep.iter_mut().enumerate().take(subsets) {
        for (ch, ch_ep) in subset_ep.iter_mut().enumerate() {
            ch_ep[0] = u32::from(bc7_ep8(ctl, &st, row, ch, 0));
            ch_ep[1] = u32::from(bc7_ep8(ctl, &st, row, ch, 1));
        }
    }
    let part = ctl.partition & 63;
    let (color_set, alpha_set) = if ctl.mode == 4 && ctl.index_selection == 0 {
        (1usize, 0usize)
    } else {
        (0usize, 1usize)
    };
    let scalar = SCALAR_OF[ctl.rotation & 3];

    let mut out = [[0u8; 4]; 16];
    for (p, pixel) in out.iter_mut().enumerate() {
        let subset = match subsets {
            3 => ((PARTITION_3[part] >> (2 * p)) & 3) as usize,
            2 => ((PARTITION_2[part] >> (2 * p)) & 3) as usize,
            _ => 0,
        };
        for ch in 0..4 {
            let set = if bits[1] != 0 && ch == scalar {
                alpha_set
            } else if bits[1] != 0 {
                color_set
            } else {
                0
            };
            let b = bits[set];
            let ix = usize::from((st.ix[set][p] >> (4 - b)) & ((1u8 << b) - 1));
            let w = bc7_weight(b, ix);
            let e0 = ep[subset][ch][0];
            let e1 = ep[subset][ch][1];
            pixel[ch] = ((e0 * (64 - w) + e1 * w + 32) >> 6) as u8;
        }
    }
    out
}

/// Decodes a single 8-byte `BC1` block into 16 RGBA8888 pixels in raster order.
pub(crate) fn bc1_decode_block(block: &[u8]) -> [[u8; 4]; 16] {
    if block.len() < 8 {
        return [[0; 4]; 16];
    }
    let c0 = u32::from(block[0]) | (u32::from(block[1]) << 8);
    let c1 = u32::from(block[2]) | (u32::from(block[3]) << 8);
    let idx = rd32(block, 4).unwrap_or(0);
    let c565 = |c: u32| -> [u32; 3] {
        let r = (c >> 11) & 31;
        let g = (c >> 5) & 63;
        let b = c & 31;
        [
            (r << 3) | (r >> 2),
            (g << 2) | (g >> 4),
            (b << 3) | (b >> 2),
        ]
    };
    let a = c565(c0);
    let b = c565(c1);
    let four = c0 > c1;
    let mut p2 = [0u32; 3];
    let mut p3 = [0u32; 3];
    for k in 0..3 {
        if four {
            p2[k] = (2 * a[k] + b[k] + 1) / 3;
            p3[k] = (a[k] + 2 * b[k] + 1) / 3;
        } else {
            p2[k] = u32::midpoint(a[k], b[k]);
        }
    }
    let pal = [
        [a[0] as u8, a[1] as u8, a[2] as u8, 255],
        [b[0] as u8, b[1] as u8, b[2] as u8, 255],
        [p2[0] as u8, p2[1] as u8, p2[2] as u8, 255],
        [
            p3[0] as u8,
            p3[1] as u8,
            p3[2] as u8,
            if four { 255 } else { 0 },
        ],
    ];
    let mut out = [[0u8; 4]; 16];
    for (p, pixel) in out.iter_mut().enumerate() {
        *pixel = pal[((idx >> (2 * p)) & 3) as usize];
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inflate_zlib_decodes_stored_and_fixed_blocks() {
        // Valid zlib stream for "Hello NativeQuit!" (RFC 1950 header 0x78 0x9C + stored block).
        let payload = b"Hello NativeQuit!";
        let len = payload.len() as u16;
        let nlen = !len;
        let mut stored = vec![0x78, 0x9C, 0x01]; // final=1, btype=0 (stored)
        stored.extend_from_slice(&len.to_le_bytes());
        stored.extend_from_slice(&nlen.to_le_bytes());
        stored.extend_from_slice(payload);
        let decoded = inflate_zlib(&stored, payload.len()).unwrap();
        assert_eq!(decoded, payload);

        // Fixed-Huffman zlib stream produced for "aaaaaaaaaa" (10 'a's).
        let fixed = [
            0x78u8, 0x9C, 0x4B, 0x4C, 0x84, 0x01, 0x00, 0x14, 0xE1, 0x03, 0xCB,
        ];
        let decoded_fixed = inflate_zlib(&fixed, 10).unwrap();
        assert_eq!(decoded_fixed, b"aaaaaaaaaa");

        // Rejects corrupt zlib header.
        assert!(inflate_zlib(&[0x00, 0x00], 4).is_err());
    }

    #[test]
    fn bc7_reserved_mode_zero_decodes_transparent_black() {
        let zeros = [0u8; 16];
        assert_eq!(bc7_decode_block(&zeros), [[0, 0, 0, 0]; 16]);
    }

    #[test]
    fn bc7_mode6_solid_white_block_decodes_to_white() {
        // Mode 6: 0b0100_0000 in bit 0..6, all 7-bit RGBA endpoints max + pbits=1, all indices 0.
        // Mode 6 layout: 7 mode bits (0x40), R0(7), R1(7), G0(7), G1(7), B0(7), B1(7), A0(7), A1(7),
        // p0(1), p1(1) = 7 + 56 + 2 = 65 bits.
        let mut lo = 1u64 << 6;
        // Set bits 7..64 (57 bits) all 1s, and bit 0 of hi = 1 (bit 64 -> p1).
        lo |= !((1u64 << 7) - 1);
        let hi = 1u64;
        let mut block = [0u8; 16];
        block[..8].copy_from_slice(&lo.to_le_bytes());
        block[8..].copy_from_slice(&hi.to_le_bytes());
        let px = bc7_decode_block(&block);
        assert_eq!(px, [[255, 255, 255, 255]; 16]);
    }

    #[test]
    fn bc1_solid_red_block_decodes_cleanly() {
        // RGB565 red = 0xF800, c0 > c1, all indices 0 -> solid red [255, 0, 0, 255].
        let block = [0x00, 0xF8, 0x00, 0x00, 0, 0, 0, 0];
        let px = bc1_decode_block(&block);
        assert_eq!(px, [[255, 0, 0, 255]; 16]);
    }

    #[test]
    fn mip_level0_and_detile_preserve_block_count_for_ui_backdrop_sizes() {
        // 2048x1024 BC7, 1 mip, tile_mode 0 (standard UI backdrop dimensions).
        let (pl, stride) = mip_level0(16, 0, 2048, 1024, 1, 0).unwrap();
        assert_eq!(pl.w, 2048);
        assert_eq!(pl.h, 1024);
        assert_eq!(pl.pw, 2048);
        assert_eq!(pl.ph, 1024);
        assert_eq!(pl.len, 2_097_152);
        assert_eq!(stride, 2_097_152);
        assert_eq!(choose_block_step(512, 256), 1);

        // 1024x2048 portrait UI backdrop.
        let (pl_p, _) = mip_level0(16, 0, 1024, 2048, 1, 0).unwrap();
        assert_eq!(pl_p.len, 2_097_152);
        assert_eq!(choose_block_step(256, 512), 1);

        // 1024x1024 square UI backdrop.
        let (pl_s, _) = mip_level0(16, 0, 1024, 1024, 1, 0).unwrap();
        assert_eq!(pl_s.len, 1_048_576);
        assert_eq!(choose_block_step(256, 256), 1);
    }

    #[test]
    fn decodes_all_20_backgrounds_when_store_env_is_set() {
        let Ok(path) = std::env::var("NQ_TEST_TTPF_PATH") else {
            return;
        };
        let mut store = TtpfStore::open(Path::new(&path)).expect("should open ttdb_ui.ttpf");
        for bg in 1..=crate::native_alert::MAX_BACKGROUND_COUNT {
            let key = crate::native_alert::background_tex64(bg).expect("key exists");
            let thumb = store
                .decode_thumbnail(key)
                .expect("should decode UI background");
            assert!(thumb.width > 0 && thumb.width <= MAX_THUMB_SIDE);
            assert!(thumb.height > 0 && thumb.height <= MAX_THUMB_SIDE);
            assert_eq!(thumb.rgba.len(), (thumb.width * thumb.height * 4) as usize);
            assert!(
                thumb.rgba.iter().any(|&b| b != 0),
                "background #{bg} decoded to all zeros"
            );
        }
    }
}
