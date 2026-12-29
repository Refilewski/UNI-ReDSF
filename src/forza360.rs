//! Forza Horizon 1 and Forza Motorsport 4 (Xbox 360). docs/forza-xbox-360.md says what is known about the files and from whom.
//! Everything in them has the highest byte first. Axes: +x right side of the car, +y up, front at -z
use crate::{car::*, db, math::*, pic::Pic, read::{Read, Zip}, Ask, Done, Res};
use std::{collections::{BTreeMap, BTreeSet, HashMap}, fs, path::Path};

// ---------------------------------------------------------------- the shape: .carbin
struct Part { material: String, lod: i32, uv: [f32; 4], tris: Vec<[u32; 3]> }
/// near: the points of the finest shape (lod 0), dots: of all others
struct Section { name: String, dots: Vec<Dot>, near: Vec<Dot>, parts: Vec<Part> }

const EMPTY: [f32; 6] = [f32::MAX, f32::MAX, f32::MAX, f32::MIN, f32::MIN, f32::MIN]; // the box around nothing
fn begins(b: &[u8], at: usize) -> bool {
    let mut r = Read { b, at };
    let (Ok(mark), Ok(v)) = (r.be32(), r.be_floats::<9>()) else { return false };
    let near = |l: &[f32]| l.iter().all(|x| x.is_finite() && x.abs() < 100.);
    (mark == 2 || mark == 5) && near(&v[..3]) && (near(&v[3..]) || v[3..] == EMPTY)
}
/// begins, and a name and a version stand where they have to
fn begins_surely(b: &[u8], at: usize) -> bool {
    let look = || -> Res<bool> {
        let mut r = Read { b, at: at + 68 };
        let n = r.be_count(16)?; r.take(n * 16 + 4)?; let n = r.be_count(2)?; r.take(n * 2 + 12)?;
        let n = r.u8()? as usize; let name = r.take(n)?; let v = r.be32()?;
        Ok(n > 0 && name.iter().all(|c| (33..127).contains(c)) && (v == 2 || v == 3))
    };
    begins(b, at) && look().unwrap_or(false)
}

/// Lists and strips of triangles. A strip ends at a number that is no point
fn triangles(kind: u32, i: &[u32], short: bool) -> Res<Vec<[u32; 3]>> {
    match kind {
        4 => Ok(i.chunks_exact(3).map(|t| [t[0], t[1], t[2]]).collect()),
        6 => {
            let end = |x: u32| x == 0xFFFFFF || x == u32::MAX;
            let small = short || i.iter().all(|&x| end(x) || x <= 0xFFFF);
            let mut l = vec![];
            for run in i.split(|&x| end(x) || small && x == 0xFFFF) { for (k, t) in run.windows(3).enumerate() { if t[0] != t[1] && t[1] != t[2] && t[0] != t[2] { l.push(if k % 2 == 0 { [t[0], t[1], t[2]] } else { [t[1], t[0], t[2]] }); } } }
            Ok(l)
        }
        k => Err(format!("triangles of an unknown kind ({k})")),
    }
}
fn part(r: &mut Read, version: u32) -> Res<Part> {
    r.take(5)?;
    let uv = r.be_floats::<8>()?;
    r.take(36)?;
    let n = r.be_count(1)?;
    if n > 255 { return Err("a name without sense".into()); }
    let material = String::from_utf8_lossy(r.take(n)?).into_owned();
    let (lod, kind) = (r.be32()? as i32, r.be32()?);
    r.take(56 + 4 + if version >= 3 { 4 } else { 0 })?;
    let (n, size) = (r.be32()? as usize, r.be32()? as usize);
    if size != 2 && size != 4 || n.saturating_mul(size) > r.left() { return Err(format!("{material}: triangles of a wrong size")); }
    let index: Vec<u32> = r.take(n * size)?.chunks_exact(size).map(|c| c.iter().fold(0, |s, &x| s << 8 | x as u32)).collect();
    r.take(4)?;
    Ok(Part { material, lod, uv: [uv[0], uv[1], uv[2], uv[3]], tris: triangles(kind, &index, size == 2)? })
}
/// Points: place as a share of the box, uv, direction as a turn. uv stays as it is in the file (0 to 1): every part stretches it its own way
fn points(raw: &[u8], size: usize, v: &[f32; 9]) -> Res<Vec<Dot>> {
    if raw.is_empty() { return Ok(vec![]); }
    if size != 28 && size != 32 { return Err(format!("points of {size} bytes")); }
    let l: Vec<([f32; 3], [f32; 2], P, u8)> = raw.chunks_exact(size).map(|d| {
        let s = |i: usize| i16::from_be_bytes([d[i * 2], d[i * 2 + 1]]) as f32 / 32767.;
        let u = |i: usize| u16::from_be_bytes([d[i * 2], d[i * 2 + 1]]) as f32 / 65535.;
        let k = if s(11) < 0. { -1. } else { 1. };
        let [x, y, z, w] = [8, 9, 10, 11].map(|i| s(i) * k);
        ([0, 1, 2].map(|i| s(i) * s(3)), [u(4), u(5)], unit([1. - 2. * (y * y + z * z), 2. * (x * y + w * z), 2. * (x * z - w * y)]), d[24])
    }).collect();
    let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
    for d in &l { for k in 0..3 { lo[k] = lo[k].min(d.0[k]); hi[k] = hi[k].max(d.0[k]); } }
    // the light in corners, 0 to about 107. In some sections of Motorsport 4 something else stands there
    let kinds: BTreeSet<u8> = l.iter().map(|d| d.3).collect();
    let known = kinds.len() >= 3 && kinds.last().is_some_and(|m| *m <= 115);
    Ok(l.into_iter().map(|(p, uv, n, a)| Dot { p: std::array::from_fn(|k| { let far = hi[k] - lo[k]; v[3 + k] + if far > 1e-9 { (p[k] - lo[k]) / far } else { 0. } * (v[6 + k] - v[3 + k]) + v[k] }), n, uv, light: if known { (a as f32 / 100.).min(1.) } else { 0.8 }, lamp: 0 }).collect())
}
fn section(r: &mut Read) -> Res<(Section, u32)> {
    if !begins(r.b, r.at) { return Err("a part does not begin where it should".into()); }
    r.take(4)?;
    let v = r.be_floats::<9>()?;
    r.take(28)?;
    let n = r.be_count(16)?; r.take(n * 16 + 4)?;
    let n = r.be_count(2)?; r.take(n * 2 + 12)?;
    let n = r.u8()? as usize;
    let name = r.take(n)?;
    if !name.iter().all(|c| (33..127).contains(c)) { return Err("a part without a name".into()); }
    let name = String::from_utf8_lossy(name).into_owned();
    let version = r.be32()?;
    if version != 2 && version != 3 { return Err(format!("{name}: a part of version {version}")); }
    let (n, size) = (r.be32()? as usize, r.be32()? as usize);
    if version == 3 && r.be32()? != 0 { r.take(4)?; }
    let dots = points(r.take(n.saturating_mul(size))?, size, &v).map_err(|e| format!("{name}: {e}"))?;
    r.take(4)?;
    let mut parts = vec![];
    for _ in 0..r.be_count(100)? { parts.push(part(r, version).map_err(|e| format!("{name}: {e}"))?); }
    r.take(4)?;
    let (n, size) = ((r.be32()? as i32).max(0) as usize, r.be32()? as usize);
    if version == 3 && n > 0 && r.be32()? != 0 { r.take(4)?; }
    let near = points(r.take(n.saturating_mul(size))?, size, &v).map_err(|e| format!("{name}: {e}"))?;
    if version == 2 { r.take(9)?; blocks(r)?; r.take(4)?; blocks(r)?; } else { let at = r.at; if tail(r, n).is_err() { r.at = at; tail_of_skin(r)?; } }
    Ok((Section { name, dots, near, parts }, version))
}
fn blocks(r: &mut Read) -> Res<()> { let (a, b) = (r.be32()? as usize, r.be32()? as usize); r.take(a.saturating_mul(b))?; Ok(()) }
fn to_next(r: &mut Read, l: impl Iterator<Item = usize>) -> bool { let end = r.b.len(); for at in l { if begins_surely(r.b, at) || at + 32 >= end { r.at = at.min(end); return true; } } false }
/// The end of a part of Horizon 1: two lists with something for every point. What follows them is found by looking for the next part
fn tail(r: &mut Read, near: usize) -> Res<()> {
    r.take(13)?;
    for _ in 0..2 { let (a, b) = (r.be32()? as usize, r.be32()? as usize); r.take(4)?; if a.saturating_mul(b) > r.left() { return Err("the end of a part".into()); } r.take(a * b)?; if r.at == r.b.len() { return Ok(()); } if a * b == 0 { break; } }
    let at = r.at;
    if !to_next(r, (0..=16).step_by(4).flat_map(|k| [at + k, at + k + near * 4])) { return Err("the end of a part".into()); }
    Ok(())
}
/// The same for a part whose points hang on bones: the lists stand elsewhere and are longer
fn tail_of_skin(r: &mut Read) -> Res<()> {
    let bad = || "the end of a part is not known here".to_string();
    let from = r.at;
    let mut at = from + 2 + r.b.get(from..(from + 24).min(r.b.len())).ok_or_else(bad)?.windows(6).position(|w| w == [1, 1, 0, 0, 0, 3]).ok_or_else(bad)?;
    let num = |i: usize| Read { b: r.b, at: i }.be32().ok();
    while let Some(k) = num(at) {
        if k != 3 { if num(at + 4) == Some(3) { at += 4; continue; } break; }
        let (Some(n), Some(size)) = (num(at + 4), num(at + 8)) else { break };
        let end = (n as usize).checked_mul(size as usize).and_then(|x| x.checked_add(at + 16)).filter(|e| *e <= r.b.len()).ok_or_else(bad)?;
        if n > 0 && (size > 32 || size % 4 != 0) { return Err(bad()); }
        at = end;
    }
    if to_next(r, (0..=40).step_by(4).map(|k| at + k)) { Ok(()) } else { Err(bad()) }
}
/// The parts, whether all could be read, and the game. The head before them has a different length in every kind of file, so the first part is looked for
fn carbin(b: &[u8]) -> Res<(Vec<Section>, bool, &'static str)> {
    let kind = Read::new(b).be32()?;
    if ![1, 2, 3, 5].contains(&kind) { return Err(format!("a .carbin of kind {kind}: known are those of Forza Horizon 1 and Forza Motorsport 4")); }
    let mut best: (Vec<Section>, u32) = (vec![], 0);
    let from = if kind == 5 && begins(b, 0x4E0) { 0x4DC } else { 0x100 };
    for at in (from..b.len().min(from + 0x4000)).step_by(4) {
        let mut r = Read { b, at };
        let Ok(n @ 1..=255) = r.be32() else { continue };
        if !begins(b, at + 4) { continue; }
        let (mut l, mut version) = (vec![], 0);
        while l.len() < n as usize { match section(&mut r) { Ok((s, v)) => { l.push(s); version = v; } Err(_) => break } }
        let all = l.len() == n as usize;
        if l.len() > best.0.len() { best = (l, version); }
        if all { return Ok((best.0, true, game(best.1))); }
    }
    if best.0.is_empty() { return Err("no shape was found in the .carbin".into()); }
    Ok((best.0, false, game(best.1)))
}
fn game(version: u32) -> &'static str { if version == 3 { "Forza Horizon" } else { "Forza Motorsport 4" } }

/// The car as it leaves the factory: of parts named hooda, hoodb ... only the first; none for racing; lamps that fold out stay in
fn stock(names: &[String]) -> Vec<bool> {
    let has = |n: &str| names.iter().any(|x| x == n);
    let low = |n: &str| names.iter().any(|x| x.eq_ignore_ascii_case(n));
    names.iter().map(|n| {
        if n.len() > 4 && n.ends_with("race") { return false; }
        if n.len() > 2 && n.to_lowercase().ends_with("up") && n.is_char_boundary(n.len() - 2) { let base = &n[..n.len() - 2]; if low(base) || low(&format!("{base}down")) { return false; } }
        match n.char_indices().last() { Some((i, c)) if i > 0 && c.is_ascii_lowercase() && c != 'a' => !(has(&format!("{}a", &n[..i])) || has(&format!("{}b", &n[..i]))), _ => true }
    }).collect()
}

// ---------------------------------------------------------------- pictures: .xds
/// Where block n of a picture lies: tiles of 32x32 blocks in the order of the Xbox 360 (XGAddress2DTiledX and Y). each: bytes of a block, wide: blocks in a row
fn place(n: usize, wide: usize, each: usize) -> (usize, usize) {
    let (rows, l) = (wide.div_ceil(32), each.trailing_zeros() as usize);
    let b = n << l;
    let t = ((b & !4095) >> 3) + ((b & 1792) >> 2) + (b & 63);
    let m = t >> (7 + l);
    let x = (((m % rows) << 2) + ((((t >> (5 + l)) & 2) + (b >> 6)) & 3)) << 3;
    let y = (((m / rows) << 2) + ((t >> (6 + l)) & 1) + ((b & 2048) >> 10)) << 3;
    (x + (((((t >> 1) & !15) + (t & 15)) & ((each << 3) - 1)) >> l), y + ((((t & (((each << 6) - 1) & !31)) + ((t & 15) << 1)) >> (3 + l)) & !1) + ((t & 16) >> 4))
}
fn xds(b: &[u8]) -> Res<Pic> {
    let mut r = Read { b, at: 32 };
    let (kind, size) = (r.be32()? & 63, r.be32()?);
    r.take(8)?;
    let packed = r.be32()? >> 11 & 1 == 1;
    let (w, h) = ((size & 0x1FFF) as usize + 1, (size >> 13 & 0x1FFF) as usize + 1);
    let (each, open): (usize, fn(&[u8], &mut [u8], usize)) = match kind { 18 | 51 => (8, bcdec_rs::bc1), 19 | 52 => (16, bcdec_rs::bc2), 20 | 53 => (16, bcdec_rs::bc3), k => return Err(format!("a picture of kind {k}")) };
    let data = b.get(52..).ok_or("the file ends too early")?;
    let (bw, bh) = (w.div_ceil(4), h.div_ceil(4));
    // small pictures stand 16 points further in, with their smaller versions before them
    let up = |n: usize| n.next_power_of_two().trailing_zeros();
    let (dx, dy) = if packed && up(w).min(up(h)) <= 4 { if up(w) > up(h) { (0, 4) } else { (4, 0) } } else { (0, 0) };
    let mut px = vec![[0u8; 4]; w * h];
    let (mut found, mut t) = (0, [0u8; 64]);
    for (n, block) in data.chunks_exact(each).enumerate().take(bw.next_multiple_of(32) * (bh + dy).next_multiple_of(32)) {
        let (x, y) = place(n, bw, each);
        let (Some(x), Some(y)) = (x.checked_sub(dx), y.checked_sub(dy)) else { continue };
        if x >= bw || y >= bh { continue; }
        let mut d = [0u8; 16];
        for i in 0..each { d[i] = block[i ^ 1]; }
        open(&d[..each], &mut t, 16);
        for j in 0..4.min(h - y * 4) { for i in 0..4.min(w - x * 4) { px[(y * 4 + j) * w + x * 4 + i] = t[(j * 4 + i) * 4..][..4].try_into().unwrap(); } }
        found += 1;
    }
    if found < bw * bh { return Err("a picture ends too early".into()); }
    Ok(Pic { w, h, px })
}

// ---------------------------------------------------------------- materials
/// The three pictures of a car: trims and badges, lamps, wheels
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
enum From { Body, Lamps, Wheel }
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
enum Look { Paint, Window, Clear, Red, Chrome, Tyre, Lamp, Badge, Rim, Dark, Trim }
/// The name of a material of Forza -> how it looks and which picture it takes. None: it is not drawn
fn look(name: &str, wheel: bool) -> Option<(Look, From)> {
    let n = name.to_lowercase();
    let starts = |l: &[&str]| l.iter().any(|x| n.starts_with(x));
    let has = |l: &[&str]| l.iter().any(|x| n.contains(x));
    if has(&["blur", "shadow"]) || starts(&["ghost"]) { return None; }
    if wheel { return Some(if starts(&["tire", "tyre", "tread", "sidewall"]) { (Look::Tyre, From::Wheel) } else if has(&["emblem"]) { (Look::Badge, From::Wheel) } else if has(&["inner", "black"]) { (Look::Dark, From::Wheel) } else { (Look::Rim, From::Wheel) }); }
    Some(if starts(&["body"]) || n.ends_with("paint") || ["cockpit_body", "lights_body"].contains(&&*n) { (Look::Paint, From::Body) }
        else if n == "red_glass" { (Look::Red, From::Body) } else if ["glass", "lights_glass"].contains(&&*n) { (Look::Clear, From::Lamps) }
        else if starts(&["black_glass"]) { (Look::Trim, From::Body) }
        else if starts(&["chrome"]) { (Look::Chrome, From::Body) } else if n == "lights_chrome" { (Look::Chrome, From::Lamps) }
        else if starts(&["lights_", "detail_glass", "drl", "tail", "head_", "headlight", "indicator", "fog", "reverse", "reflector", "textured_reflector", "xenon", "hid", "oldhead", "fullbeam", "white_brake", "brk", "brin", "lin", "rin", "sl"]) { (Look::Lamp, From::Lamps) }
        else if has(&["window"]) || n.ends_with("glass") || n == "glass_2" { (Look::Window, From::Body) }
        else if has(&["badge", "emblem"]) || n.ends_with("_alpha") { (Look::Badge, From::Body) }
        else if starts(&["tire", "tyre"]) { (Look::Tyre, From::Body) } else { (Look::Trim, From::Body) })
}
/// The kind of a lamp in the numbers of the game and its colour (docs/FORMAT.md)
fn lamp(name: &str, front: bool) -> u8 {
    let n = name.to_lowercase();
    let has = |l: &[&str]| l.iter().any(|x| n.contains(x));
    if has(&["indicator_left", "linorange", "lind"]) { 4 | 1 << 5 } else if has(&["indicator_right", "rinorange", "rind"]) { 5 | 1 << 5 } else if has(&["reverse"]) { 8 | 3 << 5 } else if !front && has(&["tail", "brk", "brake", "drlred", "red"]) { 24 } else { 0 }
}
/// How a part takes its colour: one colour of the picture, the picture itself, or neither, when it asks for a pattern that repeats and lies elsewhere in the game
#[derive(Clone, Copy, PartialEq, Debug)]
enum Skin { Flat([u8; 4]), Whole, None }
fn skin(uv: impl Iterator<Item = [f32; 2]>, pic: Option<&Pic>) -> Skin {
    let Some(p) = pic else { return Skin::None };
    let (mut lo, mut hi) = ([f32::MAX; 2], [f32::MIN; 2]);
    for q in uv { for k in 0..2 { lo[k] = lo[k].min(q[k]); hi[k] = hi[k].max(q[k]); } }
    if !(lo[0] >= -0.05 && lo[1] >= -0.05 && hi[0] <= 1.05 && hi[1] <= 1.05) { return Skin::None; }
    if (hi[0] - lo[0]) * (p.w as f32) < 4. && (hi[1] - lo[1]) * (p.h as f32) < 4. { Skin::Flat(p.at([0, 1].map(|k| ((lo[k] + hi[k]) / 2.).clamp(0., 0.9999)))) } else { Skin::Whole }
}
fn surface(l: Look, skin: Skin, inside: bool, name: &str) -> Surface {
    let (kind, colour, spec, power, reflect, f0) = match l {
        Look::Paint => (Kind::Paint, [1.; 3], 1., 1500., 0., 0.), Look::Window => (Kind::Glass, [0.02, 0.9, 0.35], 0., 1., 0., 0.), Look::Clear => (Kind::Glass, [0.05, 0.8, 0.12], 0., 1., 0., 0.),
        Look::Red => (Kind::Lights, [0.28, 0.006, 0.006], 0.8, 300., 0.6, 0.05), Look::Lamp => (Kind::Lights, [0.3; 3], 0.8, 300., 0.5, 0.05), Look::Chrome => (Kind::Chrome, [0.85, 0.86, 0.88], 1., 150., 1., 1.),
        Look::Tyre => (Kind::Tyre, [0.018; 3], 0.4, 12., 0., 0.), Look::Rim => (Kind::Gloss, [0.42, 0.42, 0.43], 0.6, 90., 0.35, 0.3), Look::Dark => (Kind::Gloss, [0.06, 0.06, 0.065], 0.2, 30., 0.2, 0.1),
        Look::Badge => (Kind::Decal, [0.3; 3], 0.2, 60., 0., 0.), Look::Trim => (Kind::Chassis, [0.022; 3], 0.06, 30., 0., 0.),
    };
    let own = matches!(l, Look::Lamp | Look::Rim | Look::Dark | Look::Trim);
    let colour = match skin { Skin::Flat(c) if own => [0, 1, 2].map(|k| linear(c[k] as f32 / 255.)), _ => colour };
    Surface { name: format!("Forza {name}"), kind, inside, picture: None, colour, spec, power, reflect, f0 }
}

// ---------------------------------------------------------------- the files of a car
type Files = HashMap<String, Vec<u8>>;
/// What a car needs out of its zip or its folder, names in small letters. wheel: the archive of the wheel
fn gather(path: &Path, car: &str, wheel: bool) -> Res<Files> {
    let wanted = |n: &str| { let n = n.rsplit('/').next().unwrap_or(n); if wheel { n == "wheel.xds" || n == format!("{car}.carbin") } else { n == format!("{car}.carbin") || n == "wheel.carbin" || n == "wheel.xds" || n == "maxdata.xml" || n == "lights.xds" || n.starts_with("nodamage") && n.ends_with(".xds") && !n.contains("_lod0") } };
    let mut l = Files::new();
    if path.is_dir() {
        let mut dirs = vec![(path.to_path_buf(), 0)];
        while let Some((d, deep)) = dirs.pop() { for e in fs::read_dir(&d).map_err(|e| format!("{}: {e}", d.display()))?.flatten() {
            let (p, n) = (e.path(), e.file_name().to_string_lossy().to_lowercase());
            if p.is_dir() { if deep < 2 { dirs.push((p, deep + 1)); } } else if wanted(&n) { l.insert(n, fs::read(&p).map_err(|e| format!("{}: {e}", p.display()))?); }
        } }
    } else {
        let b = fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let z = Zip::open(&b)?;
        for n in z.files.keys().filter(|n| wanted(n)) { l.insert(n.rsplit('/').next().unwrap_or(n).into(), z.get(n)?); }
    }
    Ok(l)
}
/// The name of the car a file or folder holds: that of its main .carbin
fn car(path: &Path) -> Option<String> {
    let names: Vec<String> = if path.is_dir() { fs::read_dir(path).ok()?.flatten().map(|e| e.file_name().to_string_lossy().to_lowercase()).collect() } else { let b = fs::read(path).ok().filter(|b| b.starts_with(b"PK"))?; Zip::open(&b).ok()?.files.into_keys().collect() };
    if names.iter().any(|n| n.ends_with(".modelbin")) { return None; }
    // the others are the same name with something behind it: _cockpit, _lod0, _rotorlf_lod0
    names.iter().filter_map(|n| n.rsplit('/').next()?.strip_suffix(".carbin")).filter(|n| *n != "wheel").min_by_key(|n| n.len()).map(String::from)
}
pub fn is(path: &Path) -> bool { car(path).is_some() }

/// Where the wheels stand by the file every car has with it: `<Misc FrontTrackOuter="1.7" ...>`
fn maxdata(t: &str) -> Option<db::Stand> {
    let t = &t[t.find("<Misc")?..];
    let get = |t: &str, n: &str| -> Option<f32> { let i = t.find(&format!(" {n}=\""))? + n.len() + 3; t[i..].split('"').next()?.trim().parse().ok().filter(|x: &f32| x.is_finite() && x.abs() < 20.) };
    let bottom = t.find("<BottomCenterWheelbasePos").map_or("", |i| &t[i..]);
    let ride = [get(t, "FrontStockRideHeight"), get(t, "RearStockRideHeight")];
    let ride: Vec<f32> = ride.into_iter().flatten().collect();
    let front = get(t, "FrontTrackOuter")?;
    Some(db::Stand { base: get(t, "Wheelbase")?, mid: -get(bottom, "z").unwrap_or(0.), track: [front, get(t, "RearTrackOuter").unwrap_or(front)], ground: ride.iter().sum::<f32>() / ride.len().max(1) as f32 - get(bottom, "y").unwrap_or(0.).min(0.) })
}

struct Build { car: Car, seen: BTreeMap<(Look, From, String, bool), usize>, pics: BTreeMap<(From, bool), u32> }
impl Build {
    /// One part. to: a point of the file and its direction -> ours
    fn add(&mut self, s: &Section, q: &Part, wheel: i8, pics: &BTreeMap<From, Pic>, to: &dyn Fn(P, P) -> (P, P)) -> Res<()> {
        let Some((l, from)) = look(&q.material, wheel >= 0) else { return Ok(()) };
        let dots = if q.lod == 0 { &s.near } else { &s.dots };
        if q.tris.iter().flatten().any(|&i| i as usize >= dots.len()) { return Err(format!("{}: a triangle without its points", s.name)); }
        let uv = |i: u32| { let d = &dots[i as usize]; [d.uv[0] * q.uv[1] + q.uv[0], d.uv[1] * q.uv[3] + q.uv[2]] };
        let mut k = skin(q.tris.iter().flatten().map(|&i| uv(i)), pics.get(&from));
        let n = s.name.to_lowercase();
        let inside = ["interior", "seat", "steering", "needle", "gauge", "cage"].iter().any(|x| n.starts_with(x));
        if l == Look::Badge && k == Skin::None { return Ok(()); } // without its picture it would be a plate
        if let (Look::Badge, Skin::Flat(c)) = (l, k) { if c[3] < 128 { return Ok(()); } k = Skin::Whole; }
        if matches!(l, Look::Paint | Look::Window | Look::Clear | Look::Chrome | Look::Tyre | Look::Red) { k = Skin::None; }
        let key = (l, from, match k { Skin::Whole => "picture".into(), Skin::Flat(c) => format!("{c:?}"), Skin::None => String::new() }, inside);
        let at = match self.seen.get(&key) { Some(&i) => i, None => {
            let mut f = surface(l, k, inside, &q.material);
            if k == Skin::Whole { let alpha = l == Look::Badge; let next = self.car.pictures.len() as u32; let p = &pics[&from]; let i = *self.pics.entry((from, alpha)).or_insert(next); if i == next { self.car.pictures.push(p.clone().within(1024).dds(alpha)); } f.picture = Some(i); }
            self.car.surfaces.push(f); self.seen.insert(key, self.car.surfaces.len() - 1); self.car.surfaces.len() - 1
        } };
        // which way round the corners run is not written anywhere: the directions of the points tell
        let whole: f32 = q.tris.iter().map(|t| { let [a, b, c] = t.map(|i| &dots[i as usize]); let f = face(a.p, b.p, c.p); let n = plus(plus(a.n, b.n, 1.), c.n, 1.); let l = along(f, f).sqrt(); if l > 1e-9 { along(f, n) } else { 0. } }).sum();
        let (mut p, mut new) = (Pile { surface: at as u32, wheel, dots: vec![], index: vec![] }, HashMap::new());
        for t in &q.tris {
            let mid = t.iter().map(|&i| to(dots[i as usize].p, [0., 1., 0.]).0[2]).sum::<f32>() / 3.;
            let lamp = if l == Look::Lamp || l == Look::Red { lamp(&q.material, mid > 0.) } else { 0 };
            for i in if whole >= 0. { *t } else { [t[0], t[2], t[1]] } {
                let j = *new.entry((i, lamp)).or_insert_with(|| { let d = &dots[i as usize]; let (at, n) = to(d.p, d.n); p.dots.push(Dot { p: at, n, uv: if k == Skin::Whole { uv(i) } else { [0.; 2] }, light: d.light, lamp }); p.dots.len() as u32 - 1 });
                p.index.push(j);
            }
        }
        if !p.index.is_empty() { self.car.piles.push(p); }
        Ok(())
    }
}
/// The finest shape there is, without lod 0: that one has points and pictures of its own, and its files are not known well enough
fn best(l: &[&Section]) -> Option<i32> { let all = || l.iter().flat_map(|s| &s.parts).filter(|p| !p.tris.is_empty()).map(|p| p.lod); all().filter(|n| *n > 0).min().or(all().min()) }

pub fn read(path: &Path, ask: &Ask) -> Res<Done> {
    let name = car(path).ok_or("no .carbin in it")?;
    let files = gather(path, &name, false)?;
    let mut left = vec!["paints of the maker (it is not known where these games keep them)".to_string(), "brakes".into()];
    // the wheel: media/cars/X.zip -> media/wheels/X.zip, or a folder of that name
    let beside = path.parent().and_then(|p| if p.as_os_str().is_empty() { Some(Path::new("..")) } else { p.parent() }).and_then(|media| {
        let find = |d: &Path, n: &str| fs::read_dir(d).ok()?.flatten().find(|e| e.file_name().to_string_lossy().eq_ignore_ascii_case(n)).map(|e| e.path());
        let w = find(media, "wheels")?; find(&w, &format!("{name}.zip")).or_else(|| find(&w, &name))
    });
    let round = match &beside { Some(p) => gather(p, &name, true).unwrap_or_else(|e| { left.push(format!("the archive of the wheel: {e}")); Files::new() }), None => Files::new() };
    let (all, whole, game) = carbin(&files[&format!("{name}.carbin")]).map_err(|e| format!("{name}.carbin: {e}"))?;
    if !whole { left.push(format!("parts behind the {}th: the .carbin could not be read to its end", all.len())); }
    let mut pics = BTreeMap::new();
    let plain = files.keys().filter(|n| n.starts_with("nodamage")).min_by_key(|n| (n.as_str() != "nodamage.xds", n.to_string())).cloned();
    for (from, file, b) in [(From::Body, "nodamage.xds", plain.and_then(|n| files.get(&n))), (From::Lamps, "lights.xds", files.get("lights.xds")), (From::Wheel, "wheel.xds", files.get("wheel.xds").or(round.get("wheel.xds")))] {
        match b.ok_or("is not there".to_string()).and_then(|b| xds(b)) { Ok(p) => { pics.insert(from, p); } Err(e) => left.push(format!("the picture {file}: {e}")) }
    }
    // the wheel has a part of its own; the two Minis have two to choose from; five cars have it only in the archive of the wheel
    let keep = stock(&all.iter().map(|s| s.name.clone()).collect::<Vec<_>>());
    let tyre = |l: &[&Section]| l.iter().flat_map(|s| &s.parts).any(|p| p.lod > 0 && ["tire", "tyre"].iter().any(|t| p.material.to_lowercase().starts_with(t)));
    let mut wheel: Vec<&Section> = all.iter().filter(|s| s.name == "wheel").collect();
    if wheel.is_empty() { wheel = all.iter().zip(&keep).filter(|(s, k)| **k && s.name.len() == 6 && s.name.starts_with("wheel")).map(|x| x.0).collect(); }
    let taken: Vec<&str> = wheel.iter().map(|s| s.name.as_str()).chain(["wheel"]).collect();
    let body: Vec<&Section> = all.iter().zip(&keep).filter(|(s, k)| **k && !taken.contains(&s.name.as_str())).map(|x| x.0).collect();
    let other = files.get("wheel.carbin").or(round.get(&format!("{name}.carbin"))).and_then(|b| carbin(b).ok());
    if !tyre(&wheel) { if let Some((l, ..)) = &other { let l: Vec<&Section> = l.iter().filter(|s| s.name == "wheel").collect(); if !l.is_empty() && (wheel.is_empty() || tyre(&l)) { wheel = l; } } }
    let round = best(&wheel).ok_or("no wheel was found, neither in the car nor in the archive of the wheel (media/wheels)")?;
    // some wheels have a tyre only in other shapes than the finest
    let round = wheel.iter().flat_map(|s| &s.parts).filter(|p| p.lod >= round && p.material.to_lowercase().starts_with("t") && look(&p.material, true).is_some_and(|l| l.0 == Look::Tyre)).map(|p| p.lod).min().unwrap_or(round);
    let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
    let tyres = tyre(&wheel);
    for s in &wheel { for q in s.parts.iter().filter(|q| q.lod == round && (!tyres || look(&q.material, true).is_some_and(|l| l.0 == Look::Tyre))) { for &i in q.tris.iter().flatten() { let d = if q.lod == 0 { &s.near } else { &s.dots }; if let Some(d) = d.get(i as usize) { for k in 0..3 { lo[k] = lo[k].min(d.p[k]); hi[k] = hi[k].max(d.p[k]); } } } } }
    let (r, w, mid) = ((hi[1] - lo[1]) / 2., hi[0] - lo[0], [0, 1, 2].map(|k| (lo[k] + hi[k]) / 2.));
    if !(0.1..1.5).contains(&r) || !(0.03..1.).contains(&w) { return Err("the wheel has a size without sense".into()); }
    let base = db::near(path);
    let sizes = match &ask.tyres { Some(s) => Some(crate::forza::sizes(s)?), None => base.as_ref().and_then(|d| db::tyres(d, &name)) };
    if sizes.is_none() { left.push("sizes of the tyres (taken from the shape of the wheel, the same in front and behind)".into()); }
    let own = files.get("maxdata.xml").and_then(|b| maxdata(&String::from_utf8_lossy(b)));
    let from_base = base.as_ref().and_then(|d| db::stand(d, &name));
    // the database knows the wheelbase better, the file of the car its track (measured by driversf-forza on 573 cars)
    let stand = match (own, from_base) { (Some(o), Some(d)) => db::Stand { base: d.base, mid: d.mid, ..o }, (Some(o), None) => db::Stand { mid: o.mid + mid[2], ..o }, (None, Some(d)) => d, _ => return Err("where the wheels stand is not known: neither Physics/MAXData.xml in the car nor media/db/gamedb.slt of the game was found".into()) };
    let mut b = Build { car: Car { name: ask.name.clone().unwrap_or_else(|| name.to_uppercase().replace('_', " ")), from: game.into(), ..Default::default() }, seen: BTreeMap::new(), pics: BTreeMap::new() };
    let lod = best(&body).ok_or("no shape of a body was found")?;
    for s in &body {
        for q in s.parts.iter().filter(|q| q.lod == lod) { b.add(s, q, -1, &pics, &|p, n| ([-p[0], p[1], -p[2]], [-n[0], n[1], -n[2]]))?; }
        if s.name.to_lowercase().contains("exhaust") { if let Some(d) = s.dots.iter().max_by(|a, b| a.p[2].total_cmp(&b.p[2])) { b.car.pipes.push([-d.p[0], d.p[1], -d.p[2]]); } }
    }
    for i in 0..4 {
        let (left, rear) = (i % 2 == 0, i / 2);
        let (wide, high) = sizes.map_or((w, r), |s| (s[rear][0], s[rear][2] * 0.0127 + s[rear][1]));
        let side = if left { 1. } else { -1. };
        let hub = [side * (stand.track[rear] - wide) / 2., high - stand.ground, -stand.mid + if rear == 0 { stand.base } else { -stand.base } / 2.];
        b.car.wheels.push((hub, high));
        // the face of the rim is at -x of the file, the left side: turned like the car for the left, once more for the right
        let (sx, sy) = (wide / w, high / r);
        for s in &wheel { for q in s.parts.iter().filter(|q| q.lod == round) { b.add(s, q, i as i8, &pics, &|p, n| ([hub[0] - side * (p[0] - mid[0]) * sx, hub[1] + (p[1] - mid[1]) * sy, hub[2] - side * (p[2] - mid[2]) * sy], unit([-side * n[0] / sx, n[1] / sy, -side * n[2] / sy])))?; } }
    }
    b.car.squeeze();
    b.car.throw_shadow(0.07);
    left.sort();
    Ok(Done { car: b.car, left, specs: base.as_ref().and_then(|d| crate::specs::forza(d, &name)) })
}

#[cfg(test)]
mod tests {
    use super::*;
    // there is no car of these games in the repository, so the tests write files the way the description says
    fn n(o: &mut Vec<u8>, l: &[u32]) { for x in l { o.extend(x.to_be_bytes()); } }
    fn f(o: &mut Vec<u8>, l: &[f32]) { for x in l { o.extend(x.to_be_bytes()); } }
    /// A box: 8 corners, 12 triangles. fm4: the way of Motorsport 4
    fn cube(name: &str, material: &str, lo: P, hi: P, fm4: bool) -> Vec<u8> {
        let mut o = vec![]; n(&mut o, &[5]); f(&mut o, &[0.; 3]); f(&mut o, &lo); f(&mut o, &hi); o.extend([0; 28]); n(&mut o, &[0, 0, 0, 0, 0, 0]); o.push(name.len() as u8); o.extend(name.bytes());
        let size = if fm4 { 32 } else { 28 }; n(&mut o, &[if fm4 { 2 } else { 3 }, 8, size]); if !fm4 { n(&mut o, &[0]); }
        for i in 0..8u32 {
            for k in 0..3 { o.extend((if i >> k & 1 == 1 { 32767i16 } else { -32767 }).to_be_bytes()); } o.extend(32767i16.to_be_bytes()); for k in [0, 1, 0, 0] { o.extend((if i >> k & 1 == 1 { 65535u16 } else { 0 }).to_be_bytes()); }
            // the turn that takes +x to the way out of the corner
            let d = unit([0, 1, 2].map(|k| if i >> k & 1 == 1 { 1. } else { -1. })); let q = [0., -d[2], d[1], 1. + d[0]]; let l = q.iter().map(|x: &f32| x * x).sum::<f32>().sqrt(); for x in q { o.extend(((x / l * 32767.) as i16).to_be_bytes()); } o.extend([50; 4]); if fm4 { o.extend([0; 4]); }
        }
        n(&mut o, &[0, 1]); o.extend([0; 5]); f(&mut o, &[0., 1., 0., 1., 0., 1., 0., 1.]); o.extend([0; 36]); n(&mut o, &[material.len() as u32]); o.extend(material.bytes()); n(&mut o, &[1, 4]); f(&mut o, &[0.; 14]); if fm4 { n(&mut o, &[3]) } else { n(&mut o, &[4, 0]) }
        let t = [0u16, 2, 1, 1, 2, 3, 4, 5, 6, 5, 7, 6, 0, 1, 4, 1, 5, 4, 2, 6, 3, 3, 6, 7, 0, 4, 2, 2, 4, 6, 1, 3, 5, 3, 7, 5]; n(&mut o, &[36, 2]); for x in t { o.extend(x.to_be_bytes()); } n(&mut o, &[0, 0, 0, 0]);
        if fm4 { o.extend([0; 9]); n(&mut o, &[8, 4]); o.extend([0; 32]); n(&mut o, &[0, 0, 0]); } else { o.extend([0; 7]); o.extend([1, 1]); n(&mut o, &[3, 8, 4, 1]); o.extend([0; 32]); n(&mut o, &[0, 3, 0, 0, 1]); }
        o
    }
    fn whole(l: &[Vec<u8>], kind: u32) -> Vec<u8> { let mut o = vec![]; n(&mut o, &[kind]); o.extend([0; 0xFC]); n(&mut o, &[l.len() as u32]); for s in l { o.extend(s); } n(&mut o, &[1, 0, 1, 0, 1, 0]); o }
    fn small(fm4: bool) -> Vec<u8> { whole(&[cube("body", "body", [-0.8, 0., -2.], [0.8, 1., 2.], fm4), cube("bumperFa", "misc", [-0.8, 0., -2.2], [0.8, 0.4, -2.], fm4), cube("bumperFb", "misc", [-9., 0., -9.], [9., 9., 9.], fm4), cube("taillight", "tail_light", [-0.7, 0.5, 2.], [0.7, 0.7, 2.1], fm4), cube("wheel", "tire", [-0.1, -0.3, -0.3], [0.1, 0.3, 0.3], fm4)], if fm4 { 2 } else { 5 }) }
    const DATA: &str = r#"<Data><Misc Wheelbase="2.6" FrontTrackOuter="1.7" RearTrackOuter="1.8" FrontStockRideHeight="0.14" RearStockRideHeight="0.16"><BottomCenterWheelbasePos x="0" y="0" z="0.1"/></Misc></Data>"#;

    #[test]
    fn a_car_of_both_games() {
        for fm4 in [false, true] {
            let (l, all, game) = carbin(&small(fm4)).unwrap(); assert!(all); assert_eq!(l.len(), 5); assert_eq!(game, if fm4 { "Forza Motorsport 4" } else { "Forza Horizon" });
            let d = std::env::temp_dir().join(format!("uni-redsf-360-{}-{fm4}", std::process::id())); let c = d.join("cars/TST_One_01"); fs::create_dir_all(c.join("Physics")).unwrap();
            fs::write(c.join("TST_One_01.carbin"), small(fm4)).unwrap(); fs::write(c.join("TST_One_01_cockpit.carbin"), b"").unwrap(); fs::write(c.join("Physics/MAXData.xml"), DATA).unwrap();
            assert!(is(&c)); let r = read(&c, &Ask::default()).unwrap(); fs::remove_dir_all(d).unwrap();
            let c = Car::read(&r.car.bytes()).unwrap(); assert_eq!(c.triangles(), 12 * 7, "the second bumper is an upgrade");
            // front at +z, left at +x, the ground 15 cm below the car
            let w: Vec<[f32; 3]> = c.wheels.iter().map(|w| w.0).collect(); let near = |a: [f32; 3], b: [f32; 3]| (0..3).all(|k| (a[k] - b[k]).abs() < 1e-3);
            assert!(near(w[0], [0.75, 0.15, 1.4]) && near(w[1], [-0.75, 0.15, 1.4]) && near(w[2], [0.8, 0.15, -1.2]) && near(w[3], [-0.8, 0.15, -1.2]), "{w:?}");
            let place = |k: Kind| c.piles.iter().filter(|p| c.surfaces[p.surface as usize].kind == k && p.wheel < 0).flat_map(|p| &p.dots).copied().collect::<Vec<_>>();
            assert!(place(Kind::Chassis).iter().all(|d| d.p[2] >= 1.99)); let t = place(Kind::Lights); assert!(!t.is_empty() && t.iter().all(|d| d.p[2] <= -1.99 && d.lamp == 24));
            for p in &c.piles { for t in p.index.chunks(3) { let [a, b, c] = [0, 1, 2].map(|k| p.dots[t[k] as usize]); assert!(along(face(a.p, b.p, c.p), plus(plus(a.n, b.n, 1.), c.n, 1.)) > 0.); } }
        }
    }
    #[test]
    fn damaged_files_give_a_message() { for fm4 in [false, true] { let b = small(fm4); for i in (0..b.len()).step_by(7) { let _ = carbin(&b[..i]); let mut c = b.clone(); c[i] ^= 0xFF; let _ = carbin(&c); } } }
    #[test]
    fn strips() { assert_eq!(triangles(6, &[0, 1, 2, 3, 0xFFFF, 4, 5, 6], true).unwrap(), [[0, 1, 2], [2, 1, 3], [4, 5, 6]]); assert_eq!(triangles(6, &[0, 1, 2, 0xFFFFFF, 70000, 70001, 0xFFFF], false).unwrap().len(), 2); assert!(triangles(5, &[], true).is_err()); }
    #[test]
    fn only_what_the_car_has_from_the_factory() { let l = ["hooda", "hoodb", "hoodrace", "headlightLup", "headlightLdown", "door", "skirtb", "glassf"].map(String::from); assert_eq!(stock(&l), [true, false, false, false, true, true, false, true]); }
    #[test]
    fn every_block_has_its_own_place() { for each in [8, 16] { for wide in [32, 64, 128] { let l: BTreeSet<(usize, usize)> = (0..wide * 64).map(|n| place(n, wide, each)).collect(); assert_eq!(l.len(), wide * 64); assert!(l.iter().all(|p| p.0 < wide && p.1 < 64), "{each} {wide}"); } } }
    #[test]
    fn a_picture() {
        // 64x64, DXT1: every block one colour that says where it is
        let mut b = vec![0u8; 52]; b[32..36].copy_from_slice(&18u32.to_be_bytes()); b[36..40].copy_from_slice(&(63u32 << 13 | 63).to_be_bytes());
        for n in 0..32 * 32 { let (x, y) = place(n, 16, 8); let c = ((x as u16 & 31) << 11 | (y as u16 & 31)).to_be_bytes(); b.extend([c[0], c[1], c[0], c[1], 0, 0, 0, 0]); }
        let p = xds(&b).unwrap(); assert_eq!((p.w, p.h), (64, 64)); for y in 0..64 { for x in 0..64 { let c = p.px[y * 64 + x]; assert!((c[0] as usize * 31 + 127) / 255 == x / 4 && (c[2] as usize * 31 + 127) / 255 == y / 4, "{x} {y} {c:?}"); } }
        assert!(xds(&b[..900]).is_err() && xds(b"").is_err());
    }
    #[test]
    fn materials() { let l = |n| look(n, false).map(|l| l.0); assert_eq!((l("body_2"), l("frontwindow"), l("glass"), l("tail_light"), l("badge2"), l("blur_rim"), l("weatherstrip"), l("chrome_bump")), (Some(Look::Paint), Some(Look::Window), Some(Look::Clear), Some(Look::Lamp), Some(Look::Badge), None, Some(Look::Trim), Some(Look::Chrome))); assert_eq!(look("inner_rim", true).unwrap().0, Look::Dark); assert_eq!((lamp("indicator_left", true), lamp("tail_light", false), lamp("head_light", true)), (36, 24, 0)); }
    /// A whole car, when there is one here: REDSF_FORZA360_CAR=media/cars/car.zip
    #[test]
    fn a_real_car() { let Some(f) = std::env::var_os("REDSF_FORZA360_CAR") else { return }; let d = read(Path::new(&f), &Ask::default()).unwrap(); let c = Car::read(&d.car.bytes()).unwrap(); println!("{} triangles, left out: {:?}", c.triangles(), d.left); assert!(c.triangles() > 2000 && c.surfaces.len() <= MOST); }
}
