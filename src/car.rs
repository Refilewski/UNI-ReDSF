//! The one car format that every game is turned into. ReDSF reads only this (`carfile.rs` there); docs/FORMAT.md describes it byte by byte.
//! Axes: +x left side of the car, +y up, +z front, metres. The outside of a triangle is the side its corners run counter-clockwise on.
use crate::{math::{along, face}, pic, read::Read, Res};

pub const MAGIC: &[u8; 8] = b"RDSFCAR2";
/// ReDSF has room for 64 surfaces in a car; two are left free
pub const MOST: usize = 62;

/// How ReDSF draws a surface. The numbers are part of the format
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[repr(u8)]
pub enum Kind { Paint, Glass, Trim, Tyre, Chrome, Lights, Gloss, Chassis, Decal }
pub const KINDS: [Kind; 9] = [Kind::Paint, Kind::Glass, Kind::Trim, Kind::Tyre, Kind::Chrome, Kind::Lights, Kind::Gloss, Kind::Chassis, Kind::Decal];

/// colour is used without a picture. For paint and glass it means something else:
/// paint: how much light, how glossy, how much of it is paint (the picture has the same in red, green, blue);
/// glass: light, reflection, how dark
#[derive(Clone, PartialEq, Debug)]
pub struct Surface { pub name: String, pub kind: Kind, pub inside: bool, pub picture: Option<u32>, pub colour: [f32; 3], pub spec: f32, pub power: f32, pub reflect: f32, pub f0: f32 }

/// light: 0 in a dark corner, 1 in the open. lamp: the kind of lamp (5 bits) and its colour (3 bits), 0: none
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Dot { pub p: [f32; 3], pub n: [f32; 3], pub uv: [f32; 2], pub light: f32, pub lamp: u8 }

/// wheel: -1 the body, else the number in `Car::wheels`
#[derive(Clone, PartialEq, Debug)]
pub struct Pile { pub surface: u32, pub wheel: i8, pub dots: Vec<Dot>, pub index: Vec<u32> }

/// like: the car of Driver: San Francisco that gives the handling and the sound.
/// paints: linear colour, has it metal in it. wheels: hub and radius; left front, right front, left rear, right rear.
/// shade: a simple body that only throws the shadow, nine numbers for a triangle. pictures: DDS files (DXT1 or DXT5)
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Car { pub name: String, pub from: String, pub like: u32, pub paints: Vec<([f32; 3], bool)>, pub wheels: Vec<([f32; 3], f32)>, pub pipes: Vec<[f32; 3]>, pub shade: Vec<f32>, pub pictures: Vec<Vec<u8>>, pub surfaces: Vec<Surface>, pub piles: Vec<Pile> }

struct Out(Vec<u8>);
impl Out {
    fn n(&mut self, x: usize) { self.0.extend((x as u32).to_le_bytes()); }
    fn f(&mut self, l: &[f32]) { for x in l { self.0.extend(x.to_le_bytes()); } }
    fn text(&mut self, s: &str) { self.n(s.len()); self.0.extend(s.as_bytes()); }
}

impl Car {
    pub fn triangles(&self) -> usize { self.piles.iter().map(|p| p.index.len() / 3).sum() }

    pub fn bytes(&self) -> Vec<u8> {
        let mut o = Out(MAGIC.to_vec());
        o.text(&self.name);
        o.text(&self.from);
        o.n(self.like as usize);
        o.n(self.paints.len());
        for p in &self.paints { o.f(&p.0); o.0.push(p.1 as u8); }
        o.n(self.wheels.len());
        for w in &self.wheels { o.f(&w.0); o.f(&[w.1]); }
        o.n(self.pipes.len());
        for p in &self.pipes { o.f(p); }
        o.n(self.shade.len());
        o.f(&self.shade);
        o.n(self.pictures.len());
        for p in &self.pictures { o.n(p.len()); o.0.extend(p); }
        o.n(self.surfaces.len());
        for s in &self.surfaces {
            o.text(&s.name);
            o.0.extend([s.kind as u8, s.inside as u8]);
            o.n(s.picture.unwrap_or(u32::MAX) as usize);
            o.f(&s.colour);
            o.f(&[s.spec, s.power, s.reflect, s.f0]);
        }
        o.n(self.piles.len());
        for p in &self.piles {
            o.n(p.surface as usize);
            o.0.push(p.wheel as u8);
            o.n(p.dots.len());
            for d in &p.dots {
                o.f(&d.p);
                for x in d.n { o.0.extend(((x.clamp(-1., 1.) * 32767.).round() as i16).to_le_bytes()); }
                o.f(&d.uv);
                o.0.extend([(d.light.clamp(0., 1.) * 255.).round() as u8, d.lamp]);
            }
            o.n(p.index.len());
            for i in &p.index { o.0.extend(i.to_le_bytes()); }
        }
        o.0
    }

    /// Checks everything, so whatever this accepts is safe for the engine
    pub fn read(b: &[u8]) -> Res<Car> {
        let mut r = Read::new(b);
        if r.take(8)? != MAGIC { return Err("not a car of ReDSF, or one of another version".into()); }
        let good = |v: &[f32]| if v.iter().all(|x| x.is_finite() && x.abs() < 1000.) { Ok(()) } else { Err("a number without sense".to_string()) };
        let mut c = Car { name: r.text()?, from: r.text()?, like: r.u32()?, ..Default::default() };
        for _ in 0..r.count(13)? { let p = (r.floats()?, r.u8()? != 0); good(&p.0)?; c.paints.push(p); }
        for _ in 0..r.count(16)? { let w = (r.floats()?, r.f32()?); good(&w.0)?; if !(0.05..2.).contains(&w.1) { return Err("a wheel of a wrong size".into()); } c.wheels.push(w); }
        for _ in 0..r.count(12)? { let p = r.floats()?; good(&p)?; c.pipes.push(p); }
        for _ in 0..r.count(4)? { c.shade.push(r.f32()?); }
        good(&c.shade)?;
        if c.shade.len() % 9 != 0 { return Err("half a triangle".into()); }
        for _ in 0..r.count(4)? { let n = r.count(1)?; let p = r.take(n)?; if p.len() < 128 || &p[..4] != b"DDS " { return Err("a picture that is no DDS".into()); } c.pictures.push(p.to_vec()); }
        for _ in 0..r.count(38)? {
            let name = r.text()?;
            let kind = *KINDS.get(r.u8()? as usize).ok_or("a surface of an unknown kind")?;
            let inside = r.u8()? != 0;
            let picture = Some(r.u32()?).filter(|p| *p != u32::MAX);
            if picture.is_some_and(|p| p as usize >= c.pictures.len()) { return Err("a surface without its picture".into()); }
            let colour = r.floats()?;
            let [spec, power, reflect, f0] = r.floats()?;
            if ![spec, power, reflect, f0].iter().chain(&colour).all(|x| x.is_finite()) { return Err("a number without sense".into()); }
            c.surfaces.push(Surface { name, kind, inside, picture, colour, spec, power, reflect, f0 });
        }
        for _ in 0..r.count(13)? {
            let (surface, wheel) = (r.u32()?, r.u8()? as i8);
            if surface as usize >= c.surfaces.len() || wheel < -1 || wheel as i32 >= c.wheels.len() as i32 { return Err("a part that belongs nowhere".into()); }
            let mut p = Pile { surface, wheel, dots: vec![], index: vec![] };
            for _ in 0..r.count(28)? {
                let at = r.floats()?;
                good(&at)?;
                let mut n = [0.; 3];
                for x in &mut n { *x = r.u16()? as i16 as f32 / 32767.; }
                let uv = r.floats()?;
                good(&uv)?;
                p.dots.push(Dot { p: at, n, uv, light: r.u8()? as f32 / 255., lamp: r.u8()? });
            }
            for _ in 0..r.count(4)? { p.index.push(r.u32()?); }
            if p.index.len() % 3 != 0 || p.index.iter().any(|&i| i as usize >= p.dots.len()) { return Err("a triangle without its corners".into()); }
            c.piles.push(p);
        }
        if c.wheels.len() != 4 { return Err(format!("{} wheels instead of 4", c.wheels.len())); }
        if r.left() > 0 { return Err("something stands behind the end".into()); }
        Ok(c)
    }

    /// Triangles that lie on one another flicker. Drawn twice the same way: one goes. The back of a painted sheet in another colour: it goes, it is only seen from the inside
    fn alone(&mut self) {
        type Place = [[u32; 3]; 3];
        let round = |p: [f32; 3]| p.map(|x| ((x * 2000.).round() as i32) as u32);
        let place = |p: &Pile, t: &[u32]| -> (Place, bool) { let q = [0, 1, 2].map(|k| round(p.dots[t[k] as usize].p)); let least = (0..3).min_by_key(|&i| q[i]).unwrap(); let (b, c) = (q[(least + 1) % 3], q[(least + 2) % 3]); ([q[least], b.min(c), b.max(c)], b < c) };
        let mut paint = std::collections::HashSet::new();
        for p in self.piles.iter().filter(|p| self.surfaces[p.surface as usize].kind == Kind::Paint) { for t in p.index.chunks_exact(3) { paint.insert((p.wheel, place(p, t))); } }
        let mut seen = std::collections::HashSet::new();
        for p in &mut self.piles {
            let kind = self.surfaces[p.surface as usize].kind;
            let mut o = vec![];
            for t in p.index.chunks_exact(3) {
                let (at, way) = place(p, t);
                if !seen.insert((p.surface, p.wheel, at, way)) || matches!(kind, Kind::Gloss | Kind::Chassis | Kind::Trim) && paint.contains(&(p.wheel, (at, !way))) { continue; }
                o.extend_from_slice(t);
            }
            p.index = o;
        }
        self.piles.retain(|p| !p.index.is_empty());
    }

    /// Joins surfaces that look nearly the same until there are few enough. The cabin gives way first: its pictures, then its colours; then the smallest pictures outside
    pub fn squeeze(&mut self) {
        self.alone();
        let (mut cabin, mut out) = (0.004, 0.004);
        self.join(cabin, out);
        while self.surfaces.len() > MOST && out < 2. {
            let mut size = vec![0f32; self.surfaces.len()];
            for p in &self.piles { for t in p.index.chunks_exact(3) { let [a, b, c] = [0, 1, 2].map(|k| p.dots[t[k] as usize].p); let f = face(a, b, c); size[p.surface as usize] += along(f, f).sqrt(); } }
            let least = |inside: bool| (0..size.len()).filter(|&i| { let s = &self.surfaces[i]; s.inside == inside && s.picture.is_some() && matches!(s.kind, Kind::Chassis | Kind::Gloss) }).min_by(|&a, &b| size[a].total_cmp(&size[b]));
            let next = if out < 0.01 { out *= 2.; None } else if let Some(i) = least(true) { Some(i) } else if cabin < 0.2 { cabin *= 2.; None } else if let Some(i) = least(false) { Some(i) } else { out *= 2.; cabin *= 2.; None };
            if let Some(i) = next {
                let s = &mut self.surfaces[i];
                s.colour = pic::middle(&self.pictures[s.picture.unwrap() as usize]);
                s.picture = None;
            }
            self.join(cabin, out);
        }
        // pictures nobody uses any more
        let used: Vec<u32> = (0..self.pictures.len() as u32).filter(|i| self.surfaces.iter().any(|s| s.picture == Some(*i))).collect();
        for s in &mut self.surfaces { s.picture = s.picture.and_then(|p| used.iter().position(|u| *u == p)).map(|i| i as u32); }
        self.pictures = used.iter().map(|&i| std::mem::take(&mut self.pictures[i as usize])).collect();
    }
    fn join(&mut self, cabin: f32, out: f32) {
        let mut kept: Vec<Surface> = vec![];
        let to: Vec<u32> = self.surfaces.iter().map(|s| {
            let near = if s.inside { cabin } else { out };
            let alike = |k: &Surface| {
                let c: f32 = (0..3).map(|i| (k.colour[i].max(0.).sqrt() - s.colour[i].max(0.).sqrt()).powi(2)).sum();
                k.kind == s.kind && k.inside == s.inside && k.picture == s.picture && (s.picture.is_some() || c < near) && (k.reflect - s.reflect).abs() < 0.15 + near && (k.f0 - s.f0).abs() < 0.15 + near && (k.spec - s.spec).abs() < 0.1 + near
            };
            kept.iter().position(alike).unwrap_or_else(|| { kept.push(s.clone()); kept.len() - 1 }) as u32
        }).collect();
        self.surfaces = kept;
        let mut piles: Vec<Pile> = vec![];
        for mut p in std::mem::take(&mut self.piles) {
            p.surface = to[p.surface as usize];
            match piles.iter_mut().find(|q| (q.surface, q.wheel) == (p.surface, p.wheel)) {
                Some(q) => { let n = q.dots.len() as u32; q.dots.append(&mut p.dots); q.index.extend(p.index.iter().map(|i| i + n)); }
                None => piles.push(p),
            }
        }
        self.piles = piles;
    }

    /// A simple body for the shadow, when the game has none: points on a grid of `step` metres, triangles that fall flat are gone
    pub fn throw_shadow(&mut self, step: f32) {
        let mut seen = std::collections::HashSet::new();
        for p in self.piles.iter().filter(|p| p.wheel < 0) {
            let s = &self.surfaces[p.surface as usize];
            if s.inside || matches!(s.kind, Kind::Glass | Kind::Decal) { continue; }
            for t in p.index.chunks_exact(3) {
                let g = [0, 1, 2].map(|k| p.dots[t[k] as usize].p.map(|x| (x / step).round() as i32));
                if g[0] == g[1] || g[1] == g[2] || g[0] == g[2] { continue; }
                let mut key = g;
                key.sort();
                if seen.insert(key) { for q in g { self.shade.extend(q.map(|x| x as f32 * step)); } }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    pub fn small() -> Car {
        let mut c = Car { name: "Test".into(), from: "nowhere".into(), like: 62, paints: vec![([0.5, 0.1, 0.], true)], pipes: vec![[0.4, 0., -2.]], pictures: vec![pic::Pic::plain(8, 8, [10, 20, 30, 255]).dds(false)], ..Default::default() };
        for (x, z) in [(0.7, 1.3), (-0.7, 1.3), (0.7, -1.2), (-0.7, -1.2)] { c.wheels.push(([x, 0.3, z], 0.3)); }
        c.surfaces.push(Surface { name: "x".into(), kind: Kind::Chassis, inside: false, picture: Some(0), colour: [0.1; 3], spec: 0.1, power: 9., reflect: 0., f0: 0. });
        let d = |x, y| Dot { p: [x, y, 0.], n: [0., 0., 1.], uv: [x, y], light: 1., lamp: 24 };
        c.piles.push(Pile { surface: 0, wheel: -1, dots: vec![d(0., 0.), d(1., 0.), d(0., 1.)], index: vec![0, 1, 2] });
        c
    }
    #[test]
    fn comes_back_as_it_was() { let c = small(); assert_eq!(Car::read(&c.bytes()).unwrap(), c); }
    #[test]
    fn damaged_files_give_a_message() {
        let b = small().bytes();
        for n in 0..b.len() { assert!(Car::read(&b[..n]).is_err(), "{n}"); let mut c = b.clone(); c[n] ^= 0xFF; let _ = Car::read(&c); }
    }
    #[test]
    fn never_more_surfaces_than_there_is_room_for() {
        let mut c = small();
        for i in 0..200 { let s = Surface { colour: [i as f32 / 200., (i * 7 % 200) as f32 / 200., 0.5], picture: None, ..c.surfaces[0].clone() }; c.surfaces.push(s); let mut p = c.piles[0].clone(); p.surface = i + 1; c.piles.push(p); }
        let n = c.triangles(); c.squeeze(); assert!(c.surfaces.len() <= MOST); assert_eq!(c.triangles(), n); Car::read(&c.bytes()).unwrap();
    }
    #[test]
    fn twins_go() {
        let mut c = small(); let i = c.piles[0].surface as usize; c.surfaces[i].kind = Kind::Paint; let n = c.triangles(); c.alone(); let least = c.triangles();
        let twice = c.piles[0].clone(); c.piles.push(twice); c.alone(); assert_eq!(c.triangles(), least); assert!(least <= n);
        // the back of a painted sheet, in a colour of its own
        let mut back = c.piles[0].clone(); for t in back.index.chunks_exact_mut(3) { t.swap(1, 2); }
        c.surfaces.push(Surface { name: "back".into(), kind: Kind::Gloss, inside: false, picture: None, colour: [0.; 3], spec: 0., power: 1., reflect: 0., f0: 0. }); back.surface = c.surfaces.len() as u32 - 1; c.piles.push(back);
        c.alone(); assert_eq!(c.triangles(), least);
    }
}
