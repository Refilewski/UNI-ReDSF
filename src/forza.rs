//! Forza from Motorsport 5 and Horizon 2 on: the zip of a car as it is, or its files in a folder. Horizon 2 (Xbox One) is tried on all its 354 cars. Motorsport 5 to 8 and Horizon 3 to 6 are written after ForzaTech Studio and tried only on files made by our own test: we have none of these games.
//! The formats of the files (bundles, meshes, car scene) are from ForzaTech Studio (MIT, Copyright (c) 2023 Nenkai; D3FEKT, see THIRD-PARTY.md), written anew. Read out of a car file by ourselves (2026-12-28): the order of the numbers in the morph buffers and how the Xbox One lays out its pictures (`place`), so no library of Microsoft is needed.
//! Forza: +x is the RIGHT side of the car, +z the front, triangles the other way round. Ours: +x is the left one. So x is mirrored and two corners of every triangle change places.
//! Not there yet: signs and badges (pictures with holes), the driver, tyres of Forza's own (they lie in another archive; ours are turned on a lathe).
use crate::{car::{Car, Dot, Kind, Pile, Surface}, db, math::*, read::{from_half, Read, Zip}, Ask, Done, Res};
use std::{collections::{BTreeMap, HashMap}, fs, path::{Path, PathBuf}};

/// A piece of a bundle ("Grub"): what it is, its version, what is said about it, its contents
struct Blob<'a> { tag: [u8; 4], minor: (u8, u8), about: Vec<([u8; 4], &'a [u8])>, data: &'a [u8] }
impl<'a> Blob<'a> {
    fn said(&self, tag: &[u8; 4]) -> Option<&'a [u8]> { self.about.iter().find(|a| &a.0 == tag).map(|a| a.1) }
    fn id(&self) -> i32 { self.said(b"Id  ").and_then(|d| d.get(..4)).map_or(0, |d| i32::from_le_bytes(d.try_into().unwrap())) }
    fn name(&self) -> String { self.said(b"Name").map_or(String::new(), |d| String::from_utf8_lossy(d).trim_end_matches('\0').to_string()) }
}
fn bundle(b: &[u8]) -> Res<Vec<Blob<'_>>> {
    let turned = |t: &[u8]| -> [u8; 4] { [t[3], t[2], t[1], t[0]] }; let mut r = Read::new(b); if r.take(4)? != b"burG" { return Err("not a bundle of ForzaTech".into()); }
    let version = (r.u8()?, r.u8()?); let n = if version >= (1, 1) { r.take(10)?; r.u32()? as usize } else { let n = r.u16()? as usize; r.take(8)?; n }; let mut all = vec![];
    for _ in 0..n {
        let tag = turned(r.take(4)?); let minor = (r.u8()?, r.u8()?); let (many, first, at, packed, size) = (r.u16()? as usize, r.u32()? as usize, r.u32()? as usize, r.u32()? as usize, r.u32()? as usize); let mut about = vec![];
        for i in 0..many { let o = first + i * 8; let mut q = Read { b, at: o }; let tag = turned(q.take(4)?); let (flags, off) = (q.u16()?, q.u16()? as usize); let mut q = Read { b, at: o + off }; about.push((tag, q.take(flags as usize >> 4)?)); }
        let mut q = Read { b, at }; all.push(Blob { tag, minor, about, data: q.take(if size > 0 { size } else { packed })? });
    }
    Ok(all)
}

/// Points, their numbers or morphs: how many, bytes of each
struct Rows<'a> { n: usize, stride: usize, data: &'a [u8] }
impl<'a> Rows<'a> {
    fn new(b: &Blob<'a>) -> Res<Rows<'a>> { let mut r = Read::new(b.data); let (n, size, stride) = (r.u32()? as usize, r.u32()? as usize, r.u16()? as usize); r.take(if b.minor.0 >= 1 { 6 } else { 2 })?; let data = r.take(if size > 0 { size } else { n * stride })?; if stride == 0 || n * stride > data.len() { return Err("a buffer of a wrong size".into()); } Ok(Rows { n, stride, data }) }
    fn at(&self, i: usize, o: usize, n: usize) -> Option<&'a [u8]> { if i >= self.n || o + n > self.stride { return None; } self.data.get(i * self.stride + o..i * self.stride + o + n) }
    fn floats(&self, i: usize, o: usize) -> Option<[f32; 3]> { let d = self.at(i, o, 12)?; Some([0, 4, 8].map(|k| f32::from_le_bytes(d[k..k + 4].try_into().unwrap()))) }
    /// Four numbers between -1 and 1
    fn small(&self, i: usize, o: usize) -> Option<[f32; 4]> { let d = self.at(i, o, 8)?; Some([0, 2, 4, 6].map(|k| (i16::from_le_bytes([d[k], d[k + 1]]) as f32 / 32767.).max(-1.))) }
    fn halves(&self, i: usize, o: usize) -> Option<[f32; 3]> { let d = self.at(i, o, 8)?; Some([0, 2, 4].map(|k| from_half(u16::from_le_bytes([d[k], d[k + 1]])))) }
}

struct Mesh { name: String, material: i32, bone: i16, lods: u16, bucket: u16, wide: bool, ib: i32, from: usize, first: usize, base: i64, count: usize, layout: usize, streams: Vec<(i32, usize, usize)>, morph: (i32, usize), uv: [[f32; 4]; 5], big: [f32; 3], mid: [f32; 3] }
/// Versions 1.0 to 1.13: Motorsport 5 and Horizon 2 up to Horizon 6. big and mid: squeezed points times one plus the other
fn mesh(b: &Blob) -> Res<Mesh> {
    let v = b.minor;
    let mut r = Read::new(b.data);
    if v.0 != 1 || v.1 > 13 { return Err(format!("meshes of version {}.{}, newer than any that is known here", v.0, v.1)); }
    let groups = if v.1 >= 13 { r.count(8)? } else { 1 };
    let mut material = -1;
    for i in 0..groups { let own = if v.1 >= 9 { r.take(2)?; let m = r.u16()?; r.take(4)?; m } else { r.u16()? }; if i == 0 { material = own as i16 as i32; } }
    let (bone, lods) = (r.u16()? as i16, r.u16()?);
    r.take(2)?;
    let bucket = r.u16()?;
    r.take(1)?;
    let targets = if v.1 >= 2 { r.take(1)?; if v.1 >= 10 { r.u32()? as usize } else { r.u8()? as usize } } else { 0 };
    if v.1 >= 3 { r.take(1)?; }
    let wide = r.u8()? != 0;
    if r.u16()? != 4 { return Err("a mesh that is not made of triangles".into()); }
    let (ib, from, first, base, count) = (r.i32()?, r.u32()? as usize, r.u32()? as usize, r.i32()? as i64, r.u32()? as usize);
    r.take(4)?;
    if v.1 >= 6 { r.take(8)?; }
    if v.1 >= 11 { let n = r.count(4)?; r.take(n * 4)?; }
    let layout = r.u32()? as usize;
    let mut streams = vec![];
    for _ in 0..r.count(16)? { let id = r.i32()?; r.u32()?; streams.push((id, r.u32()? as usize, r.u32()? as usize)); if v.1 >= 12 { r.take(4)?; } }
    let morph = if v.1 >= 4 { let m = (r.i32()?, targets); r.i32()?; m } else { (-1, 0) };
    let n = r.count(4)?;
    r.take(n * 4)?;
    if v.1 >= 1 { r.u32()?; }
    let mut uv = [[0., 1., 0., 1.]; 5];
    if v.1 >= 5 { for u in &mut uv { *u = r.floats()?; } }
    let (mut big, mut mid) = ([1.; 3], [0.; 3]);
    if v.1 >= 8 { let (k, m) = (r.floats::<4>()?, r.floats::<4>()?); if k[..3] != [0.; 3] { (big, mid) = ([k[0], k[1], k[2]], [m[0], m[1], m[2]]); } }
    Ok(Mesh { name: b.name(), material, bone, lods, bucket, wide, ib, from, first, base, count, layout, streams, morph, uv, big, mid })
}
/// Which stream and byte each thing of a point is in: "NORMAL0" -> (1, 0, format)
fn layout(b: &Blob) -> Res<HashMap<String, (usize, usize, u32)>> {
    let mut r = Read::new(b.data); let mut names = vec![]; for _ in 0..r.u16()? { names.push(r.text()?); } let mut at: HashMap<usize, usize> = HashMap::new(); let mut all = HashMap::new();
    for _ in 0..r.u16()? { let (name, index, slot) = (r.u16()? as usize, r.u16()?, r.u16()? as usize); r.u16()?; let format = r.u32()?; r.take(8)?; let o = at.entry(slot).or_default(); all.insert(format!("{}{index}", names.get(name).ok_or("a part of a point without a name")?), (slot, *o, format)); *o += match format { 2 | 3 => 16, 6 => 12, 10 | 11 | 13 | 16 => 8, 24 | 28 | 29 | 31 | 34 | 35 | 37 | 41 | 87 => 4, 49 | 51 | 54 | 56 => 2, 61 => 1, f => return Err(format!("points with numbers of an unknown kind ({f})")) }; }
    Ok(all)
}

/// Where each bone stands in the car
fn bones(b: &Blob) -> Res<Vec<Turn>> { let mut r = Read::new(b.data); let mut all: Vec<Turn> = vec![]; for _ in 0..r.u16()? { r.text()?; let over = r.u16()? as i16; r.take(4)?; let m = r.floats::<16>()?; all.push(match usize::try_from(over).ok().and_then(|o| all.get(o)) { Some(o) => then(&m, o), None => m }); } Ok(all) }

/// One shape of the scene: its file, where it stands, for which distances, in which views, the picture of its corners
struct Placed { file: String, at: Turn, lods: u16, views: i32, part: u32, shade: Option<String> }
const WHEEL: u32 = 43; const BRAKE: u32 = 4;
/// The two series went apart after Horizon 2: the same version numbers mean something else in each
#[derive(Clone, Copy, PartialEq, Debug)]
enum Series { Horizon, Motorsport }
struct Scene { name: String, series: Series, version: u16, shapes: Vec<Placed> }
/// The car as it leaves the factory: what cannot be changed, and of what can be upgraded only the parts it has from the start.
/// The file does not say of which series it is; only the right one reads it to its last byte
fn scene(b: &[u8]) -> Res<Scene> { scene_of(b, Series::Horizon).or_else(|e| scene_of(b, Series::Motorsport).map_err(|m| if e == m { e } else { format!("{e}; as a Motorsport: {m}") })) }
fn scene_of(b: &[u8], series: Series) -> Res<Scene> {
    let mut r = Read::new(b);
    let version = r.u16()?;
    if !(1..=if series == Series::Horizon { 7 } else { 11 }).contains(&version) { return Err(format!("a car scene of version {version}, which is not known here")); }
    if version >= 3 { r.take(16)?; }
    if version >= 5 { r.take(1)?; }
    r.take(4)?;
    let name = r.text()?;
    r.text()?;
    if version >= 2 { r.take(2)?; }
    // Motorsport 8 put a new kind of part at 42
    let kind = |n: u32, new: bool| if new && n > 42 { n - 1 } else { n };
    let motor = series == Series::Motorsport;
    let mut all = vec![];
    for _ in 0..r.count(8)? {
        if version >= 4 { r.u8()?; }
        let v = r.u16()?;
        let part = kind(r.u32()?, motor && v >= 3);
        for _ in 0..r.count(80)? { all.push(placed(&mut r, part, series)?); }
        if v >= 2 { r.take(32)?; }
    }
    for _ in 0..r.count(8)? {
        let v = r.u16()?;
        let part = kind(r.u32()?, motor && v >= 4);
        let mut stock = vec![];
        for _ in 0..r.count(8)? {
            let v = r.u16()?;
            r.u8()?;
            let own = r.u8()? != 0;
            let id = r.i32()?;
            r.i32()?;
            let over = r.u8()? != 0;
            if own && over { stock.push(id); }
            if v < 3 { for _ in 0..r.count(80)? { let m = placed(&mut r, part, series)?; if own && over { all.push(m); } } }
            if v >= 2 { r.take(32)?; }
        }
        if v >= 3 { for _ in 0..r.count(80)? { let mut ids = vec![]; for _ in 0..r.count(4)? { ids.push(r.i32()?); } let m = placed(&mut r, part, series)?; if ids.iter().any(|i| stock.contains(i)) { all.push(m); } } }
    }
    if !motor { r.take((version >= 6) as usize + (version >= 7) as usize)?; }
    if r.at != b.len() { return Err(format!("the car scene was read to {} of {} bytes", r.at, b.len())); }
    Ok(Scene { name, series, version, shapes: all })
}
fn placed(r: &mut Read, part: u32, series: Series) -> Res<Placed> {
    let v = r.u16()?;
    let (horizon, motor) = (series == Series::Horizon, series == Series::Motorsport);
    if v == 0 || v > 21 { return Err(format!("a shape of version {v} in the scene")); }
    let file = r.text()?;
    let at = r.floats::<16>()?;
    let lods = if v >= 5 { r.u16()? } else { r.take(4)?; 0xFFFF };
    r.text()?;
    r.take(3)?;
    let views = r.i32()?;
    let mut shade = if v < 9 { Some(r.text()?) } else { None };
    if v >= 2 { for _ in 0..r.count(8)? { r.text()?; let n = r.count(1)?; r.take(n)?; } }
    if v >= 3 { for _ in 0..r.count(8)? { r.text()?; r.take(if v >= 21 { 8 } else { 4 })?; } }
    if v >= 6 && r.u8()? != 0 { r.take(8)?; }
    if v >= 8 { r.take(4)?; }
    if v >= 9 { for _ in 0..r.count(12)? { let v = r.u16()?; let f = r.text()?; r.take(8 + if v >= 2 { 16 } else { 3 })?; let usual = r.u8()? != 0; if v >= 3 { r.take(2)?; } if usual || shade.is_none() { shade = Some(f); } } }
    if v >= 10 { r.take(1)?; }
    if v >= 11 { r.take(2 + 16)?; }
    if v >= 12 { r.text()?; }
    if v >= 13 { r.take(16)?; }
    if v >= 14 { r.take(20)?; }
    if horizon && v >= 15 { r.take(4)?; }
    if v >= if horizon { 16 } else { 15 } { let n = r.count(16)?; r.take(n * 16)?; }
    if motor { if v >= 16 { r.take(4)?; } if v >= 17 { r.take(1)?; } if v >= 18 { r.text()?; } if v >= 19 { r.text()?; } if v >= 20 { r.take(1 + 8 + 2)?; } }
    if horizon { if v >= 17 { r.take(1)?; } if v >= 18 { r.take(4)?; } if v >= 21 { r.take(4)?; r.text()?; } }
    Ok(Placed { file, at, lods, views, part, shade })
}

// ---------------------------------------------------------------- pictures of the Xbox One
/// Where the element (x, y) of the largest level lies, in bytes. each: bytes of an element, a point or a block of 4x4. wide: elements in a row.
/// Tiles of 8x8 elements in the order of a Z; which of 4 pipes and 8 banks a tile goes to is mixed from its place; 64 KB macro tiles. Family of layouts: AMD's GCN ("2D thin", pipes 16x16); which of them the Xbox One uses was found by trying all of them on pictures of a car and taking the smoothest: only the right one gives a whole picture
fn place(x: usize, y: usize, each: usize, wide: usize) -> usize {
    let bit = |v: usize, i: usize| v >> i & 1; let el = (0..3).fold(0, |s, i| s | bit(x, i) << (2 * i) | bit(y, i) << (2 * i + 1)) * each; let (high, aspect) = if each == 1 { (4, 4) } else { (1, 2) };
    let pipe = bit(x, 3) ^ bit(y, 3) ^ bit(x, 4) | (bit(x, 4) ^ bit(y, 4)) << 1; let (tx, ty) = (x / 32, y / (8 * high)); let bank = bit(tx, 0) ^ bit(ty, 2) | (bit(tx, 1) ^ bit(ty, 1) ^ bit(ty, 2)) << 1 | (bit(tx, 2) ^ bit(ty, 0)) << 2;
    let (mw, mh) = (32 * aspect, 64 * high / aspect); let macro_ = y / mh * wide.div_ceil(mw) + x / mw; let all = macro_ * (mw * mh * each / 32) + y / 8 % high * 64 * each + el; all & 255 | pipe << 8 | bank << 10 | (all >> 8) << 13
}
/// One block of BC4 into the picture
fn bc4(d: &[u8], x: usize, y: usize, w: usize, h: usize, px: &mut [u8]) {
    let (a, z) = (d[0] as u32, d[1] as u32);
    let bits = (0..6).fold(0u64, |s, i| s | (d[2 + i] as u64) << (8 * i));
    for t in 0..16 { let (tx, ty) = (x * 4 + t % 4, y * 4 + t / 4); if tx < w && ty < h { let k = (bits >> (3 * t) & 7) as u32; px[ty * w + tx] = match k { 0 => a, 1 => z, _ if a > z => ((8 - k) * a + (k - 1) * z) / 7, 6 => 0, 7 => 255, _ => ((6 - k) * a + (k - 1) * z) / 5 } as u8; } }
}
/// A picture with one channel (R8 or BC4), as the shadows in corners are kept
struct Grey { w: usize, h: usize, px: Vec<u8> }
impl Grey {
    fn read(file: &[u8]) -> Res<Grey> {
        let all = bundle(file)?; let b = all.iter().find(|b| &b.tag == b"TXCB").ok_or("no picture in it")?; let head = b.said(b"TXCH").ok_or("a picture without a head")?; if b.minor.0 != 2 { return Grey::plain(head, b.data); } let mut r = Read::new(head); r.take(16)?; let (w, h) = (r.u16()? as usize, r.u16()? as usize); r.take(8 + 3)?; let flags = r.u32()?;
        let (tiled, kind) = (flags & 31, flags >> 5 & 63); let (block, each) = match kind { 19 | 20 => (1, 1), 3 => (4, 8), k => return Err(format!("a picture of kind {k}")) }; if w == 0 || h == 0 || w > 8192 || h > 8192 { return Err("a picture of a wrong size".into()); } let (bw, bh) = (w.div_ceil(block), h.div_ceil(block)); let mut px = vec![0u8; w * h];
        for y in 0..bh { for x in 0..bw {
            let at = match tiled { 14 => place(x, y, each, bw), 13 => { let el = (0..3).fold(0, |s, i| s | (x >> i & 1) << (2 * i) | (y >> i & 1) << (2 * i + 1)); ((y / 8 * bw.div_ceil(8) + x / 8) * 64 + el) * each } k => return Err(format!("a picture laid out in an unknown way ({k})")) }; let Some(d) = b.data.get(at..at + each) else { return Err("a picture ends too early".into()) };
            if block == 1 { px[y * w + x] = d[0]; continue; }
            bc4(d, x, y, w, h, &mut px);
        } }
        Ok(Grey { w, h, px })
    }
    /// As the PC has it: the levels one after the other, nothing laid out in tiles. From ForzaTech Studio's PCTextureContentHeader, not seen in a file by us
    fn plain(head: &[u8], data: &[u8]) -> Res<Grey> {
        let word = |at: usize| Read { b: head, at }.u32().map(|x| x as usize);
        let (w, h, turned) = (word(24)?, word(28)?, word(40)?);
        if w == 0 || h == 0 || w > 8192 || h > 8192 { return Err("a picture of a wrong size".into()); }
        let slice = word(56)?;
        let (kind, level) = (word(slice)?, word(slice + 4)?);
        let (size, at) = (word(level)?, word(level + 4)?);
        // packed once more in blocks of its own
        if turned != 0 { return Err(format!("a picture packed in an unknown way ({turned})")); }
        let d = Read { b: data, at }.take(size)?;
        let mut px = vec![0u8; w * h];
        match kind {
            19 | 20 => px.copy_from_slice(d.get(..w * h).ok_or("a picture ends too early")?),
            3 => { let bw = w.div_ceil(4); for y in 0..h.div_ceil(4) { for x in 0..bw { let at = (y * bw + x) * 8; bc4(d.get(at..at + 8).ok_or("a picture ends too early")?, x, y, w, h, &mut px); } } }
            k => return Err(format!("a picture of kind {k}")),
        }
        Ok(Grey { w, h, px })
    }
    /// 0 to 1, between the points
    fn at(&self, u: f32, v: f32) -> f32 { let (x, y) = ((u.clamp(0., 1.) * self.w as f32 - 0.5).max(0.), (v.clamp(0., 1.) * self.h as f32 - 0.5).max(0.)); let (i, j) = (x as usize, y as usize); let p = |i: usize, j: usize| self.px[j.min(self.h - 1) * self.w + i.min(self.w - 1)] as f32; let (a, b) = (x.fract(), y.fract()); ((p(i, j) * (1. - a) + p(i + 1, j) * a) * (1. - b) + (p(i, j + 1) * (1. - a) + p(i + 1, j + 1) * a) * b) / 255. }
}

// ---------------------------------------------------------------- materials
/// What a surface becomes in our engine. The library with Forza's own materials is in another archive, so the name decides. Colours by hand
#[derive(Clone, Copy, PartialEq, Debug)]
enum Look { Paint, Window, Tint, Clear, Rubber, Plastic, Rough, Black, Leather, Carpet, Chrome, Metal, Dark, Rim, Brass, Red, Amber, White, Tyre }
const LOOKS: [Look; 19] = [Look::Paint, Look::Window, Look::Tint, Look::Clear, Look::Rubber, Look::Plastic, Look::Rough, Look::Black, Look::Leather, Look::Carpet, Look::Chrome, Look::Metal, Look::Dark, Look::Rim, Look::Brass, Look::Red, Look::Amber, Look::White, Look::Tyre];
/// The colour of the glass of a lamp, when the car gives one of its own: the number 0x1925D9BF of the material, kind 1 (four floats). Found in the files
fn lens(numbers: &[u8]) -> Option<[f32; 3]> { let i = numbers.windows(5).position(|w| w == [0xBF, 0xD9, 0x25, 0x19, 1])?; let c = Read { b: numbers, at: i + 5 }.floats::<3>().ok()?; c.iter().all(|x| (0. ..=4.).contains(x)).then_some(c) }
/// file: the material in Forza's library, name: how the car calls it, model: the shape it is on. None: it is not drawn
fn look(file: &str, name: &str, model: &str, bucket: u16, lens: Option<[f32; 3]>) -> Option<Look> {
    let (f, n, m) = (file.to_lowercase(), name.to_lowercase(), model.to_lowercase()); let has = |l: &[&str]| l.iter().any(|x| f.contains(x)); let glass = f.starts_with("gls_") || f.contains("windsheild") || f.contains("windshield") || ["dark_glass", "clear_glass"].contains(&&*f);
    let light = ["light", "glassctl", "glasslhl", "glassrhl", "glassltl", "glassrtl", "marker"].iter().any(|k| m.contains(k));
    if f == "detail_transparency" { return light.then_some(if m.contains("tail") || m.contains("tl.") { Look::Red } else if m.contains("marker") { Look::Amber } else { Look::Clear }); }
    if f == "dark_glass" && !light { return Some(Look::Tint); }
    if bucket & 1 == 0 && !(glass && bucket & 4 != 0) { return None; } // signs, badges, rivets: without their pictures they would be plates
    if has(&["blur"]) { return None; } if has(&["carpaint", "car_paint"]) { return Some(Look::Paint); }
    if glass || n.starts_with("gls_") {
        let lamp = ["tl_", "taillight", "marker", "hl_", "headlight", "bumper", "lhl", "rhl"].iter().any(|k| m.contains(k)); if lamp && !m.contains("hl_") { if n.contains("smoke") || f.contains("litsmooth") { return Some(Look::Window); } if let Some([r, g, b]) = lens { return Some(if r > 0.05 && g < 0.08 * r { Look::Red } else if r > 0.05 && b < 0.2 * r { Look::Amber } else { Look::White }); } }
        if n.contains("red") || f.contains("red") { return Some(Look::Red); } if n.contains("amber") { return Some(Look::Amber); } if has(&["limo"]) { return Some(Look::Tint); }
        if lamp && m.contains("marker") { return Some(Look::Amber); } if lamp && m.contains("tl_") { return Some(Look::White); } if has(&["window", "windsheild", "windshield"]) { return Some(Look::Window); } return Some(if m.contains("interior") { Look::Black } else { Look::Clear });
    }
    Some(if has(&["blackglass", "glossblack", "blkpaint"]) { Look::Black } else if has(&["chrome", "polished"]) { Look::Chrome } else if has(&["brass"]) { Look::Brass } else if has(&["metalicpaint", "lightsilver"]) { Look::Rim } else if has(&["gunmetal", "exhausthole", "enginelow"]) { Look::Dark }
        else if has(&["aluminum", "steel", "metal", "brushed", "rotor", "silver", "rivet", "screw"]) { Look::Metal } else if has(&["leather"]) { Look::Leather } else if has(&["carpet", "fabric"]) { Look::Carpet } else if has(&["rubber", "tire"]) { Look::Rubber } else if has(&["_rgh", "rough", "textured", "undercarriage", "matteblack"]) { Look::Rough } else { Look::Plastic })
}
impl Look {
    fn surface(self, inside: bool) -> Surface {
        // paint and glass without a picture: see car.rs
        let (kind, colour, spec, power, reflect, f0) = match self {
            Look::Paint => (Kind::Paint, [1., 1., 1.], 1., 1500., 0., 0.), Look::Window => (Kind::Glass, [0.02, 0.9, 0.35], 0., 1., 0., 0.), Look::Tint => (Kind::Glass, [0.01, 0.9, 0.85], 0., 1., 0., 0.), Look::Clear => (Kind::Glass, [0.05, 0.8, 0.12], 0., 1., 0., 0.),
            Look::Tyre => (Kind::Tyre, [0.018; 3], 0.4, 12., 0., 0.), Look::Rubber => (Kind::Chassis, [0.015; 3], 0.02, 10., 0., 0.), Look::Plastic => (Kind::Chassis, [0.02; 3], 0.08, 40., 0., 0.), Look::Rough => (Kind::Chassis, [0.024; 3], 0.03, 12., 0., 0.), Look::Leather => (Kind::Chassis, [0.02, 0.019, 0.018], 0.05, 20., 0., 0.), Look::Carpet => (Kind::Chassis, [0.018, 0.017, 0.017], 0., 4., 0., 0.),
            Look::Black => (Kind::Gloss, [0.008; 3], 0.6, 400., 1., 0.04), Look::Chrome => (Kind::Chrome, [0.85, 0.86, 0.88], 1., 150., 1., 1.), Look::Metal => (Kind::Gloss, [0.32, 0.32, 0.33], 0.35, 40., 0.3, 0.3), Look::Dark => (Kind::Gloss, [0.06, 0.06, 0.065], 0.2, 30., 0.2, 0.1), Look::Rim => (Kind::Gloss, [0.42, 0.42, 0.43], 0.6, 90., 0.35, 0.3), Look::Brass => (Kind::Gloss, [0.45, 0.32, 0.12], 0.4, 60., 0.3, 0.3),
            Look::Red => (Kind::Lights, [0.28, 0.006, 0.006], 0.8, 300., 0.6, 0.05), Look::Amber => (Kind::Lights, [0.5, 0.12, 0.004], 0.8, 300., 0.6, 0.05), Look::White => (Kind::Lights, [0.5, 0.5, 0.5], 0.8, 300., 0.6, 0.05),
        };
        Surface { name: format!("Forza {self:?}"), kind, inside, picture: None, colour, spec, power, reflect, f0 }
    }
    /// The kind of lamp in the game's numbers and its colour (cars.rs, `Bend::lamp`). x: the place in our car, left above 0. front: in the front half
    fn lamp(self, x: f32, front: bool) -> u8 { match self { Look::Red if !front => 24, Look::Amber => if x > 0. { 4 | 1 << 5 } else { 5 | 1 << 5 }, Look::White if !front => 8 | 3 << 5, _ => 0 } }
}

// ---------------------------------------------------------------- from Forza's zip
/// 205/60R14: width in metres, height of the side in metres, rim in inches
fn tyre(s: &str) -> Option<[f32; 3]> { let (w, s) = s.trim().split_once('/')?; let (a, r) = s.to_uppercase().split_once('R').map(|(a, r)| (a.to_string(), r.to_string()))?; let (w, a, r): (f32, f32, f32) = (w.parse().ok()?, a.parse().ok()?, r.parse().ok()?); ((100. ..=450.).contains(&w) && (15. ..=95.).contains(&a) && (10. ..=24.).contains(&r)).then_some([w / 1000., w * a / 1e5, r]) }
/// The sizes of the tyres out of a mod's own `car.sql`, front and rear
fn from_sql(t: &str) -> Option<[[f32; 3]; 2]> {
    let t = &t[t.find("INSERT INTO \"Data_Car\"")?..]; let part = |s: &str| -> Option<(Vec<String>, usize)> { let from = s.find('(')? + 1; let (mut l, mut now, mut quoted) = (vec![], String::new(), false); for (i, c) in s[from..].char_indices() { match c { '\'' | '"' => quoted = !quoted, ',' if !quoted => l.push(std::mem::take(&mut now).trim().into()), ')' if !quoted => { l.push(now.trim().into()); return Some((l, from + i + 1)); } c => now.push(c) } } None };
    let (names, end) = part(t)?; let (values, _) = part(&t[end..])?; let get = |n: &str| -> Option<f32> { values.get(names.iter().position(|x| x == n)?)?.parse().ok() };
    let one = |s: &str| tyre(&format!("{}/{}R{}", get(&format!("{s}TireWidthMM"))?, get(&format!("{s}TireAspect"))?, get(&format!("{s}WheelDiameterIN"))?)); Some([one("Front")?, one("Rear")?])
}
/// The paints of the maker: colours as on a screen, and whether there is metal in them
fn paints(b: &[u8]) -> Res<Vec<([f32; 3], bool)>> {
    let all = bundle(b)?; let mut r = Read::new(all.first().ok_or("no colours")?.data); let mut l = vec![]; let linear = |x: f32| { let x = x.clamp(0., 1.); if x <= 0.04045 { x / 12.92 } else { ((x + 0.055) / 1.055).powf(2.4) } };
    for _ in 0..r.u8()? { r.take(3)?; let c = r.floats::<3>()?; let n = r.u8()? as usize; let name = String::from_utf8_lossy(r.take(n)?).to_lowercase(); let c = (c.map(linear), name.contains("met")); if !l.contains(&c) { l.push(c); } } Ok(l)
}
/// "Game:\Media\cars\maz_rx7_85\scene\x.modelbin" -> the name in the zip
fn inside(path: &str, car: &str) -> String { let p = path.to_lowercase().replace('\\', "/"); match p.find(&format!("/{}/", car.to_lowercase())) { Some(i) => p[i + car.len() + 2..].into(), None => p.rsplit_once("/cars/").map_or(p.clone(), |q| q.1.into()) } }

/// names: the files of a car, get: the bytes of one. sizes: tyres front and rear, else the usual ones. Also gives what was left out
fn port(names: &[String], get: &dyn Fn(&str) -> Res<Vec<u8>>, name: Option<&str>, sizes: Option<[[f32; 3]; 2]>) -> Res<(Car, Vec<String>)> {
    let file = names.iter().find(|n| n.ends_with(".carbin")).ok_or("no car in it (there is no .carbin)")?; let Scene { name: car, series, version, shapes: placed } = scene(&get(file)?).map_err(|e| format!("{file}: {e}"))?; let mut left: Vec<String> = vec![];
    let sizes = sizes.unwrap_or_else(|| { left.push("sizes of the tyres (225/50R16 taken; --tyres 205/60R14 names others)".into()); [[0.225, 0.1125, 16.]; 2] });
    let mut p = Car { from: match series { Series::Horizon if version <= 5 => "Forza Horizon 2", Series::Horizon => "Forza Horizon", Series::Motorsport => "Forza Motorsport" }.into(), name: name.map_or_else(|| car.to_uppercase().replace('_', " "), String::from), ..Default::default() }; let mut hubs: Vec<(&Placed, [f32; 3])> = placed.iter().filter(|m| m.part == WHEEL).map(|m| (m, [-m.at[12], m.at[13], m.at[14]])).collect(); if hubs.len() != 4 { return Err(format!("{} wheels instead of 4", hubs.len())); }
    hubs.sort_by(|a, b| (b.1[2] > 0.).cmp(&(a.1[2] > 0.)).then(b.1[0].total_cmp(&a.1[0]))); let hubs: Vec<[f32; 3]> = hubs.iter().map(|h| h.1).collect(); let size = |i: usize| sizes[i / 2]; for (i, h) in hubs.iter().enumerate() { p.wheels.push((*h, size(i)[2] * 0.0127 + size(i)[1])); }
    let nearest = |at: [f32; 3]| (0..4).min_by(|&a, &b| { let d = |i: usize| (hubs[i][0] - at[0]).hypot(hubs[i][2] - at[2]); d(a).total_cmp(&d(b)) }).unwrap(); let mut piles: BTreeMap<(u8, bool, i32), (Vec<Dot>, Vec<u32>)> = BTreeMap::new(); let (mut files, mut greys): (HashMap<String, Vec<u8>>, HashMap<String, Option<Grey>>) = Default::default();
    for m in &placed {
        let at = inside(&m.file, &car); let short = at.rsplit('/').next().unwrap_or("").to_string(); if m.views & 1 == 0 || m.lods & 2 == 0 || short.starts_with("civilian") { continue; } // only seen from the driver's seat, or in a showroom; the people in the cars of the traffic
        if !files.contains_key(&at) { match get(&at) { Ok(d) => { files.insert(at.clone(), d); } Err(e) => { left.push(e); continue; } } } let shade = m.shade.as_ref().map(|s| inside(s, &car)); if let Some(s) = shade.as_ref().filter(|s| !s.is_empty()) { greys.entry(s.clone()).or_insert_with(|| match get(s).and_then(|d| Grey::read(&d)) { Ok(g) => Some(g), Err(e) => { left.push(format!("shadows in corners of {short}: {e}")); None } }); }
        let grey = shade.as_ref().and_then(|s| greys.get(s)).and_then(|g| g.as_ref()); let cabin = at.contains("/interior/"); let wheel = if m.part == WHEEL || m.part == BRAKE && short.contains("rotor") { nearest([-m.at[12], 0., m.at[14]]) as i32 } else { -1 };
        // a wheel is read on its own first: one without the usual morphs is stretched to its size as a whole
        let mut own = BTreeMap::new();
        let odd = shape(&files[&at], m, wheel, cabin, grey, size(wheel.max(0) as usize), &short, if m.part == WHEEL { &mut own } else { &mut piles }, &mut p.shade).map_err(|e| format!("{short}: {e}"))?;
        if odd && fit(&mut own, hubs[wheel as usize], size(wheel as usize)) { left.push("wheels: brought to their size as a whole, because this game keeps their shapes in another way".into()); }
        for (k, (dots, index)) in own { let (d, i) = piles.entry(k).or_default(); let n = d.len() as u32; d.extend(dots); i.extend(index.into_iter().map(|x| x + n)); }
        if short.contains("exhaust") { let mut end = [0f32, 0., 9.]; for d in &files.get(&at).map(|b| spots(b)).unwrap_or_default() { if d[2] < end[2] { end = [-d[0], d[1], d[2]]; } } if end[2] < 9. { p.pipes.push(end); } }
    }
    for (i, h) in hubs.iter().enumerate() { lathe(*h, size(i), piles.entry((Look::Tyre as u8, false, i as i32)).or_default()); }
    let mut made: Vec<(u8, bool)> = vec![];
    for ((look, inside, wheel), (dots, index)) in piles { if index.is_empty() { continue; } let n = made.iter().position(|m| *m == (look, inside)).unwrap_or_else(|| { made.push((look, inside)); p.surfaces.push(LOOKS[look as usize].surface(inside)); made.len() - 1 }); p.piles.push(Pile { surface: n as u32, wheel: wheel as i8, dots, index }); }
    if !p.piles.iter().any(|q| q.wheel < 0) { return Err("no shape of a body was found".into()); }
    match get("manufacturercolors.bin").and_then(|b| paints(&b)) { Ok(l) => p.paints = l, Err(e) => left.push(format!("paints of the maker: {e}")) } left.sort(); left.dedup(); Ok((p, left))
}
/// The path of a material in Forza's library: the text that ends in .materialbin, whatever stands before it
fn library(b: &[u8]) -> String { const END: &[u8] = b".materialbin"; let low = b.to_ascii_lowercase(); let Some(i) = low.windows(END.len()).position(|w| w == END) else { return String::new() }; let from = b[..i].iter().rposition(|c| !(32..127).contains(c)).map_or(0, |k| k + 1); String::from_utf8_lossy(&b[from..i]).into_owned() }
/// All points of a shape, only to find the end of the exhaust
fn spots(b: &[u8]) -> Vec<[f32; 3]> { let Ok(l) = bundle(b) else { return vec![] }; let bone = l.iter().find(|b| &b.tag == b"Skel").and_then(|b| bones(b).ok()).and_then(|b| b.first().copied()).unwrap_or(STILL); l.iter().filter(|b| &b.tag == b"VerB" && b.id() == -1).filter_map(|b| Rows::new(b).ok()).filter(|r| r.stride >= 12).flat_map(|r| (0..r.n).filter_map(move |i| r.floats(i, 0))).map(|p| point(&bone, p)).collect() }

#[allow(clippy::too_many_arguments)]
fn shape(b: &[u8], m: &Placed, wheel: i32, cabin: bool, grey: Option<&Grey>, size: [f32; 3], short: &str, piles: &mut BTreeMap<(u8, bool, i32), (Vec<Dot>, Vec<u32>)>, shade: &mut Vec<f32>) -> Res<bool> {
    let mut odd = false; // a wheel that does not say how it takes its size
    let all = bundle(b)?; let of = |tag: &'static [u8; 4]| all.iter().filter(move |b| &b.tag == tag); let mut rows: HashMap<([u8; 4], i32), Rows> = HashMap::new(); for b in all.iter().filter(|b| [b"VerB", b"IndB", b"MBuf"].contains(&&b.tag)) { rows.insert((b.tag, b.id()), Rows::new(b)?); }
    let layouts: Vec<_> = of(b"VLay").map(layout).collect::<Res<_>>()?; let bones = match of(b"Skel").next() { Some(b) => bones(b)?, None => vec![] };
    let mut names: HashMap<i32, (String, String, Option<[f32; 3]>)> = HashMap::new(); for b in of(b"MatI") { let file = bundle(b.data).ok().and_then(|l| l.iter().find(|q| &q.tag == b"MATI").map(|q| library(q.data))).unwrap_or_default(); let file = file.rsplit(['\\', '/']).next().unwrap_or("").trim_end_matches(".materialbin").to_string(); let glass = bundle(b.data).ok().and_then(|l| l.iter().find(|q| &q.tag == b"MTPR").and_then(|q| lens(q.data))); names.insert(b.id(), (file, b.name(), glass)); }
    for b in of(b"Mesh") {
        let g = mesh(b)?; let dark = g.name == "Shadow"; if dark && (g.lods & 8 == 0 || wheel >= 0 || cabin) || !dark && g.lods & 2 == 0 { continue; } // the third shape throws the shadow, the first is seen
        let mut guess = false; let what = if dark { None } else { let (file, name, glass) = names.get(&g.material).ok_or("a mesh without a material")?; guess = glass.is_none() && short.contains("marker"); match look(file, name, short, g.bucket, *glass) { Some(l) => Some(l), None => continue } };
        let ib = rows.get(&(*b"IndB", g.ib)).ok_or("a mesh without its triangles")?; let lay = layouts.get(g.layout).ok_or("a mesh without a description of its points")?; let bone = usize::try_from(g.bone).ok().and_then(|i| bones.get(i)).copied().unwrap_or(STILL); let whole = then(&bone, &m.at);
        let part = |n: &str| lay.get(n).and_then(|&(slot, o, _)| { let &(id, stride, from) = g.streams.get(slot)?; let r = rows.get(&(*b"VerB", id))?; (r.stride == stride && stride > 0 && from % stride == 0).then_some((r, o, from / stride)) }); let pos = part("POSITION0").ok_or("a mesh without points")?; let nrm = part("NORMAL0"); let kind = |n: &str| lay.get(n).map_or(0, |l| l.2); let (flat, thin) = (kind("POSITION0"), kind("NORMAL0")); let uv = part("TEXCOORD2");
        // wheels are made for 10 inches and one metre; two morphs bring them to their size: the first the width, the second the inches. Order in the file: way 1, way 2, normal 1, normal 2, four halves each
        let morph = if m.part == WHEEL && g.morph.1 == 2 { rows.get(&(*b"MBuf", g.morph.0)).filter(|r| r.stride >= 32) } else { None }; if m.part == WHEEL && morph.is_none() { odd = true; } let much = [(1. - size[0]) / 0.9, (size[2] - 10.) / 14.]; let mut known: HashMap<u32, Option<Dot>> = HashMap::new();
        let mut dot = |i: u32| -> Option<Dot> { *known.entry(i).or_insert_with(|| {
            let at = |from: usize| usize::try_from(i as i64 + g.base + from as i64).ok(); let (mut p, lean) = match flat { 6 => (pos.0.floats(at(pos.2)?, pos.1)?, 0.), 13 => { let q = pos.0.small(at(pos.2)?, pos.1)?; ([0, 1, 2].map(|k| q[k] * g.big[k] + g.mid[k]), q[3]) } 10 => (pos.0.halves(at(pos.2)?, pos.1)?, 0.), _ => return None };
            // 37: from Motorsport 6 on the x of the normal lies in the fourth number of the place
            let mut n = nrm.and_then(|q| { let i = at(q.2)?; match thin { 10 => q.0.halves(i, q.1), 6 => q.0.floats(i, q.1), 13 => q.0.small(i, q.1).map(|v| [v[0], v[1], v[2]]), 37 => { let d = q.0.at(i, q.1, 4)?; let f = |k: usize| (i16::from_le_bytes([d[k], d[k + 1]]) as f32 / 32767.).max(-1.); Some([lean, f(0), f(2)]) } 24 => { let v = u32::from_le_bytes(q.0.at(i, q.1, 4)?.try_into().unwrap()); Some([0, 10, 20].map(|s| (v >> s & 1023) as f32 / 511.5 - 1.)) } _ => None } }).unwrap_or([0.; 3]);
            if let Some(r) = morph { let k = at(nrm.map_or(0, |q| q.2))?; for t in 0..2 { p = plus(p, r.halves(k, t * 8)?, much[t]); n = plus(n, r.halves(k, 16 + t * 8)?, much[t]); } }
            let light = match (grey, uv) { (Some(g_), Some(q)) => { let d = q.0.at(at(q.2)?, q.1, 4)?; let t = g.uv[2]; let c = |k: usize| u16::from_le_bytes([d[k], d[k + 1]]) as f32 / 65535.; g_.at(t[0] + c(0) * t[1], t[2] + c(2) * t[3]) } _ => 1. };
            let (p, n) = (point(&whole, p), way(&whole, n)); if p.iter().any(|x| !x.is_finite() || x.abs() > 50.) { return None; } Some(Dot { p: [-p[0], p[1], p[2]], n: [-n[0], n[1], n[2]], uv: [0.; 2], light, lamp: 0 })
        }) };
        let size = if g.wide { 4 } else { 2 }; if ib.stride != size { return Err("triangles of a wrong size".into()); } let from = g.from / size + g.first; let number = |i: usize| ib.at(from + i, 0, size).map(|d| if g.wide { u32::from_le_bytes(d.try_into().unwrap()) } else { u16::from_le_bytes([d[0], d[1]]) as u32 }); let mut new: HashMap<(u32, u8), u32> = HashMap::new();
        for t in 0..g.count / 3 {
            let t = [0, 2, 1].map(|k| number(t * 3 + k)); let [Some(a), Some(b), Some(c)] = t else { return Err("a triangle outside the file".into()) }; let ids = [a, b, c]; let [Some(a), Some(b), Some(c)] = ids.map(&mut dot) else { return Err("a triangle without its points".into()) };
            let Some(l) = what else { for d in [a, b, c] { shade.extend(d.p); } continue }; let l = if guess && l == Look::Amber && a.p[2] < 0. { Look::Red } else { l }; /* markers without a colour: red behind */ let lamp = if wheel < 0 { l.lamp(a.p[0] + b.p[0] + c.p[0], a.p[2] > 0.) } else { 0 }; let (dots, index) = piles.entry((l as u8, cabin, wheel)).or_default();
            for (i, d) in ids.into_iter().zip([a, b, c]) { index.push(*new.entry((i, lamp)).or_insert_with(|| { dots.push(Dot { lamp, ..d }); dots.len() as u32 - 1 })); }
        }
    }
    Ok(odd)
}
/// Stretches a rim so that it is as big as the tyre asks for. True when it was not already
fn fit(piles: &mut BTreeMap<(u8, bool, i32), (Vec<Dot>, Vec<u32>)>, h: [f32; 3], [w, _, inch]: [f32; 3]) -> bool {
    let (mut far, mut lo, mut hi) = (0f32, f32::MAX, f32::MIN);
    for d in piles.values().flat_map(|p| &p.0) { far = far.max((d.p[1] - h[1]).hypot(d.p[2] - h[2])); lo = lo.min(d.p[0]); hi = hi.max(d.p[0]); }
    let (rim, span) = (inch * 0.0127, hi - lo);
    if far < 0.01 || span < 0.01 || ((0.9..1.12).contains(&(far / rim)) && (0.5..1.5).contains(&(span / w))) { return false; }
    let (k, kx) = (rim / far, w / span);
    let out = if h[0] > 0. { hi } else { lo }; // the outer face stays at the hub
    for d in piles.values_mut().flat_map(|p| &mut p.0) { d.p = [h[0] + (d.p[0] - out) * kx, h[1] + (d.p[1] - h[1]) * k, h[2] + (d.p[2] - h[2]) * k]; d.n = unit([d.n[0] / kx, d.n[1] / k, d.n[2] / k]); }
    true
}
/// A tyre around a hub. The rim begins at the hub and goes inwards by the width
fn lathe(h: [f32; 3], [w, side, inch]: [f32; 3], (dots, index): &mut (Vec<Dot>, Vec<u32>)) {
    const ROUND: u32 = 64; let (r, out) = (inch * 0.0127, inch * 0.0127 + side); let s = side; let way = if h[0] > 0. { -1. } else { 1. }; // from the outer face to the middle of the car
    let line = [(0.012, r - 0.004), (-0.004, r + 0.18 * s), (-0.010, r + 0.45 * s), (-0.004, r + 0.75 * s), (0.012, r + 0.93 * s), (0.030, out), (w * 0.5, out + 0.001), (w - 0.030, out), (w - 0.012, r + 0.93 * s), (w + 0.004, r + 0.75 * s), (w + 0.010, r + 0.45 * s), (w + 0.004, r + 0.18 * s), (w - 0.012, r - 0.004)];
    let first = dots.len() as u32; let n = line.len(); for k in 0..=ROUND { let (s, c) = (k as f32 / ROUND as f32 * std::f32::consts::TAU).sin_cos(); for (i, &(x, q)) in line.iter().enumerate() { let (a, b) = (line[i.saturating_sub(1)], line[(i + 1).min(n - 1)]); let (dx, dr) = (b.0 - a.0, b.1 - a.1); let v = unit([-dr * way, dx * c, dx * s]); dots.push(Dot { p: [h[0] + x * way, h[1] + q * c, h[2] + q * s], n: v, uv: [0.; 2], light: 0.8, lamp: 0 }); } }
    for k in 0..ROUND { for i in 0..n as u32 - 1 { let a = first + k * n as u32 + i; let b = a + n as u32; for t in [[a, a + 1, b], [b, a + 1, b + 1]] { let q = t.map(|i| dots[i as usize]); let f = across(plus(q[1].p, q[0].p, -1.), plus(q[2].p, q[0].p, -1.)); index.extend(if along(f, q[0].n) >= 0. { t } else { [t[0], t[2], t[1]] }); } } }
}

/// "205/60R14" for all, or "205/60R14,225/50R15" for front and rear
pub fn sizes(s: &str) -> Res<[[f32; 3]; 2]> { let l: Vec<[f32; 3]> = s.split(',').map(tyre).collect::<Option<_>>().ok_or("--tyres: for example 205/60R14, or 205/60R14,225/50R15 for front and rear")?; Ok([l[0], l[l.len() - 1]]) }

/// The files of an unpacked car: name in small letters with "/" -> where it lies
fn loose(dir: &Path) -> HashMap<String, PathBuf> {
    fn walk(at: &Path, under: &str, deep: u8, all: &mut HashMap<String, PathBuf>) {
        for e in fs::read_dir(at).into_iter().flatten().flatten() { let Ok(kind) = e.file_type() else { continue }; let name = format!("{under}{}", e.file_name().to_string_lossy().to_lowercase()); if kind.is_dir() { if deep > 0 { walk(&e.path(), &format!("{name}/"), deep - 1, all); } } else if kind.is_file() { all.insert(name, e.path()); } }
    }
    let mut all = HashMap::new(); walk(dir, "", 6, &mut all); all
}
fn has_a_car<'a>(names: impl Iterator<Item = &'a String> + Clone) -> bool { ["carbin", "modelbin"].iter().all(|e| names.clone().any(|n| n.ends_with(&format!(".{e}")))) }
/// A zip or a folder with a car of Motorsport 5 or Horizon 2 or newer in it: the older games have no .modelbin
pub fn is(path: &Path) -> bool { if path.is_dir() { return has_a_car(loose(path).keys()); } path.is_file() && fs::read(path).is_ok_and(|b| b.starts_with(b"PK") && Zip::open(&b).is_ok_and(|z| has_a_car(z.files.keys()))) }
pub fn read(path: &Path, ask: &Ask) -> Res<Done> {
    let name = path.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    // asked for, else from a mod's own file, else from the database of the game
    let own = match &ask.tyres { Some(s) => Some(sizes(s)?), None => fs::read_to_string(path.with_file_name("car.sql")).ok().and_then(|t| from_sql(&t)).or_else(|| db::tyres(&db::near(path)?, &name)) };
    let (car, left) = if path.is_dir() {
        let files = loose(path);
        port(&files.keys().cloned().collect::<Vec<_>>(), &|n| fs::read(files.get(n).ok_or_else(|| format!("{n} is not in the folder"))?).map_err(|e| format!("{n}: {e}")), ask.name.as_deref(), own)?
    } else {
        let b = fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let zip = Zip::open(&b)?;
        port(&zip.files.keys().cloned().collect::<Vec<_>>(), &|n| zip.get(n), ask.name.as_deref(), own)?
    };
    Ok(Done { car, left, specs: db::near(path).and_then(|d| crate::specs::forza(&d, &name)) })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn every_element_has_its_own_place() { for each in [1, 4, 8, 16] { let mut l: Vec<usize> = (0..256).flat_map(|y| (0..256).map(move |x| place(x, y, each, 256))).collect(); l.sort(); assert!(l.iter().enumerate().all(|(i, a)| *a == i * each), "{each} bytes"); } }
    #[test] fn surfaces() {
        let l = |f, n, m, b| look(f, n, m, b, None); assert_eq!(l("carpaint", "Material__111", "fenders_a.modelbin", 17), Some(Look::Paint)); assert_eq!(l("gls_window", "gls_window", "glassrf_a.modelbin", 60), Some(Look::Window)); assert_eq!(l("chrome_alpha", "badge", "trunk_a.modelbin", 56), None); assert_eq!(l("gls_red", "gls_red", "glassltl_a.modelbin", 60), Some(Look::Red));
        let c = |c| look("gls_ch1custom_001", "x", "glassltl_a.modelbin", 60, Some(c)); assert_eq!((c([0.578, 0.002, 0.002]), c([1., 0.223, 0.013]), c([1.; 3])), (Some(Look::Red), Some(Look::Amber), Some(Look::White)));
        let mut b = vec![1, 2, 0, 0xBF, 0xD9, 0x25, 0x19, 1]; for x in [1f32, 0.25, 0., 1.] { b.extend(x.to_le_bytes()); } assert_eq!(lens(&b), Some([1., 0.25, 0.])); assert_eq!(lens(&b[..12]), None);
    }
    /// A small car written by hand in the way of one game: version of the scene, of its shapes and parts, of the meshes
    struct Way { game: &'static str, motor: bool, scene: u16, shape: u16, part: u16, up: u16, mesh: u8, bundle: u8, small: bool }
    const WAYS: [Way; 9] = [
        Way { game: "Motorsport 5", motor: true, scene: 4, shape: 11, part: 2, up: 2, mesh: 5, bundle: 0, small: false }, Way { game: "Horizon 2", motor: false, scene: 5, shape: 15, part: 2, up: 3, mesh: 7, bundle: 0, small: false },
        Way { game: "Motorsport 6", motor: true, scene: 5, shape: 16, part: 2, up: 3, mesh: 8, bundle: 1, small: true }, Way { game: "Motorsport 7", motor: true, scene: 5, shape: 19, part: 2, up: 3, mesh: 8, bundle: 1, small: true }, Way { game: "Horizon 3", motor: false, scene: 5, shape: 17, part: 2, up: 3, mesh: 8, bundle: 1, small: true },
        Way { game: "Horizon 4", motor: false, scene: 6, shape: 18, part: 2, up: 3, mesh: 9, bundle: 1, small: true }, Way { game: "Horizon 5", motor: false, scene: 6, shape: 18, part: 2, up: 3, mesh: 10, bundle: 1, small: true }, Way { game: "Motorsport 8", motor: true, scene: 10, shape: 20, part: 3, up: 4, mesh: 11, bundle: 1, small: true }, Way { game: "Horizon 6", motor: false, scene: 7, shape: 21, part: 2, up: 3, mesh: 13, bundle: 1, small: true },
    ];
    #[derive(Default)] struct Out(Vec<u8>);
    impl Out {
        fn b(&mut self, l: &[u8]) -> &mut Self { self.0.extend(l); self } fn h(&mut self, l: &[u16]) -> &mut Self { for x in l { self.0.extend(x.to_le_bytes()); } self } fn w(&mut self, l: &[u32]) -> &mut Self { for x in l { self.0.extend(x.to_le_bytes()); } self } fn f(&mut self, l: &[f32]) -> &mut Self { for x in l { self.0.extend(x.to_le_bytes()); } self } fn t(&mut self, s: &str) -> &mut Self { self.w(&[s.len() as u32]).b(s.as_bytes()) }
    }
    /// Pieces: tag, version, what is said about it, contents
    type Piece = ([u8; 4], (u8, u8), Vec<([u8; 4], Vec<u8>)>, Vec<u8>);
    fn bundled(minor: u8, l: &[Piece]) -> Vec<u8> {
        let back = |t: &[u8; 4]| [t[3], t[2], t[1], t[0]]; let mut o = Out::default(); o.b(b"burG").b(&[1, minor]); if minor >= 1 { o.b(&[0; 10]).w(&[l.len() as u32]); } else { o.h(&[l.len() as u16]).b(&[0; 8]); }
        let mut at = o.0.len() + l.len() * 24; let mut tail = Out::default();
        for (tag, v, about, data) in l { let head = at + tail.0.len(); let mut off = about.len() * 8; let (mut table, mut said) = (Out::default(), Out::default()); for (i, (t, d)) in about.iter().enumerate() { table.b(&back(t)).h(&[(d.len() as u16) << 4, (off - i * 8) as u16]); off += d.len(); said.b(d); } tail.b(&table.0).b(&said.0); let here = at + tail.0.len(); tail.b(data); o.b(&back(tag)).b(&[v.0, v.1]).h(&[about.len() as u16]).w(&[head as u32, here as u32, data.len() as u32, data.len() as u32]); }
        at = 0; let _ = at; o.b(&tail.0); o.0
    }
    fn quarter(x: f32) -> u16 { (x * 32767.).round() as i16 as u16 }
    fn half(x: f32) -> u16 { if x == 0. { 0 } else { let e = x.abs().log2().floor(); (if x < 0. { 0x8000 } else { 0 }) | (((e + 15.) as u16) << 10) | ((x.abs() / 2f32.powf(e) - 1.) * 1024.).round() as u16 } }
    /// Two triangles between four places, all with the same normal
    fn model(w: &Way, at: [[f32; 3]; 4], n: [f32; 3], material: &str) -> Vec<u8> {
        let id = |i: i32| vec![(*b"Id  ", i.to_le_bytes().to_vec())]; let (big, mid) = ([4f32, 2., 4.], [0.5f32, 0.25, -0.5]);
        let (mut pos, mut nrm, mut lay) = (Out::default(), Out::default(), Out::default());
        for p in at { if w.small { pos.h(&[0, 1, 2].map(|k| quarter((p[k] - mid[k]) / big[k]))).h(&[quarter(n[0])]); nrm.h(&[quarter(n[1]), quarter(n[2])]); } else { pos.f(&p); nrm.h(&n.map(half)).h(&[0]); } }
        let (a, b) = if w.small { (8, 4) } else { (12, 8) }; let rows = |stride: usize, d: Vec<u8>| { let mut o = Out::default(); o.w(&[(d.len() / stride) as u32, d.len() as u32]).h(&[stride as u16, 1]).w(&[0]).b(&d); o.0 };
        lay.h(&[2]).t("POSITION").t("NORMAL").h(&[2]).h(&[0, 0, 0, 0]).w(&[if w.small { 13 } else { 6 }, u32::MAX, 0]).h(&[1, 0, 1, 0]).w(&[if w.small { 37 } else { 10 }, u32::MAX, 0]).w(&[0, 0]);
        let mut index = Out::default(); index.h(&[0, 1, 2, 0, 2, 3]);
        let v = w.mesh; let mut m = Out::default(); if v >= 13 { m.w(&[1]); } if v >= 9 { m.h(&[9, 5, 9, 9]); } else { m.h(&[5]); } m.h(&[0xFFFF, 2]).b(&[0, 0]).h(&[17]).b(&[0, 0]); if v >= 10 { m.w(&[0]); } else { m.b(&[0]); } m.b(&[0, 0]).h(&[4]).w(&[7, 0, 0, 0, 6, 2]); if v >= 6 { m.f(&[0.6]).w(&[4]); } if v >= 11 { m.w(&[4, 0, 1, 2, 3]); } m.w(&[0, 2]); for (i, stride) in [(1, a), (2, b)] { m.w(&[i, i - 1, stride, 0]); if v >= 12 { m.w(&[0]); } } m.w(&[u32::MAX, u32::MAX, 1, 3, 0]); for _ in 0..5 { m.f(&[0., 1., 0., 1.]); } if v >= 8 { if w.small { m.f(&big).f(&[1.]).f(&mid).f(&[0.]); } else { m.f(&[1., 1., 1., 1., 0., 0., 0., 0.]); } }
        let inner = bundled(w.bundle, &[(*b"MATI", (1, 0), vec![], { let p = format!("Game:\\Media\\_library\\materials\\{material}.materialbin"); let mut d = vec![p.len() as u8]; d.extend(p.bytes()); d.push(0); d })]);
        let name = |s: &str, i: i32| { let mut l = id(i); l.push((*b"Name", s.bytes().collect())); l };
        bundled(w.bundle, &[(*b"VLay", (1, 1), id(0), lay.0), (*b"VerB", (1, 0), id(1), rows(a as usize, pos.0)), (*b"VerB", (1, 0), id(2), rows(b as usize, nrm.0)), (*b"IndB", (1, 0), id(7), rows(2, index.0)), (*b"MatI", (1, 0), name(material, 5), inner), (*b"Mesh", (1, v), name("panel", 0), m.0)])
    }
    fn car_of(w: &Way) -> HashMap<String, Vec<u8>> {
        let mut o = Out::default(); let kind = |n: u32, v: u16, from: u16| if w.motor && v >= from && n >= 42 { n + 1 } else { n };
        let shape = |o: &mut Out, file: &str, at: [f32; 3]| {
            let v = w.shape; o.h(&[v]).t(&format!("Game:\\Media\\cars\\TST_Box_01\\scene\\{file}")).f(&[1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1., 0.]).f(&at).f(&[1.]).h(&[2]).t("root").h(&[0]).b(&[0]).w(&[1]);
            o.w(&[1]).t("x").w(&[3]).b(&[1, 2, 3]).w(&[1]).t("y").w(&[4]); if v >= 21 { o.w(&[0]); } o.b(&[1]).f(&[0.5]).w(&[8]).f(&[1.]).w(&[0]).b(&[0]).b(&[0, 0]).w(&[1, 1, 0, 0]); if v >= 12 { o.t("body"); } if v >= 13 { o.b(&[7; 16]); } if v >= 14 { o.b(&[0; 20]); }
            if !w.motor && v >= 15 { o.w(&[1]); } if v >= if w.motor { 15 } else { 16 } { o.w(&[1]).b(&[9; 16]); }
            if w.motor { if v >= 16 { o.w(&[1]); } if v >= 17 { o.b(&[1]); } if v >= 18 { o.t("rain"); } if v >= 19 { o.t(""); } if v >= 20 { o.b(&[0; 11]); } } else { if v >= 17 { o.b(&[4]); } if v >= 18 { o.w(&[1]); } if v >= 21 { o.w(&[0]).t(""); } }
        };
        o.h(&[w.scene]).b(&[1; 16]); if w.scene >= 5 { o.b(&[1]); } o.w(&[77]).t("TST_Box_01").t("skeleton").h(&[0x7E]).w(&[2]);
        o.b(&[2]).h(&[w.part]).w(&[2, 1]); shape(&mut o, "body_a.modelbin", [0.; 3]); o.b(&[0; 32]);
        o.b(&[kind(WHEEL, w.part, 3) as u8]).h(&[w.part]).w(&[kind(WHEEL, w.part, 3), 4]); for (x, z) in [(0.7, 1.3), (-0.7, 1.3), (0.7, -1.2), (-0.7, -1.2)] { shape(&mut o, "wheel_a.modelbin", [x, 0.1, z]); } o.b(&[0; 32]);
        o.w(&[1]).h(&[w.up]).w(&[36, 2]); for (id, own) in [(100, 1), (200, 0)] { o.h(&[if w.up < 3 { 2 } else { 3 }]).b(&[0, own]).w(&[id, 0]).b(&[1]); if w.up < 3 { o.w(&[1]); shape(&mut o, if own == 1 { "hood_a.modelbin" } else { "hood_race.modelbin" }, [0.; 3]); } o.b(&[0; 32]); }
        if w.up >= 3 { o.w(&[2]); for (id, f) in [(100, "hood_a.modelbin"), (200, "hood_race.modelbin")] { o.w(&[1, id]); shape(&mut o, f, [0.; 3]); } }
        if !w.motor && w.scene >= 6 { o.b(&[1]); } if !w.motor && w.scene >= 7 { o.b(&[1]); }
        let wall = [[-0.8, 0.2, 2.], [-0.8, 0.9, 2.], [0.8, 0.9, 2.], [0.8, 0.2, 2.]]; let lid = [[-0.7, 0.9, 1.], [-0.7, 0.9, 2.], [0.7, 0.9, 2.], [0.7, 0.9, 1.]]; let rim = [[0f32, 0.2, 0.2], [0., -0.2, 0.2], [0.2, -0.2, -0.2], [0.2, 0.2, -0.2]];
        [("tst_box_01.carbin".to_string(), o.0), ("scene/body_a.modelbin".into(), model(w, wall, [0.6, 0., 0.8], "carpaint_metallic")), ("scene/hood_a.modelbin".into(), model(w, lid, [0., 1., 0.], "carpaint_metallic")), ("scene/wheel_a.modelbin".into(), model(w, rim, [-1., 0., 0.], "aluminum_brushed"))].into()
    }
    /// The same car in the ways of nine games comes out the same. No proof for their real files, but every version is read to its last byte as ForzaTech Studio describes it
    #[test] fn a_car_of_every_game() {
        let mut first: Option<Car> = None;
        for w in &WAYS {
            let files = car_of(w); let names: Vec<String> = files.keys().cloned().collect(); let (c, left) = port(&names, &|n| files.get(n).cloned().ok_or(format!("{n} is missing")), None, Some([[0.205, 0.123, 14.]; 2])).unwrap_or_else(|e| panic!("{}: {e}", w.game));
            assert!(!left.iter().any(|l| l.contains("modelbin")), "{}: {left:?}", w.game); assert!(c.from.contains(w.game.split(' ').next().unwrap()) || w.scene <= 5, "{} is taken for {}", w.game, c.from); // up to scene 5 both series look alike
            let far = c.piles.iter().filter(|p| p.wheel == 0 && c.surfaces[p.surface as usize].kind != Kind::Tyre).flat_map(|p| &p.dots).map(|d| (d.p[1] - 0.1).hypot(d.p[2] - 1.3)).fold(0f32, f32::max); assert!((far - 14. * 0.0127).abs() < 2e-3, "{}: a rim of {far}", w.game);
            if let Some(f) = &first { assert_eq!((f.piles.len(), f.surfaces.len(), f.wheels.len()), (c.piles.len(), c.surfaces.len(), c.wheels.len()), "{}", w.game); for (a, b) in f.piles.iter().zip(&c.piles) { assert_eq!(a.index, b.index, "{}", w.game); for (a, b) in a.dots.iter().zip(&b.dots) { for k in 0..3 { assert!((a.p[k] - b.p[k]).abs() < 5e-4 && (a.n[k] - b.n[k]).abs() < 2e-3, "{}: {a:?} {b:?}", w.game); } } } } else { first = Some(c); }
            for (name, d) in &files { for cut in (0..d.len()).step_by(7) { let mut f = files.clone(); f.insert(name.clone(), d[..cut].to_vec()); let _ = port(&names, &|n| f.get(n).cloned().ok_or("missing".into()), None, None); } } // a broken file gives a message, never a crash
        }
    }
    #[test] fn a_picture_of_the_pc() {
        let mut head = Out::default(); head.w(&[56, 80]).b(&[1; 16]).w(&[8, 4, 1]).h(&[1]).b(&[1, 0]).w(&[0, 0, 0, 0, 64, 0]).w(&[3, 76, 0]).w(&[16, 4, 0]); let g = Grey::plain(&head.0, &[9, 9, 9, 9, 200, 10, 0, 0, 0, 0, 0, 0, 40, 40, 0, 0, 0, 0, 0, 0]).unwrap(); assert_eq!((g.w, g.h, g.px[0], g.px[7]), (8, 4, 200, 40)); for cut in 0..head.0.len() { let _ = Grey::plain(&head.0[..cut], &[0; 20]); }
    }
    #[test] fn sizes_of_tyres() {
        let t = tyre("205/60R14").unwrap(); assert!((t[0] - 0.205).abs() < 1e-6 && (t[1] - 0.123).abs() < 1e-6 && t[2] == 14.); for bad in ["", "205", "205/60", "9/60R14", "205/60R99", "a/bRc"] { assert!(tyre(bad).is_none(), "{bad}"); }
        let s = "INSERT INTO \"Data_Car\" (\"Id\", \"DisplayName\", \"FrontTireWidthMM\", \"FrontTireAspect\", \"FrontWheelDiameterIN\", \"RearTireWidthMM\", \"RearTireAspect\", \"RearWheelDiameterIN\") VALUES (7, 'a, b)', 205, 60, 14, 225, 50, 15);"; assert_eq!(from_sql(s), Some([tyre("205/60R14").unwrap(), tyre("225/50R15").unwrap()])); assert_eq!(from_sql("nothing"), None);
    }
    #[test] fn a_tyre_looks_outwards() { let (h, mut t) = ([0.7, 0.3, 1.3], Default::default()); lathe(h, [0.205, 0.123, 14.], &mut t); let (dots, index) = t; assert_eq!(index.len(), 64 * 12 * 6); for t in index.chunks(3) { let [a, b, c] = [0, 1, 2].map(|k| dots[t[k] as usize]); assert!(along(face(a.p, b.p, c.p), a.n) >= 0.); } }
    /// A whole car, when there is one here: REDSF_FORZA_CAR=car.zip
    #[test] fn a_real_car() {
        let Some(f) = std::env::var_os("REDSF_FORZA_CAR") else { return }; let d = read(Path::new(&f), &Ask::default()).unwrap(); let c = Car::read(&d.car.bytes()).unwrap(); let (mut same, mut all) = (0usize, 0usize);
        for q in &c.piles { for t in q.index.chunks(3) { let [a, b, c] = [0, 1, 2].map(|k| q.dots[t[k] as usize]); all += 1; same += (along(face(a.p, b.p, c.p), plus(plus(a.n, b.n, 1.), c.n, 1.)) >= 0.) as usize; } } println!("{same} of {all} triangles look the way of their normals"); assert!(same * 100 > all * 97);
    }
}
