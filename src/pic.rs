//! Pictures: everything the games use comes in as RGBA, DDS with smaller versions goes out
use crate::{math::linear, read::Read, Res};

#[derive(Clone)]
pub struct Pic { pub w: usize, pub h: usize, pub px: Vec<[u8; 4]> }
impl Pic {
    #[cfg(test)]
    pub fn plain(w: usize, h: usize, c: [u8; 4]) -> Pic { Pic { w, h, px: vec![c; w * h] } }
    /// PNG, JPG, TGA, BMP or DDS, whatever the name says
    pub fn read(b: &[u8], name: &str) -> Res<Pic> {
        if b.starts_with(b"DDS ") { return dds(b).map_err(|e| format!("{name}: {e}")); }
        let tga = name.to_lowercase().ends_with(".tga");
        let i = if tga { image::load_from_memory_with_format(b, image::ImageFormat::Tga) } else { image::load_from_memory(b) }.map_err(|e| format!("{name}: {e}"))?.into_rgba8();
        let (w, h) = (i.width() as usize, i.height() as usize);
        Ok(Pic { w, h, px: i.into_raw().chunks_exact(4).map(|c| c.try_into().unwrap()).collect() })
    }
    /// The nearest point; the picture goes on for ever in all directions
    pub fn at(&self, uv: [f32; 2]) -> [u8; 4] {
        let f = |x: f32, n: usize| ((x.rem_euclid(1.) * n as f32) as usize).min(n - 1);
        if uv.iter().any(|x| !x.is_finite()) { return [0; 4]; }
        self.px[f(uv[1], self.h) * self.w + f(uv[0], self.w)]
    }
    pub fn half(&self) -> Pic {
        let (w, h) = ((self.w / 2).max(1), (self.h / 2).max(1));
        let px = (0..w * h).map(|i| {
            let (x, y) = (i % w * 2, i / w * 2);
            let mut s = [0u32; 4];
            for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] { let c = self.px[(y + dy).min(self.h - 1) * self.w + (x + dx).min(self.w - 1)]; for k in 0..4 { s[k] += c[k] as u32; } }
            s.map(|x| ((x + 2) / 4) as u8)
        }).collect();
        Pic { w, h, px }
    }
    pub fn within(self, most: usize) -> Pic { let mut p = self; while p.w > most || p.h > most { p = p.half(); } p }
    /// alpha: keep it (DXT5), else DXT1. With all smaller versions
    pub fn dds(&self, alpha: bool) -> Vec<u8> {
        let f = if alpha { texpresso::Format::Bc3 } else { texpresso::Format::Bc1 };
        let n = self.w.max(self.h).ilog2() as usize + 1;
        let mut o = vec![0u8; 128];
        let mut set = |at: usize, v: u32| o[at..at + 4].copy_from_slice(&v.to_le_bytes());
        for (at, v) in [(4, 124), (8, 0xA1007), (12, self.h as u32), (16, self.w as u32), (20, f.compressed_size(self.w, self.h) as u32), (28, n as u32), (76, 32), (80, 4), (108, 0x401008)] { set(at, v); }
        o[..4].copy_from_slice(b"DDS ");
        o[84..88].copy_from_slice(if alpha { b"DXT5" } else { b"DXT1" });
        let mut p = self.clone();
        for i in 0..n {
            let mut raw: Vec<u8> = p.px.iter().flatten().copied().collect();
            if !alpha { for a in raw.chunks_exact_mut(4) { a[3] = 255; } }
            let at = o.len();
            o.resize(at + f.compressed_size(p.w, p.h), 0);
            f.compress(&raw, p.w, p.h, texpresso::Params { algorithm: texpresso::Algorithm::RangeFit, ..Default::default() }, &mut o[at..]);
            if i + 1 < n { p = p.half(); }
        }
        o
    }
}

/// One channel in blocks of 8 bytes (BC4): two ends, and for each point 3 bits how far between them
fn one(b: &[u8]) -> [u8; 16] {
    let (p, q) = (b[0] as u32, b[1] as u32);
    let bits = b[2..8].iter().rev().fold(0u64, |s, x| s << 8 | *x as u64);
    std::array::from_fn(|i| match ((bits >> (i * 3) & 7) as u32, p > q) { (0, _) => p as u8, (1, _) => q as u8, (6, false) => 0, (7, false) => 255, (k, true) => ((p * (8 - k) + q * (k - 1)) / 7) as u8, (k, false) => ((p * (6 - k) + q * (k - 1)) / 5) as u8 })
}
fn dds(b: &[u8]) -> Res<Pic> {
    let mut r = Read { b, at: 12 };
    let (h, w) = (r.u32()? as usize, r.u32()? as usize);
    if w == 0 || h == 0 || w > 16384 || h > 16384 { return Err("a picture of a wrong size".into()); }
    r.at = 80;
    let flags = r.u32()?;
    let four: [u8; 4] = r.take(4)?.try_into().unwrap();
    let bits = r.u32()? as usize;
    let masks = [r.u32()?, r.u32()?, r.u32()?, r.u32()?];
    r.at = 128;
    let dxgi = if &four == b"DX10" { let k = r.u32()?; r.take(16)?; k } else { 0 };
    let block: Option<(usize, fn(&[u8], &mut [u8], usize))> = match (&four, dxgi) {
        (b"DXT1", _) | (_, 70..=72) => Some((8, bcdec_rs::bc1)),
        (b"DXT2" | b"DXT3", _) | (_, 73..=75) => Some((16, bcdec_rs::bc2)),
        (b"DXT4" | b"DXT5", _) | (_, 76..=78) => Some((16, bcdec_rs::bc3)),
        (_, 97..=99) => Some((16, bcdec_rs::bc7)),
        (b"ATI1" | b"BC4U", _) | (_, 79 | 80) => Some((8, |b, o, _| { let g = one(b); for i in 0..16 { o[i * 4..i * 4 + 4].copy_from_slice(&[g[i], g[i], g[i], 255]); } })),
        (b"ATI2" | b"BC5U", _) | (_, 82 | 83) => Some((16, |b, o, _| { let (r, g) = (one(b), one(&b[8..])); for i in 0..16 { o[i * 4..i * 4 + 4].copy_from_slice(&[r[i], g[i], 0, 255]); } })),
        _ => None,
    };
    let mut px = vec![[0u8; 4]; w * h];
    if let Some((size, f)) = block {
        let mut t = [0u8; 64];
        for by in 0..h.div_ceil(4) { for bx in 0..w.div_ceil(4) {
            f(r.take(size)?, &mut t, 16);
            for y in 0..4.min(h - by * 4) { for x in 0..4.min(w - bx * 4) { px[(by * 4 + y) * w + bx * 4 + x] = t[(y * 4 + x) * 4..][..4].try_into().unwrap(); } }
        } }
        return Ok(Pic { w, h, px });
    }
    let (bits, masks) = match dxgi { 0 if four == [0; 4] || flags & 4 == 0 => (bits, masks), 28 | 29 => (32, [0xFF, 0xFF00, 0xFF0000, 0xFF000000]), 87 | 91 => (32, [0xFF0000, 0xFF00, 0xFF, 0xFF000000]), _ => return Err(format!("a DDS of a kind that is not known here ({} {dxgi})", String::from_utf8_lossy(&four))) };
    if ![8, 16, 24, 32].contains(&bits) { return Err(format!("a DDS with {bits} bits for a point")); }
    let grey = flags & 0x20000 != 0 || bits == 8 || masks[1] == 0 && masks[2] == 0;
    let part = |v: u32, m: u32, none: u8| if m == 0 { none } else { let top = m >> m.trailing_zeros(); ((v & m) >> m.trailing_zeros()).wrapping_mul(255).checked_div(top).unwrap_or(0) as u8 };
    let row = (w * bits).div_ceil(8);
    for y in 0..h {
        let line = r.take(row)?;
        for x in 0..w {
            let v = line[x * bits / 8..][..bits / 8].iter().rev().fold(0u32, |s, b| s << 8 | *b as u32);
            // 32 bits times 255 is too much for u32 only when the mask is wider than 8 bits, and no such format comes here
            let red = part(v, if masks[0] == 0 { 0xFF } else { masks[0] }, 0);
            px[y * w + x] = if grey { [red, red, red, part(v, masks[3], 255)] } else { [red, part(v, masks[1], 0), part(v, masks[2], 0), part(v, masks[3], 255)] };
        }
    }
    Ok(Pic { w, h, px })
}
/// The middle colour of a DDS of ours, linear: its smallest version
pub fn middle(b: &[u8]) -> [f32; 3] {
    let five = &b[84..88] == b"DXT5";
    let last = &b[b.len() - if five { 16 } else { 8 }..];
    let mut t = [0u8; 64];
    if five { bcdec_rs::bc3(last, &mut t, 16) } else { bcdec_rs::bc1(last, &mut t, 16) }
    [t[0], t[1], t[2]].map(|x| linear(x as f32 / 255.))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn goes_out_and_comes_back() {
        for alpha in [false, true] {
            let mut p = Pic::plain(13, 6, [200, 40, 8, 255]);
            if alpha { for (i, c) in p.px.iter_mut().enumerate() { c[3] = if i % 13 < 4 { 0 } else { 255 }; } }
            let d = p.dds(alpha); let q = Pic::read(&d, "x").unwrap(); assert_eq!((q.w, q.h), (13, 6));
            for (a, b) in p.px.iter().zip(&q.px) { for k in 0..4 { if k == 3 || a[3] > 0 { assert!((a[k] as i32 - b[k] as i32).abs() < 9, "{a:?} {b:?}"); } } }
            if !alpha { assert!((middle(&d)[0] - linear(200. / 255.)).abs() < 0.03); }
            for n in 0..d.len().min(200) { let _ = Pic::read(&d[..n], "x"); }
        }
    }
    #[test]
    fn grey_with_alpha() {
        let mut b = vec![0u8; 128]; b[..4].copy_from_slice(b"DDS "); b[12] = 1; b[16] = 2; b[80..84].copy_from_slice(&0x20001u32.to_le_bytes()); b[88] = 16; b[92] = 0xFF; b[105] = 0xFF; b.extend([7, 9, 200, 255]);
        assert_eq!(Pic::read(&b, "x").unwrap().px, [[7, 7, 7, 9], [200, 200, 200, 255]]);
    }
}
