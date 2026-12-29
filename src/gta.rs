//! Grand Theft Auto V: cars of mods as they lie on the disk or in `stream/` of a FiveM resource: `NAME.yft` (shapes), `NAME_hi.yft` (finer ones), `NAME.ytd` (pictures), `handling.meta`.
//! Also out of the open `.rpf` archives of mods and out of a zip. The game's own archives have a lock on them and stay closed.
//! How the files are laid out: rage-formats by VIRUXE (Unlicense) and Torqsmith by Justyyin (MIT), both read as documentation, nothing copied. Checked on the cars of two mods, each of them for Legacy and Enhanced (docs/gta-5.md).
//! Axes of the game: +x right, +y front, +z up.
use crate::{car::*, dae, math::*, pic::Pic, read::Big, specs::{Drive, Specs}, Ask, Done, Res};
use std::{collections::{BTreeMap, HashMap}, fs, io::Read as _, path::{Path, PathBuf}, rc::Rc};

/// The number the game knows a name by
fn hash(s: &str) -> u32 {
    let mut h = 0u32;
    for b in s.bytes() { h = h.wrapping_add(b.to_ascii_lowercase() as u32); h = h.wrapping_add(h << 10); h ^= h >> 6; }
    h = h.wrapping_add(h << 3); h ^= h >> 11; h.wrapping_add(h << 15)
}
const SHADERS: [&str; 50] = ["badges", "basic", "blurredrotor", "blurredrotor_emissive", "cloth", "cloth2", "cutout", "dash_emissive", "dash_emissive_opaque", "decal", "decal2", "detail", "detail2", "generic", "interior", "interior2", "licenseplate", "lightsemissive", "lightsemissive_siren", "mesh", "mesh2_enveff", "mesh_enveff",
    "paint1", "paint1_enveff", "paint2", "paint2_enveff", "paint3", "paint3_enveff", "paint3_lvr", "paint4", "paint4_emissive", "paint4_enveff", "paint5_enveff", "paint6", "paint6_enveff", "paint7", "paint7_enveff", "paint8", "paint9", "shuts", "tire", "tire_emissive", "track", "track2", "track_ammo", "track_emissive", "track_siren", "vehglass", "vehglass_crack", "vehglass_inner"];

// ---------------------------------------------------------------- the container
/// Two pieces of memory as the game wants them; places in them are written as 0x5....... and 0x6.......
struct Memory { kind: u32, main: Vec<u8>, more: Vec<u8> }
const ROOT: u64 = 0x5000_0000;
fn size(f: u32) -> usize {
    let part = |at: u32, bits: u32, k: u32| ((f >> at & ((1 << bits) - 1)) as usize) << k;
    (0x200 << (f & 15)) * (part(27, 1, 0) + part(26, 1, 1) + part(25, 1, 2) + part(24, 1, 3) + part(17, 7, 4) + part(11, 6, 5) + part(7, 4, 6) + part(5, 2, 7) + part(4, 1, 8))
}
impl Memory {
    /// Laid out as GTA V Enhanced wants it
    fn new(&self) -> bool { matches!(self.kind, 171 | 5) }
    fn open(b: &[u8]) -> Res<Memory> {
        if b.starts_with(b"FXAP") { return Err("its author has locked it (FiveM's Asset Escrow), so it is not read".into()); }
        if !b.starts_with(b"RSC7") || b.len() < 16 { return Err("not a file of GTA V as mods have them (no RSC7 at its beginning)".into()); }
        let n = |i: usize| u32::from_le_bytes(b[i..i + 4].try_into().unwrap());
        let (one, two) = (size(n(8)), size(n(12)));
        if one.saturating_add(two) > 1 << 30 { return Err("a size without sense".into()); }
        let mut all = vec![];
        // most are packed; the few that are not are taken as they are
        if flate2::read::DeflateDecoder::new(&b[16..]).take((one + two) as u64).read_to_end(&mut all).is_err() && all.is_empty() { all = b[16..].to_vec(); }
        if all.len() < one { return Err("the file ends too early".into()); }
        let more = all.split_off(one);
        Ok(Memory { kind: n(4), main: all, more })
    }
    fn at(&self, p: u64, n: usize) -> Res<&[u8]> {
        let from = match p >> 28 { 5 => &self.main, 6 => &self.more, _ => return Err("it points to nowhere".into()) };
        let i = (p & 0xFFF_FFFF) as usize;
        from.get(i..i.saturating_add(n)).ok_or_else(|| "it points behind its end".into())
    }
    fn u8(&self, p: u64) -> Res<u8> { Ok(self.at(p, 1)?[0]) }
    fn u16(&self, p: u64) -> Res<u16> { Ok(u16::from_le_bytes(self.at(p, 2)?.try_into().unwrap())) }
    fn u32(&self, p: u64) -> Res<u32> { Ok(u32::from_le_bytes(self.at(p, 4)?.try_into().unwrap())) }
    fn to(&self, p: u64) -> Res<u64> { Ok(u64::from_le_bytes(self.at(p, 8)?.try_into().unwrap())) }
    fn floats<const N: usize>(&self, p: u64) -> Res<[f32; N]> { let b = self.at(p, N * 4)?; Ok(std::array::from_fn(|i| f32::from_le_bytes(b[i * 4..i * 4 + 4].try_into().unwrap()))) }
    fn text(&self, p: u64) -> Res<String> { let mut s = vec![]; for i in 0..260 { match self.u8(p + i)? { 0 => break, c => s.push(c) } } Ok(String::from_utf8_lossy(&s).to_lowercase()) }
    /// A list of places: where it lies, then how many
    fn list(&self, p: u64) -> Res<Vec<u64>> { let (a, n) = (self.to(p)?, self.u16(p + 8)? as u64); if a == 0 { return Ok(vec![]); } (0..n).map(|i| self.to(a + i * 8)).filter(|x| !matches!(x, Ok(0))).collect() }
}

// ---------------------------------------------------------------- pictures
fn pictures(m: &Memory, dict: u64, to: &mut HashMap<String, Pic>, left: &mut Vec<String>) -> Res<()> {
    for t in m.list(dict + 0x30)? {
        let name = m.text(m.to(t + 0x28)?)?;
        if name.is_empty() || to.contains_key(&name) { continue; }
        match picture(m, t, &name) { Ok(p) => { to.insert(name, p.within(2048)); } Err(e) => left.push(format!("picture {name}: {e}")) }
    }
    Ok(())
}
fn picture(m: &Memory, t: u64, name: &str) -> Res<Pic> {
    if m.new() {
        let (w, h, kind) = (m.u16(t + 0x18)? as u32, m.u16(t + 0x1A)? as u32, m.u8(t + 0x1F)? as u32);
        let blocks = w.div_ceil(4) as usize * h.div_ceil(4) as usize;
        let n = match kind { 71 | 72 | 80 => blocks * 8, 74 | 75 | 77 | 78 | 83 | 98 | 99 => blocks * 16, 28 | 29 | 87 | 91 => (w * h * 4) as usize, 61 | 65 => (w * h) as usize, _ => return Err(format!("a kind that is not known ({kind})")) };
        let mut o = vec![0u8; 128];
        o[..4].copy_from_slice(b"DDS ");
        let mut set = |at: usize, v: u32| o[at..at + 4].copy_from_slice(&v.to_le_bytes());
        for (at, v) in [(4, 124), (12, h), (16, w), (28, 1), (76, 32)] { set(at, v); }
        if kind == 61 || kind == 65 { for (at, v) in [(80, 0x40), (88, 8), (92, 0xFF)] { set(at, v); } } else { set(80, 4); set(84, u32::from_le_bytes(*b"DX10")); o.extend([kind, 3, 0, 1, 0].iter().flat_map(|x| x.to_le_bytes())); }
        o.extend(m.at(m.to(t + 0x38)?, n)?);
        return Pic::read(&o, name);
    }
    let (w, h, row, kind, data) = (m.u16(t + 0x50)? as u32, m.u16(t + 0x52)? as u32, m.u16(t + 0x56)? as usize, m.u32(t + 0x58)?, m.to(t + 0x70)?);
    let mut o = vec![0u8; 128];
    o[..4].copy_from_slice(b"DDS ");
    let mut set = |at: usize, v: u32| o[at..at + 4].copy_from_slice(&v.to_le_bytes());
    for (at, v) in [(4, 124), (12, h), (16, w), (28, 1), (76, 32)] { set(at, v); }
    let mut plain = |bits: u32, l: [u32; 4]| { set(80, 0x41); set(88, bits); for i in 0..4 { set(92 + i * 4, l[i]); } };
    match kind {
        21 => plain(32, [0xFF0000, 0xFF00, 0xFF, 0xFF000000]), 22 => plain(32, [0xFF0000, 0xFF00, 0xFF, 0]), 25 => plain(16, [0x7C00, 0x3E0, 0x1F, 0x8000]), 32 => plain(32, [0xFF, 0xFF00, 0xFF0000, 0xFF000000]), 28 | 50 => plain(8, [0xFF, 0, 0, 0]),
        0x20374342 => { set(80, 4); set(84, u32::from_le_bytes(*b"DX10")); o.extend([98u32, 3, 0, 1, 0].iter().flat_map(|x| x.to_le_bytes())); }
        _ => { set(80, 4); set(84, kind); }
    }
    o.extend(m.at(data, row * h as usize)?);
    Pic::read(&o, name)
}

// ---------------------------------------------------------------- shapes
#[derive(Clone, Default)]
struct Stuff { shader: String, picture: Option<String>, colour: Option<P>, /* the colour of the car it takes: 1 the first, 2 the second ... */ slot: Option<u8> }
struct Bone { name: String, tag: u16, at: Turn }
struct Shape { stuff: usize, bone: usize, dots: Vec<Dot>, index: Vec<u32> }
#[derive(Default)]
struct Drawn { stuff: Vec<Stuff>, bones: Vec<Bone>, shapes: Vec<Shape> }

fn turn(q: [f32; 4], p: P, s: P) -> Turn {
    let l = q.iter().map(|x| x * x).sum::<f32>().sqrt();
    let [x, y, z, w] = if l > 1e-6 { q.map(|v| v / l) } else { [0., 0., 0., 1.] };
    let r = [[1. - 2. * (y * y + z * z), 2. * (x * y + z * w), 2. * (x * z - y * w)], [2. * (x * y - z * w), 1. - 2. * (x * x + z * z), 2. * (y * z + x * w)], [2. * (x * z + y * w), 2. * (y * z - x * w), 1. - 2. * (x * x + y * y)]];
    std::array::from_fn(|i| match (i / 4, i % 4) { (3, 3) => 1., (3, k) => p[k], (_, 3) => 0., (j, k) => r[j][k] * s[j] })
}
fn stuff(m: &Memory, group: u64) -> Res<Vec<Stuff>> {
    let mut o = vec![];
    let paint = |q: &mut Stuff, c: P| if c[0] == 2. && c[1] == c[2] && (1. ..8.).contains(&c[1]) { q.slot = Some(c[1] as u8); } else if c.iter().all(|x| (0. ..=1.).contains(x)) { q.colour = Some(c); };
    if m.new() {
        for s in m.list(group + 0x10)? {
            let (name, numbers, pics, about) = (m.u32(s)?, m.to(s + 8)?, m.to(s + 0x10)?, m.to(s + 0x20)?);
            let mut q = Stuff { shader: SHADERS.iter().find(|n| name == hash(&format!("vehicle_{n}"))).map_or(String::new(), |n| n.to_string()), ..Default::default() };
            for i in 0..m.u8(about + 4)? as u64 {
                let (name, v) = (m.u32(about + 8 + i * 8)?, m.u32(about + 12 + i * 8)? as u64);
                let (kind, i, at) = (v & 3, v >> 2 & 63, v >> 8 & 0xFFF);
                if kind == 0 && name == hash("DiffuseTex") { let t = m.to(pics + i * 8)?; if t != 0 { let t = m.to(t + 0x28)?; if t != 0 { q.picture = Some(m.text(t)?).filter(|t| !t.is_empty()); } } }
                if kind == 3 && name == hash("diffusecolor") { paint(&mut q, m.floats(m.to(numbers + i * 8)? + at)?); }
            }
            o.push(q);
        }
        return Ok(o);
    }
    for s in m.list(group + 0x10)? {
        let (list, n) = (m.to(s)?, m.u8(s + 0x10)? as u64);
        let (a, b) = (m.u32(s + 8)?, m.u32(s + 0x18)?);
        let mut q = Stuff { shader: SHADERS.iter().find(|n| { let n = format!("vehicle_{n}"); a == hash(&n) || b == hash(&format!("{n}.sps")) }).map_or(String::new(), |n| n.to_string()), ..Default::default() };
        // first the list, then the numbers in it, then the names of both
        let mut names = list + n * 16;
        for i in 0..n { names += m.u8(list + i * 16)? as u64 * 16; }
        for i in 0..n {
            let (kind, at, name) = (m.u8(list + i * 16)?, m.to(list + i * 16 + 8)?, m.u32(names + i * 4)?);
            if at == 0 { continue; }
            if kind == 0 && name == hash("DiffuseSampler") { let t = m.to(at + 0x28)?; if t != 0 { q.picture = Some(m.text(t)?).filter(|t| !t.is_empty()); } }
            if kind > 0 && name == hash("matDiffuseColor") { paint(&mut q, m.floats(at)?); }
        }
        o.push(q);
    }
    Ok(o)
}
fn bones(m: &Memory, at: u64) -> Res<Vec<Bone>> {
    let (l, n) = (m.to(at + 0x20)?, m.u16(at + 0x5E)? as u64);
    let mut o: Vec<Bone> = vec![];
    for b in (0..n).map(|i| l + i * 0x50) {
        let own = turn(m.floats(b)?, m.floats(b + 0x10)?, m.floats(b + 0x20)?);
        let over = m.u16(b + 0x32)? as usize;
        o.push(Bone { name: m.text(m.to(b + 0x38)?)?, tag: m.u16(b + 0x44)?, at: o.get(over).map_or(own, |p| then(&own, &p.at)) });
    }
    Ok(o)
}
/// How long each kind of number of a corner is
const LONG: [usize; 11] = [0, 4, 4, 8, 0, 8, 12, 16, 4, 4, 4];
fn shape(m: &Memory, g: u64, stuff: usize, bone: usize, place: &Turn) -> Res<Shape> {
    let (v, i) = (m.to(g + 0x18)?, m.to(g + 0x38)?);
    let (step, n, data) = if m.new() { (m.u16(v + 12)? as usize, m.u32(v + 8)? as usize, m.to(v + 0x18)?) } else { (m.u16(v + 8)? as usize, m.u32(v + 0x18)? as usize, match m.to(v + 0x10)? { 0 => m.to(v + 0x20)?, d => d }) };
    let b = m.at(data, step.saturating_mul(n))?;
    let (mut at, mut where_) = (0, [None; 16]);
    if m.new() {
        // 52 kinds of numbers: where each stands, how far to the next, and what it is
        let how = m.to(v + 0x38)?;
        for (k, slot) in [(0, 0), (3, 4), (6, 28)] {
            let t = match m.u8(how + 260 + slot)? { 0 => continue, 2 => 7, 6 => 6, 10 => 3, 16 => 5, 34 => 1, 31 => 10, _ => return Err("corners of a kind that is not known".into()) };
            let from = m.u32(how + slot * 4)? as usize;
            where_[k] = Some((from, t));
            at = at.max(from + LONG[t]);
        }
    }
    let (has, kinds) = if m.new() { (0, 0) } else { let how = m.to(v + 0x30)?; (m.u32(how)?, m.to(how + 8)?) };
    for k in 0..16 { if has >> k & 1 == 1 { let t = (kinds >> (k * 4) & 15) as usize; where_[k] = Some((at, t)); at += LONG.get(t).ok_or("corners of a kind that is not known")?; } }
    if at > step || step == 0 { return Err("corners that do not fit".into()); }
    let get = |c: &[u8], k: usize| -> Option<[f32; 4]> {
        let (at, t) = where_[k]?;
        let f = |i: usize| f32::from_le_bytes(c[at + i * 4..at + i * 4 + 4].try_into().unwrap());
        let h = |i: usize| crate::read::from_half(u16::from_le_bytes([c[at + i * 2], c[at + i * 2 + 1]]));
        Some(match t { 1 => [h(0), h(1), 0., 0.], 3 => [h(0), h(1), h(2), h(3)], 5 => [f(0), f(1), 0., 0.], 6 => [f(0), f(1), f(2), 0.], 7 => [f(0), f(1), f(2), f(3)], 10 => std::array::from_fn(|i| c[at + i] as i8 as f32 / 127.), _ => return None })
    };
    let mut dots = vec![];
    for c in b.chunks_exact(step) {
        let p = get(c, 0).ok_or("corners without a place")?;
        let (nn, uv) = (get(c, 3).unwrap_or_default(), get(c, 6).unwrap_or_default());
        if p.iter().chain(&nn).chain(&uv).any(|x| !x.is_finite()) || p.iter().any(|x| x.abs() > 900.) { return Err("numbers without sense".into()); }
        dots.push(Dot { p: point(place, [p[0], p[1], p[2]]), n: if nn == [0.; 4] { [0.; 3] } else { way(place, [nn[0], nn[1], nn[2]]) }, uv: [uv[0], uv[1]], light: 1., lamp: 0 });
    }
    let l = m.at(m.to(i + if m.new() { 0x18 } else { 0x10 })?, (m.u32(i + 8)? as usize).saturating_mul(2))?;
    let index: Vec<u32> = l.chunks_exact(6).flat_map(|t| t.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]]) as u32)).collect();
    if index.iter().any(|i| *i as usize >= dots.len()) { return Err("a triangle without its corners".into()); }
    Ok(Shape { stuff, bone, dots, index })
}
fn drawn(m: &Memory, d: u64, bad: &mut usize) -> Res<Drawn> {
    let mut o = Drawn::default();
    let (group, frame) = (m.to(d + 0x10)?, m.to(d + 0x18)?);
    if group != 0 { o.stuff = stuff(m, group)?; }
    if frame != 0 { o.bones = bones(m, frame)?; }
    // the finest there is
    for p in [0x50, 0x58, 0x60, 0x68] {
        let l = m.to(d + p)?;
        if l == 0 { continue; }
        for model in m.list(l)? {
            let (which, tie) = (m.to(model + 0x20)?, m.u32(model + 0x28)?);
            let bone = (tie >> 24) as usize;
            // bent by several bones: its corners stand in the car already
            let place = if tie >> 8 & 0xFF != 0 { STILL } else { o.bones.get(bone).map_or(STILL, |b| b.at) };
            for (i, g) in m.list(model + 8)?.into_iter().enumerate() {
                let k = if which == 0 { 0 } else { m.u16(which + i as u64 * 2)? as usize };
                match shape(m, g, k, bone, &place) { Ok(s) => o.shapes.push(s), Err(_) => *bad += 1 }
            }
        }
        if !o.shapes.is_empty() { break; }
    }
    Ok(o)
}

// ---------------------------------------------------------------- the car
const WHEELS: [&str; 4] = ["wheel_lf", "wheel_rf", "wheel_lr", "wheel_rr"];
fn ours(p: P) -> P { [-p[0], p[2], p[1]] }

/// A file, wherever it lies: on the disk, in a zip, or in an archive of the game inside of those
struct Item { path: PathBuf, from: From }
enum From { Disk, Zip(Rc<Big>, String), /* packed: its full size; whole: the head that a resource gets back */ Part { all: Rc<Vec<u8>>, at: usize, n: usize, packed: Option<usize>, head: Option<[u8; 8]> } }
impl Item {
    fn get(&self) -> Res<Vec<u8>> {
        match &self.from {
            From::Disk => fs::read(&self.path).map_err(|e| e.to_string()),
            From::Zip(z, n) => z.get(n),
            From::Part { all, at, n, packed, head } => {
                let b = &all[*at..*at + *n];
                if let Some(h) = head { if b.len() < 16 { return Err("the file ends too early".into()); } let v = [h[3] >> 4 << 4 | h[7] >> 4, 0, 0, 0]; return Ok([b"RSC7", &v[..], &h[..], &b[16..]].concat()); }
                match packed { None => Ok(b.to_vec()), Some(size) => { let mut o = vec![]; flate2::read::DeflateDecoder::new(b).take(*size as u64).read_to_end(&mut o).map_err(|e| e.to_string())?; Ok(o) } }
            }
        }
    }
}
/// An archive of the game (RPF7), only when nothing is locked: the ones of mods say OPEN
fn archive(all: &Rc<Vec<u8>>, start: usize, above: &Path, deep: usize, to: &mut Vec<Item>, left: &mut Vec<String>) -> Res<()> {
    let b = all.get(start..).filter(|b| b.len() >= 16 && b.starts_with(b"7FPR")).ok_or("not an archive of GTA V")?;
    let n = |i: usize| u32::from_le_bytes(b[i..i + 4].try_into().unwrap());
    let (count, names) = (n(4) as usize, n(8) as usize & 0xFFF_FFFF);
    if ![0, u32::from_le_bytes(*b"OPEN")].contains(&n(12)) { return Err("this archive has a lock on it (those of the game itself have), so it is not opened. The archive of a mod, or its .yft and .ytd files, are read".into()); }
    let list = count.checked_mul(16).and_then(|c| b.get(16..16 + c)).ok_or("the archive ends too early")?;
    let names = b.get(16 + list.len()..16 + list.len() + names).ok_or("the archive ends too early")?;
    let word = |e: &[u8], i: usize| u32::from_le_bytes(e[i..i + 4].try_into().unwrap());
    let name = |i: usize| -> String { String::from_utf8_lossy(names.get(i..).unwrap_or(&[]).split(|c| *c == 0).next().unwrap_or(&[])).replace(['/', '\\', ':'], "_") };
    let (mut open, mut seen) = (vec![(0usize, above.to_path_buf())], vec![false; count]);
    while let Some((i, path)) = open.pop() {
        if seen.get(i).copied().unwrap_or(true) { return Err("a damaged archive".into()); }
        seen[i] = true;
        let e = &list[i * 16..i * 16 + 16];
        if word(e, 4) == 0x7FFF_FF00 {
            let path = if i == 0 { path } else { path.join(name(word(e, 0) as usize)) };
            let (first, number) = (word(e, 8) as usize, word(e, 12) as usize);
            if first.saturating_add(number) > count { return Err("a damaged archive".into()); }
            open.extend((first..first + number).map(|k| (k, path.clone())));
            continue;
        }
        let three = |i: usize| e[i] as usize | (e[i + 1] as usize) << 8 | (e[i + 2] as usize) << 16;
        let path = path.join(name(e[0] as usize | (e[1] as usize) << 8));
        let (stored, sector) = (three(2), three(5));
        let at = start + (sector & 0x7F_FFFF) * 512;
        let mut from = if sector & 0x80_0000 != 0 {
            // a size that does not fit here stands in the first bytes of the file itself
            let n = if stored == 0xFF_FFFF { let h = all.get(at..at + 16).ok_or("the archive ends too early")?; h[7] as usize | (h[14] as usize) << 8 | (h[5] as usize) << 16 | (h[2] as usize) << 24 } else { stored };
            From::Part { all: all.clone(), at, n, packed: None, head: Some(e[8..16].try_into().unwrap()) }
        } else { let size = word(e, 8) as usize; From::Part { all: all.clone(), at, n: if stored == 0 { size } else { stored }, packed: (stored != 0).then_some(size), head: None } };
        if let From::Part { at, n, .. } = &mut from { if at.saturating_add(*n) > all.len() { left.push(format!("{}: it reaches behind the end of its archive", path.display())); continue; } }
        if end(&path) == "rpf" && deep < 6 && matches!(from, From::Part { packed: None, head: None, .. }) { if let Err(e) = archive(all, at, &path, deep + 1, to, left) { left.push(format!("{}: {e}", path.display())); } continue; }
        to.push(Item { path, from });
    }
    Ok(())
}
/// Archives give way to what is in them
fn opened(l: Vec<Item>, left: &mut Vec<String>) -> Vec<Item> {
    let mut o = vec![];
    for i in l { if end(&i.path) == "rpf" { if let Err(e) = i.get().and_then(|b| archive(&Rc::new(b), 0, &i.path, 0, &mut o, left)) { left.push(format!("{}: {e}", i.path.display())); } } else { o.push(i); } }
    o
}
fn files(d: &Path, deep: usize, to: &mut Vec<Item>) {
    let Ok(l) = fs::read_dir(d) else { return };
    let mut l: Vec<PathBuf> = l.flatten().map(|e| e.path()).collect();
    l.sort();
    for p in l { if p.is_dir() { if deep < 6 { files(&p, deep + 1, to); } } else if to.len() < 5000 { to.push(Item { path: p, from: From::Disk }); } }
}
fn zipped(p: &Path) -> Res<Vec<Item>> { let z = Rc::new(Big::open(p)?); let mut n: Vec<String> = z.files.keys().cloned().collect(); n.sort(); Ok(n.into_iter().map(|n| Item { path: PathBuf::from(&n), from: From::Zip(z.clone(), n) }).collect()) }
fn end(p: &Path) -> String { p.extension().map_or(String::new(), |e| e.to_string_lossy().to_lowercase()) }
fn stem(p: &Path) -> String { p.file_stem().map_or(String::new(), |e| e.to_string_lossy().to_lowercase()) }
pub fn is(path: &Path) -> bool {
    let mut l = vec![];
    if path.is_dir() { files(path, 0, &mut l); } else if ["zip", "oiv"].contains(&end(path).as_str()) { l = zipped(path).unwrap_or_default(); } else { l.push(Item { path: path.into(), from: From::Disk }); }
    l.iter().any(|p| ["yft", "rpf"].contains(&end(&p.path).as_str()))
}

pub fn read(path: &Path, ask: &Ask) -> Res<Done> {
    let mut left = vec![];
    let mut l = vec![];
    let single = end(path) == "yft";
    if path.is_dir() { files(path, 0, &mut l); } else if end(path) == "rpf" { archive(&Rc::new(fs::read(path).map_err(|e| e.to_string())?), 0, Path::new(""), 0, &mut l, &mut left)?; } else if !single { l = zipped(path)?; } else {
        // beside the file, and in the data folder of its resource
        let home = path.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
        l.extend(fs::read_dir(home).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_file()).map(|path| Item { path, from: From::Disk }));
        if home.file_name().is_some_and(|n| n.eq_ignore_ascii_case("stream")) { if let Some(up) = home.parent() { files(up, 0, &mut l); } }
    }
    let l = opened(l, &mut left);
    // a mod often brings the car twice, for GTA V Legacy and Enhanced: one of them is enough
    let kind = |p: &Item| p.get().ok().filter(|b| b.starts_with(b"RSC7") && b.len() > 7).map(|b| b[4]);
    let old = l.iter().any(|p| end(&p.path) == "yft" && kind(p) == Some(162));
    let l: Vec<Item> = l.into_iter().filter(|p| { let k = match (end(&p.path).as_str(), old) { ("yft", true) => 162, ("ytd", true) => 13, ("yft", _) => 171, ("ytd", _) => 5, _ => return true }; kind(p).is_none_or(|x| x == k) }).collect();
    let bare = |s: String| s.strip_suffix("_hi").map(String::from).unwrap_or(s);
    let mut cars: Vec<String> = l.iter().filter(|p| end(&p.path) == "yft").map(|p| bare(stem(&p.path))).collect();
    cars.sort();
    cars.dedup();
    let want = ask.skin.as_ref().map(|s| s.to_lowercase()).or(single.then(|| bare(stem(path))));
    let tries: Vec<String> = match &want { Some(w) if cars.contains(w) => vec![w.clone()], Some(_) => return Err(format!("no such car in it. There are: {}", cars.join(", "))), None => cars.clone() };
    // parts for tuning lie beside the car as files of the same kind: the first with four wheels is it
    let mut why = left.first().cloned().unwrap_or("no .yft in it".into());
    let first = why.clone();
    let mut found = None;
    for c in &tries { match whole(&l, c, &mut left) { Ok(w) => { found = Some((c.clone(), w)); break; } Err(e) => if why == first || tries.len() == 1 { why = e; } } }
    let (key, (body, wheels, mut pics)) = found.ok_or(why)?;
    if want.is_none() && cars.len() > 1 { left.push(format!("several files with shapes are in it; this is {key}. Another one: --skin NAME. There are: {}", cars.join(", "))); }
    for p in l.iter().filter(|p| end(&p.path) == "ytd") {
        let s = stem(&p.path);
        if bare(s.replace("+hi", "")) != key && !s.contains("share") { continue; }
        match p.get().and_then(|b| Memory::open(&b)) { Ok(m) if matches!(m.kind, 13 | 5) => pictures(&m, ROOT, &mut pics, &mut left)?, Ok(m) => left.push(format!("{}: version {}, not read", p.path.display(), m.kind)), Err(e) => left.push(format!("{}: {e}", p.path.display())) }
    }

    let mut car = Car { name: ask.name.clone().unwrap_or_else(|| key.split(['_', ' ']).filter(|w| !w.is_empty()).map(|w| { let mut c = w.chars(); c.next().map_or(String::new(), |f| f.to_uppercase().chain(c).collect()) }).collect::<Vec<_>>().join(" ")), from: "Grand Theft Auto V".into(), ..Default::default() };
    let hub = |n: &str| body.bones.iter().find(|b| b.name == n).map(|b| ours([b.at[12], b.at[13], b.at[14]]));
    let hubs: Vec<P> = WHEELS.iter().map(|w| hub(w).ok_or_else(|| format!("no {w} in it: only cars with four wheels are taken"))).collect::<Res<_>>()?;
    if hubs[0][0] <= hubs[1][0] || hubs[2][0] <= hubs[3][0] || hubs[0][2] <= hubs[2][2] { return Err("its wheels stand the wrong way round".into()); }
    let middle = (hubs[0][2] + hubs[2][2]) / 2.;
    // the material, the wheel, the lamp
    let mut piles: BTreeMap<(usize, i8, u8, bool), Vec<[Dot; 3]>> = BTreeMap::new();
    let mut votes = 0f32;
    let mut put = |d: &Drawn, base: usize, wheel: i8, place: &Turn| for s in &d.shapes {
        let q = d.stuff.get(s.stuff).cloned().unwrap_or_default();
        let bone = d.bones.get(s.bone).map_or("", |b| &b.name);
        if q.shader.contains("blurred") || q.shader.contains("crack") { continue; }
        let inside = wheel < 0 && (q.shader.contains("interior") || q.shader.contains("dash") || bone.contains("seat") || bone.contains("steering"));
        for t in s.index.chunks_exact(3) {
            let mut t = [0, 1, 2].map(|i| { let mut d = s.dots[t[i] as usize]; d.p = ours(point(place, d.p)); d.n = if d.n == [0.; 3] { d.n } else { let n = way(place, d.n); ours(n) }; d });
            let f = face(t[0].p, t[1].p, t[2].p);
            if along(f, f) == 0. { continue; }
            votes += along(f, t[0].n) + along(f, t[1].n) + along(f, t[2].n);
            let lamp = if q.shader.contains("lightsemissive") && (t[0].p[2] + t[1].p[2] + t[2].p[2]) / 3. < middle { 24 } else { 0 };
            for d in &mut t { d.lamp = lamp; }
            piles.entry((base + s.stuff, wheel, lamp, inside)).or_default().push(t);
        }
    };
    put(&body, 0, -1, &STILL);
    let mut all = body.stuff.clone();
    all.resize(all.len().max(body.shapes.iter().map(|s| s.stuff + 1).max().unwrap_or(0)), Stuff::default());
    let (mut bases, mut more) = (vec![], 0);
    for w in &wheels {
        // a wheel without materials of its own takes those of the body
        if w.1.stuff.is_empty() { bases.push(0); } else { bases.push(all.len()); all.extend(w.1.stuff.iter().cloned()); }
    }
    let left_side = |n: &str| n.starts_with("wheel_l");
    for b in body.bones.iter().filter(|b| b.name.starts_with("wheel_")) {
        let Some(i) = wheels.iter().position(|w| w.0 == b.name).or(wheels.iter().position(|w| left_side(&w.0) == left_side(&b.name))).or((!wheels.is_empty()).then_some(0)) else { break };
        let number = WHEELS.iter().position(|w| *w == b.name).map_or(-1, |i| i as i8);
        if number < 0 { more += 1; }
        let own: Turn = if left_side(&wheels[i].0) == left_side(&b.name) { STILL } else { turn([0., 0., 1., 0.], [0.; 3], [1.; 3]) };
        let place = then(&own, &turn([0., 0., 0., 1.], [b.at[12], b.at[13], b.at[14]], [1.; 3]));
        put(&wheels[i].1, bases[i], number, &place);
    }
    if more > 0 { left.push(format!("{} wheels: only four turn", more + 4)); }
    if votes < 0. { for t in piles.values_mut().flatten() { t.swap(1, 2); } }
    for t in piles.values_mut().flatten() { let f = unit(face(t[0].p, t[1].p, t[2].p)); for d in t { if d.n == [0.; 3] { d.n = f; } } }
    for (i, h) in hubs.iter().enumerate() {
        let r = piles.iter().filter(|p| p.0.1 == i as i8).flat_map(|p| p.1).flatten().map(|d| (d.p[1] - h[1]).hypot(d.p[2] - h[2])).fold(0., f32::max);
        if r <= 0. { left.push(format!("the wheel {} has no shape", WHEELS[i])); }
        car.wheels.push((*h, if (0.1..1.5).contains(&r) { r } else { 0.34 }));
    }
    if !piles.keys().any(|k| k.1 < 0) { return Err("none of its shapes can be read".into()); }

    let (mut made, mut drawn_, mut none): (HashMap<(usize, bool), u32>, HashMap<(String, bool), u32>, Vec<String>) = Default::default();
    for ((n, wheel, _, inside), l) in piles {
        let q = all.get(n).cloned().unwrap_or_default();
        let s = q.shader.as_str();
        let has = |w: &str| s.contains(w);
        let pic = q.picture.as_ref().and_then(|p| pics.get(p));
        if let (Some(p), None) = (&q.picture, pic) { none.push(p.clone()); }
        let paint = matches!(q.slot, Some(1 | 2)) || s.starts_with("paint") && q.slot.is_none() && q.colour.is_none();
        let kind = if paint { Kind::Paint } else if has("vehglass") { Kind::Glass } else if has("lightsemissive") { Kind::Lights } else if has("decal") || has("badges") || has("cutout") { Kind::Decal } else if has("tire") { Kind::Tyre } else if s.starts_with("paint") || has("mesh") && !inside { Kind::Gloss } else { Kind::Chassis };
        // a sign without its picture would be a plain patch
        if kind == Kind::Decal && pic.is_none() { continue; }
        let colour = q.colour.unwrap_or(if has("licenseplate") { [0.8; 3] } else if q.slot == Some(4) { [0.6; 3] } else { [0.25; 3] }).map(linear);
        let (colour, spec, power, reflect, f0) = match kind { Kind::Paint => ([1.; 3], 1., 1500., 0., 0.), Kind::Glass => ([0.02, 0.7, 0.3], 0., 1., 0., 0.), Kind::Lights => ([0.6; 3], 0.8, 300., 0.5, 0.05), Kind::Tyre => ([0.02; 3], 0.3, 14., 0., 0.), Kind::Gloss => (colour, 0.5, 90., 0.3, 0.08), _ => (colour, 0.06, 20., 0., 0.) };
        let next = car.surfaces.len() as u32;
        let surface = *made.entry((n, inside)).or_insert_with(|| {
            let picture = pic.filter(|_| !matches!(kind, Kind::Paint | Kind::Glass)).map(|p| { let clear = kind == Kind::Decal; let next = car.pictures.len() as u32; *drawn_.entry((q.picture.clone().unwrap(), clear)).or_insert_with(|| { car.pictures.push(p.clone().within(if inside { 512 } else { 1024 }).dds(clear)); next }) });
            car.surfaces.push(Surface { name: if s.is_empty() { format!("material {n}") } else { s.into() }, kind, inside, picture, colour, spec, power, reflect, f0 });
            next
        });
        let mut o = Pile { surface, wheel, dots: vec![], index: vec![] };
        let mut seen: HashMap<[u32; 8], u32> = HashMap::new();
        for d in l.into_iter().flatten() { let key = [d.p[0], d.p[1], d.p[2], d.n[0], d.n[1], d.n[2], d.uv[0], d.uv[1]].map(f32::to_bits); o.index.push(*seen.entry(key).or_insert_with(|| { o.dots.push(d); o.dots.len() as u32 - 1 })); }
        car.piles.push(o);
    }
    none.sort();
    none.dedup();
    if !none.is_empty() { left.push(format!("{} pictures are not in its files (many lie in the game's own archives): {}", none.len(), none.join(", "))); }
    if !car.surfaces.iter().any(|s| s.kind == Kind::Paint) { left.push("nothing on it takes the paint, so its colour cannot be changed".into()); }
    // the game keeps its colours in a table of its own, so a few plain ones
    car.paints = [([0.35, 0.01, 0.01], true), ([0.01, 0.03, 0.2], true), ([0.01; 3], true), ([0.7; 3], false), ([0.3; 3], true), ([0.6, 0.3, 0.01], false)].to_vec();
    left.push("its colours are ours: the game keeps them in a table of its own".into());
    for b in &body.bones { if b.name == "exhaust" || b.name.starts_with("exhaust_") { if car.pipes.len() < 8 { car.pipes.push(ours([b.at[12], b.at[13], b.at[14]])); } } }
    let mut specs = None;
    let hand: Vec<_> = l.iter().filter(|p| end(&p.path) == "meta").filter_map(|p| Some((stem(&p.path), dae::items(&String::from_utf8_lossy(&p.get().ok()?)).ok()?))).collect();
    let id = hand.iter().filter(|h| h.0.contains("vehicles")).flat_map(|h| &h.1).find(|i| i.get("modelname").is_some_and(|m| m.eq_ignore_ascii_case(&key))).and_then(|i| i.get("handlingid").cloned()).unwrap_or(key.clone());
    let cars: Vec<_> = hand.iter().flat_map(|h| &h.1).filter(|i| i.contains_key("handlingname") && i.contains_key("fmass")).collect();
    if let Some(i) = cars.iter().find(|i| i["handlingname"].eq_ignore_ascii_case(&id)).or(cars.first().filter(|_| cars.len() == 1)) { specs = drives(i, (car.wheels[0].1, car.wheels[2].1)); }
    car.squeeze();
    car.throw_shadow(0.07);
    left.sort();
    left.dedup();
    Ok(Done { car, left, specs })
}
/// `handling.meta`. The game has no curve of the engine and no ratios of gears, only one strength for all; what cannot be said in real units stays with the nearest car
fn drives(i: &HashMap<String, String>, r: (f32, f32)) -> Option<Specs> {
    let n = |k: &str| i.get(k).and_then(|v| v.trim().parse::<f64>().ok()).filter(|x| x.is_finite());
    let front = n("fdrivebiasfront").filter(|x| (0. ..=1.).contains(x));
    let (drive, radius) = match front { Some(x) if x < 0.05 => (Some(Drive::Rear), r.1), Some(x) if x > 0.95 => (Some(Drive::Front), r.0), Some(_) => (Some(Drive::All), (r.0 + r.1) / 2.), None => (None, r.1) };
    // modders' documentation: the number times 1.32 is the top speed in km/h
    Specs { mass: n("fmass")?, drive, front_share: front.filter(|_| drive == Some(Drive::All)), radius: Some(radius as f64), top: n("finitialdrivemaxflatvel").map(|v| v * 1.32), lock: n("fsteeringlock"), ..Default::default() }.tidy()
}
/// The body, the wheels with their names, the pictures inside the files
type Whole = (Drawn, Vec<(String, Drawn)>, HashMap<String, Pic>);
fn whole(l: &[Item], key: &str, left: &mut Vec<String>) -> Res<Whole> {
    let (mut pics, mut body, mut wheels, mut bad) = (HashMap::new(), None, vec![], 0);
    let mut why = String::from("no shapes in it");
    for name in [format!("{key}_hi"), key.to_string()] {
        let Some(p) = l.iter().find(|p| end(&p.path) == "yft" && stem(&p.path) == name) else { continue };
        let one = (|| -> Res<()> {
            let m = Memory::open(&p.get()?)?;
            if !matches!(m.kind, 162 | 171) { return Err(format!("version {}, which is not known", m.kind)); }
            let d = m.to(ROOT + 0x30)?;
            let b = drawn(&m, d, &mut bad)?;
            if !b.bones.iter().any(|b| b.name == WHEELS[0]) { return Err("it is no car with four wheels, or only a part of one".into()); }
            let group = m.to(d + 0x10)?;
            let dict = if group == 0 { 0 } else { m.to(group + 8)? };
            if dict != 0 { pictures(&m, dict, &mut pics, left)?; }
            let physics = m.to(ROOT + 0xF0)?;
            let level = if physics == 0 { 0 } else { m.to(physics + 0x10)? };
            if wheels.is_empty() && level != 0 {
                let kids = m.to(level + 0xD0)?;
                for i in 0..m.u8(level + 0x11D)? as u64 {
                    let kid = m.to(kids + i * 8)?;
                    if kid == 0 { continue; }
                    let (tag, d) = (m.u16(kid + 0x12)?, m.to(kid + 0xA0)?);
                    let Some(n) = b.bones.iter().find(|b| b.tag == tag && b.name.starts_with("wheel_")) else { continue };
                    if d == 0 { continue; }
                    let mut w = drawn(&m, d, &mut bad)?;
                    if w.shapes.is_empty() { continue; }
                    w.bones.clear();
                    let group = m.to(d + 0x10)?;
                    let dict = if group == 0 { 0 } else { m.to(group + 8)? };
                    if dict != 0 { pictures(&m, dict, &mut pics, left)?; }
                    wheels.push((n.name.clone(), w));
                }
            }
            if body.is_none() && !b.shapes.is_empty() { body = Some(b); }
            Ok(())
        })();
        if let Err(e) = one { why = e.clone(); left.push(format!("{}: {e}", p.path.display())); }
    }
    if bad > 0 { left.push(format!("{bad} shapes cannot be read")); }
    match body { Some(b) => Ok((b, wheels, pics)), None => { left.clear(); Err(why) } }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// A piece of memory of the game that grows; places in it are counted from ROOT
    struct Maker(Vec<u8>);
    impl Maker {
        fn add(&mut self, b: &[u8]) -> u64 { while self.0.len() % 16 > 0 { self.0.push(0); } let p = ROOT + self.0.len() as u64; self.0.extend(b); p }
        fn put(&mut self, at: u64, b: &[u8]) { let i = (at - ROOT) as usize; self.0[i..i + b.len()].copy_from_slice(b); }
        fn to(&mut self, at: u64, p: u64) { self.put(at, &p.to_le_bytes()); }
        fn list(&mut self, at: u64, l: &[u64]) { let b: Vec<u8> = l.iter().flat_map(|p| p.to_le_bytes()).collect(); let p = self.add(&b); self.to(at, p); self.put(at + 8, &(l.len() as u16).to_le_bytes()); }
        fn done(self, kind: u32) -> Vec<u8> {
            use std::io::Write;
            let pages = self.0.len().div_ceil(0x2000) as u32; // of 8 KB: 0x200 << 0 times 16
            let mut all = self.0; all.resize(pages as usize * 0x2000, 0);
            let mut z = flate2::write::DeflateEncoder::new(vec![], flate2::Compression::fast()); z.write_all(&all).unwrap();
            [b"RSC7".to_vec(), kind.to_le_bytes().to_vec(), (pages << 17 | (kind >> 4) << 28).to_le_bytes().to_vec(), ((kind & 15) << 28).to_le_bytes().to_vec(), z.finish().unwrap()].concat()
        }
    }
    fn f(l: &[f32]) -> Vec<u8> { l.iter().flat_map(|x| x.to_le_bytes()).collect() }
    /// A box for each material, in the middle `at`, `half` as large
    fn shapes(m: &mut Maker, d: u64, new: bool, l: &[(P, P)]) {
        let mut geo = vec![];
        for (at, half) in l {
            let (mut dots, mut index) = (vec![], vec![]);
            for axis in 0..3 { for side in [-1f32, 1.] {
                let n: P = std::array::from_fn(|k| if k == axis { side } else { 0. });
                let first = dots.len() as u16 / 32;
                for (u, v) in [(-1f32, -1f32), (1., -1.), (1., 1.), (-1., 1.)] { let mut c = [side; 3]; c[(axis + 1) % 3] = u; c[(axis + 2) % 3] = v; dots.extend(f(&[0, 1, 2].map(|k| at[k] + half[k] * c[k]))); dots.extend(f(&n)); dots.extend(f(&[u, v])); }
                for i in if side > 0. { [0, 1, 2, 0, 2, 3] } else { [0, 2, 1, 0, 3, 2] } { index.extend((first + i as u16).to_le_bytes()); }
            } }
            let n = (dots.len() / 32) as u32;
            let (data, list) = (m.add(&dots), m.add(&index));
            let (v, i, g) = (m.add(&[0; 0x80]), m.add(&[0; 0x60]), m.add(&[0; 0x98]));
            m.put(i + 8, &(index.len() as u32 / 2).to_le_bytes());
            if new {
                let how = m.add(&[0; 320]);
                for (slot, from, t) in [(0, 0u32, 6u8), (4, 12, 6), (28, 24, 16)] { m.put(how + slot * 4, &from.to_le_bytes()); m.put(how + 260 + slot, &[t]); }
                m.put(v + 8, &n.to_le_bytes()); m.put(v + 12, &32u16.to_le_bytes()); m.to(v + 0x18, data); m.to(v + 0x38, how); m.to(i + 0x18, list);
            } else {
                let how = m.add(&[0x49u64.to_le_bytes(), (6u64 | 6 << 12 | 5 << 24).to_le_bytes()].concat());
                m.put(v + 8, &32u16.to_le_bytes()); m.put(v + 0x18, &n.to_le_bytes()); m.to(v + 0x10, data); m.to(v + 0x30, how); m.to(i + 0x10, list);
            }
            m.to(g + 0x18, v); m.to(g + 0x38, i);
            geo.push(g);
        }
        let which: Vec<u8> = (0..l.len() as u16).flat_map(u16::to_le_bytes).collect();
        let (which, model, models) = (m.add(&which), m.add(&[0; 0x30]), m.add(&[0; 16]));
        m.list(model + 8, &geo); m.to(model + 0x20, which); m.list(models, &[model]); m.to(d + 0x50, models);
    }
    fn stuffs(m: &mut Maker, d: u64, new: bool, l: &[(&str, f32)]) {
        let mut all = vec![];
        for (name, slot) in l {
            let colour = f(&[2., *slot, *slot, 0.]);
            all.push(if new {
                let numbers = m.add(&colour); let numbers = m.add(&numbers.to_le_bytes());
                let about = m.add(&[&[1, 0, 0, 0, 1, 0, 1, 12][..], &hash("diffusecolor").to_le_bytes(), &(3u32 | 12 << 20).to_le_bytes()].concat());
                let s = m.add(&[0; 0x40]); m.put(s, &hash(&format!("vehicle_{name}")).to_le_bytes()); m.to(s + 8, numbers); m.to(s + 0x20, about); s
            } else {
                let list = m.add(&[&[1u8, 0, 0, 0, 0, 0, 0, 0][..], &[0; 8], &colour, &hash("matDiffuseColor").to_le_bytes()].concat()); m.to(list + 8, list + 16);
                let s = m.add(&[0; 0x30]); m.to(s, list); m.put(s + 0x10, &[1]); m.put(s + 0x18, &hash(&format!("vehicle_{name}.sps")).to_le_bytes()); s
            });
        }
        let g = m.add(&[0; 0x40]); m.list(g + 0x10, &all); m.to(d + 0x10, g);
    }
    /// A car of boxes with one wheel for all four places
    pub fn small(new: bool) -> Vec<u8> {
        let mut m = Maker(vec![0; 0x130]);
        let d = m.add(&[0; 0x150]); m.to(ROOT + 0x30, d);
        stuffs(&mut m, d, new, &[("paint1", 1.), ("vehglass", 9.), ("lightsemissive", 9.), ("tire", 9.)]);
        shapes(&mut m, d, new, &[([0., 0., 0.5], [0.9, 2., 0.3]), ([0., 0., 1.], [0.7, 0.8, 0.2]), ([0., -2., 0.6], [0.5, 0.05, 0.1])]);
        let mut b = vec![];
        for (i, (name, p)) in [("chassis", [0.; 3]), ("wheel_lf", [-0.8, 1.3, 0.3]), ("wheel_rf", [0.8, 1.3, 0.3]), ("wheel_lr", [-0.8, -1.3, 0.3]), ("wheel_rr", [0.8, -1.3, 0.3]), ("exhaust", [0.4, -2., 0.2])].iter().enumerate() {
            let name = m.add(format!("{name}\0").as_bytes());
            let mut q = [f(&[0., 0., 0., 1.]), f(p), vec![0; 4], f(&[1.; 4]), vec![0; 32]].concat();
            q[0x32..0x34].copy_from_slice(&if i == 0 { 0xFFFFu16 } else { 0 }.to_le_bytes()); q[0x38..0x40].copy_from_slice(&name.to_le_bytes()); q[0x44..0x46].copy_from_slice(&(100 + i as u16).to_le_bytes());
            b.extend(q);
        }
        let (list, frame) = (m.add(&b), m.add(&[0; 0x70])); m.to(frame + 0x20, list); m.put(frame + 0x5E, &6u16.to_le_bytes()); m.to(d + 0x18, frame);
        let w = m.add(&[0; 0x150]); shapes(&mut m, w, new, &[([0.; 3], [0.1, 0.3, 0.3])]);
        let kid = m.add(&[0; 0x100]); m.put(kid + 0x12, &101u16.to_le_bytes()); m.to(kid + 0xA0, w);
        let (kids, level, physics) = (m.add(&kid.to_le_bytes()), m.add(&[0; 0x130]), m.add(&[0; 0x30])); m.to(level + 0xD0, kids); m.put(level + 0x11D, &[1]); m.to(physics + 0x10, level); m.to(ROOT + 0xF0, physics);
        m.done(if new { 171 } else { 162 })
    }
    const HAND: &str = "<?xml version=\"1.0\"?><CHandlingDataMgr><HandlingData><Item type=\"CHandlingData\"><handlingName>MYCAR</handlingName><fMass value=\"1400.000000\" /><fDriveBiasFront value=\"0.000000\" /><fInitialDriveMaxFlatVel value=\"150.0\" /><fSteeringLock value=\"38.0\" /></Item></HandlingData></CHandlingDataMgr>";
    /// An open archive as mods have it, with an archive inside
    fn rpf(lock: &[u8; 4], car: &[u8], hand: &[u8]) -> Vec<u8> {
        let make = |lock: &[u8; 4], l: &[(&str, &[u8])]| {
            let (mut names, mut list, mut data) = (vec![0u8], vec![], vec![0u8; 512]);
            list.extend([0u32, 0x7FFF_FF00, 1, l.len() as u32].iter().flat_map(|x| x.to_le_bytes()));
            for (n, b) in l {
                let (at, sector) = (names.len() as u16, data.len() as u32 / 512); names.extend(n.bytes()); names.push(0);
                let three = |x: u32| x.to_le_bytes()[..3].to_vec();
                list.extend(at.to_le_bytes());
                if b.starts_with(b"RSC7") { list.extend(three(b.len() as u32)); list.extend(three(sector | 0x80_0000)); list.extend(&b[8..16]); } else { list.extend(three(0)); list.extend(three(sector)); list.extend((b.len() as u32).to_le_bytes()); list.extend([0; 4]); }
                data.extend(*b); while data.len() % 512 > 0 { data.push(0); }
            }
            let head = [b"7FPR".to_vec(), (l.len() as u32 + 1).to_le_bytes().to_vec(), (names.len() as u32).to_le_bytes().to_vec(), lock.to_vec(), list, names].concat();
            data[..head.len()].copy_from_slice(&head);
            data
        };
        let inner = make(b"OPEN", &[("mycar.yft", car)]);
        make(lock, &[("handling.meta", hand), ("vehicles.rpf", &inner)])
    }
    #[test]
    fn a_car_of_boxes_in_both_kinds_and_in_an_archive() {
        let d = std::env::temp_dir().join(format!("uni-redsf-gta-{}", std::process::id())); fs::create_dir_all(&d).unwrap();
        let mut last = None;
        for new in [false, true] {
            let car = small(new);
            fs::write(d.join("mycar.yft"), &car).unwrap(); fs::write(d.join("handling.meta"), HAND).unwrap();
            assert!(is(&d) && is(&d.join("mycar.yft")));
            let r = read(&d, &Ask::default()).unwrap(); let b = r.car.bytes(); let c = Car::read(&b).unwrap();
            assert_eq!((c.name.as_str(), c.triangles()), ("Mycar", 12 * 7));
            // GTA has the left side at -x and the front at +y
            assert!((c.wheels[0].0[0] - 0.8).abs() < 1e-5 && (c.wheels[0].0[2] - 1.3).abs() < 1e-5 && (c.wheels[2].0[2] + 1.3).abs() < 1e-5 && (c.wheels[0].1 - 0.424).abs() < 0.01, "{:?}", c.wheels);
            assert!((c.pipes[0][0] + 0.4).abs() < 1e-5 && (c.pipes[0][2] + 2.).abs() < 1e-5);
            let kinds: Vec<Kind> = c.surfaces.iter().map(|s| s.kind).collect(); for k in [Kind::Paint, Kind::Glass, Kind::Lights] { assert!(kinds.contains(&k), "{kinds:?}"); }
            for q in &c.piles { for t in q.index.chunks_exact(3) { let t = [0, 1, 2].map(|k| &q.dots[t[k] as usize]); assert!(along(face(t[0].p, t[1].p, t[2].p), t[0].n) > 0.); } if c.surfaces[q.surface as usize].kind == Kind::Lights { assert!(q.dots.iter().all(|d| d.lamp == 24)); } }
            let s = r.specs.unwrap(); assert_eq!((s.mass, s.drive, s.lock), (1400., Some(Drive::Rear), Some(38.))); assert!((s.top.unwrap() - 198.).abs() < 1e-6);
            let a = d.join("dlc.rpf"); fs::write(&a, rpf(b"OPEN", &car, HAND.as_bytes())).unwrap();
            let q = read(&a, &Ask::default()).unwrap(); assert!(q.car.bytes() == b && q.specs == Some(s));
            if let Some(l) = last.replace(b.clone()) { assert!(l == b, "Legacy and Enhanced differ"); }
            fs::write(&a, rpf(&[0xFF, 0xFF, 0xFF, 0x0F], &car, b"")).unwrap(); assert!(read(&a, &Ask::default()).err().unwrap().contains("lock"));
            // damaged ones: a message, never a crash
            let whole = rpf(b"OPEN", &car, b""); for n in (0..whole.len()).step_by(whole.len() / 40) { fs::write(&a, &whole[..n]).unwrap(); let _ = read(&a, &Ask::default()); }
            fs::remove_file(&a).unwrap();
            let m = Memory::open(&car).unwrap(); let mut rnd = 7u32;
            for _ in 0..300 { let mut w = Maker(m.main.clone()); for _ in 0..6 { rnd = rnd.wrapping_mul(1_664_525).wrapping_add(1_013_904_223); let n = w.0.len(); w.0[(rnd >> 8) as usize % n] = rnd as u8; } fs::write(d.join("mycar.yft"), w.done(m.kind)).unwrap(); if let Ok(r) = read(&d.join("mycar.yft"), &Ask::default()) { let _ = Car::read(&r.car.bytes()); } }
        }
        fs::write(d.join("mycar.yft"), b"FXAPxxxxxxxxxxxxxxxxxxxx").unwrap(); assert!(read(&d, &Ask::default()).err().unwrap().contains("locked"));
        fs::remove_dir_all(d).unwrap();
    }
}
