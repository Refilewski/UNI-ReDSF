//! A car somebody made: `.obj` with its `.mtl` out of Blender or any other program. docs/own-car.md says how to name things.
//! +y up, front at +z, left side at +x, metres: that is what Blender writes with its usual settings when the car looks at you in the front view
use crate::{car::*, math::*, pic::Pic, Ask, Done, Res};
use std::{collections::{BTreeMap, HashMap}, fs, path::Path};

#[derive(Clone, Default)]
struct Stuff { colour: [f32; 3], picture: Option<String> }
/// The kind of a surface and of its lamp by the beginning of its name
fn kind(name: &str) -> (Kind, u8) {
    let n = name.to_lowercase();
    let starts = |s: &str| n.starts_with(s);
    if starts("paint") { (Kind::Paint, 0) } else if starts("glass") { (Kind::Glass, 0) } else if starts("tyre") || starts("tire") { (Kind::Tyre, 0) } else if starts("chrome") { (Kind::Chrome, 0) } else if starts("gloss") { (Kind::Gloss, 0) } else if starts("decal") { (Kind::Decal, 0) }
    else if starts("light") { (Kind::Lights, if starts("light_tail") { 24 } else if starts("light_left") { 4 | 1 << 5 } else if starts("light_right") { 5 | 1 << 5 } else if starts("light_reverse") { 8 | 3 << 5 } else { 0 }) } else { (Kind::Chassis, 0) }
}
fn stuff(t: &str) -> HashMap<String, Stuff> {
    let (mut l, mut now): (HashMap<String, Stuff>, String) = Default::default();
    for line in t.lines() {
        let (k, v) = line.trim().split_once(char::is_whitespace).unwrap_or((line.trim(), ""));
        let v = v.trim();
        match k {
            "newmtl" => { now = v.into(); l.insert(now.clone(), Stuff { colour: [0.3; 3], picture: None }); }
            "Kd" => if let (Some(s), Ok(c)) = (l.get_mut(&now), v.split_whitespace().map(str::parse).collect::<Result<Vec<f32>, _>>()) { if c.len() == 3 && c.iter().all(|x| x.is_finite()) { s.colour = [c[0], c[1], c[2]].map(|x| x.clamp(0., 1.)); } },
            "map_Kd" => if let Some(s) = l.get_mut(&now) { s.picture = Some(v.into()); },
            _ => {}
        }
    }
    l
}
const WHEELS: [&str; 4] = ["wheel_lf", "wheel_rf", "wheel_lr", "wheel_rr"];

pub fn is(path: &Path) -> bool { path.is_file() && path.extension().is_some_and(|e| e.eq_ignore_ascii_case("obj")) }
pub fn read(path: &Path, ask: &Ask) -> Res<Done> {
    let text = |p: &Path| fs::read(p).map(|b| String::from_utf8_lossy(&b).into_owned()).map_err(|e| format!("{}: {e}", p.display()));
    let (t, home) = (text(path)?, path.parent().unwrap_or(Path::new("")));
    let (mut p, mut n, mut uv): (Vec<P>, Vec<P>, Vec<[f32; 2]>) = Default::default();
    let (mut wheel, mut material, mut known, mut left) = (-1i8, String::new(), HashMap::new(), vec![]);
    let mut piles: BTreeMap<(String, i8), Vec<[Dot; 3]>> = BTreeMap::new();
    let (mut pipes, mut pipe): (BTreeMap<String, Vec<P>>, Option<String>) = Default::default();
    for (at, line) in t.lines().enumerate() {
        let (k, v) = line.trim().split_once(char::is_whitespace).unwrap_or((line.trim(), ""));
        let wrong = || format!("line {}: not understood", at + 1);
        let floats = |least: usize| -> Res<Vec<f32>> { let l: Vec<f32> = v.split_whitespace().map(str::parse).collect::<Result<_, _>>().map_err(|_| wrong())?; if l.len() < least || l.iter().any(|x| !x.is_finite() || x.abs() > 900.) { return Err(wrong()); } Ok(l) };
        match k {
            "v" => { let l = floats(3)?; p.push([l[0], l[1], l[2]]); }
            "vn" => { let l = floats(3)?; n.push([l[0], l[1], l[2]]); }
            "vt" => { let l = floats(2)?; uv.push([l[0], 1. - l[1]]); }
            "o" | "g" => { let v = v.trim().to_lowercase(); wheel = WHEELS.iter().position(|w| v.starts_with(w)).map_or(-1, |i| i as i8); pipe = v.starts_with("exhaust").then_some(v); }
            "usemtl" => material = v.trim().into(),
            "mtllib" => match text(&home.join(v.trim())) { Ok(t) => known.extend(stuff(&t)), Err(e) => left.push(format!("materials: {e}")) },
            "f" => {
                let find = |s: &str, n: usize| -> Res<Option<usize>> { if s.is_empty() { return Ok(None); } let i: i64 = s.parse().map_err(|_| wrong())?; let i = if i < 0 { n as i64 + i } else { i - 1 }; usize::try_from(i).ok().filter(|i| *i < n).map(Some).ok_or_else(wrong) };
                let mut l = vec![];
                for c in v.split_whitespace() { let mut q = c.split('/'); let mut next = || q.next().unwrap_or(""); l.push((find(next(), p.len())?.ok_or_else(wrong)?, find(next(), uv.len())?, find(next(), n.len())?)); }
                if l.len() < 3 { return Err(wrong()); }
                if let Some(e) = &pipe { pipes.entry(e.clone()).or_default().extend(l.iter().map(|c| p[c.0])); }
                let to = piles.entry((material.clone(), wheel)).or_default();
                for i in 1..l.len() - 1 {
                    let c = [l[0], l[i], l[i + 1]];
                    let flat = unit(face(p[c[0].0], p[c[1].0], p[c[2].0]));
                    to.push(c.map(|c| Dot { p: p[c.0], n: c.2.map_or(flat, |i| unit(n[i])), uv: c.1.map_or([0.; 2], |i| uv[i]), light: 1., lamp: kind(&material).1 }));
                }
            }
            _ => {}
        }
    }
    let mut car = Car { name: ask.name.clone().unwrap_or_else(|| path.file_stem().map_or("Car".into(), |s| s.to_string_lossy().into_owned())), from: "a model of its own".into(), ..Default::default() };
    for (i, w) in WHEELS.iter().enumerate() {
        let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
        for d in piles.iter().filter(|q| q.0.1 == i as i8).flat_map(|q| q.1).flatten() { for k in 0..3 { lo[k] = lo[k].min(d.p[k]); hi[k] = hi[k].max(d.p[k]); } }
        if lo[0] > hi[0] { return Err(format!("no object {w}. A car needs {}", WHEELS.join(", "))); }
        car.wheels.push(([0, 1, 2].map(|k| (lo[k] + hi[k]) / 2.), (hi[1] - lo[1]) / 2.));
    }
    let w: Vec<P> = car.wheels.iter().map(|w| w.0).collect();
    if w[0][0] <= w[1][0] || w[2][0] <= w[3][0] || w[0][2] <= w[2][2] || w[1][2] <= w[3][2] { return Err("the wheels stand the wrong way round: the front has to be at +z and the left side at +x (in Blender: the car looks at you in the front view)".into()); }
    let mut pictures: HashMap<(String, bool), Option<u32>> = HashMap::new();
    for ((name, wheel), l) in piles {
        let (k, _) = kind(&name);
        let s = known.get(&name).cloned().unwrap_or(Stuff { colour: [0.3; 3], picture: None });
        if k == Kind::Paint && !car.paints.iter().any(|p| p.0 == s.colour) { car.paints.push((s.colour, name.to_lowercase().contains("metal"))); }
        let picture = match (&s.picture, k) {
            (Some(f), Kind::Chassis | Kind::Gloss | Kind::Lights | Kind::Decal | Kind::Tyre | Kind::Chrome) => {
                let next = car.pictures.len() as u32;
                *pictures.entry((f.clone(), k == Kind::Decal)).or_insert_with(|| match fs::read(home.join(f)).map_err(|e| e.to_string()).and_then(|b| Pic::read(&b, f)) { Ok(q) => { car.pictures.push(q.within(2048).dds(k == Kind::Decal)); Some(next) } Err(e) => { left.push(format!("picture {f}: {e}")); None } })
            }
            (Some(f), _) => { left.push(format!("picture {f}: {name} takes none")); None }
            _ => None,
        };
        if k == Kind::Decal && picture.is_none() { left.push(format!("{name}: a decal without its picture")); continue; }
        let (colour, spec, power, reflect, f0) = match k { Kind::Paint => ([1.; 3], 1., 1500., 0., 0.), Kind::Glass => ([0.02, 0.9, 0.35], 0., 1., 0., 0.), Kind::Tyre => (s.colour, 0.4, 12., 0., 0.), Kind::Chrome => ([0.85, 0.86, 0.88], 1., 150., 1., 1.), Kind::Lights => (s.colour, 0.8, 300., 0.6, 0.05), Kind::Gloss => (s.colour, 0.6, 90., 0.4, 0.1), _ => (s.colour, 0.08, 30., 0., 0.) };
        let mut q = Pile { surface: car.surfaces.len() as u32, wheel, dots: vec![], index: vec![] };
        car.surfaces.push(Surface { inside: name.to_lowercase().contains("inside"), name, kind: k, picture, colour, spec, power, reflect, f0 });
        let mut seen: HashMap<[u32; 8], u32> = HashMap::new();
        for d in l.into_iter().flatten() { let key = [d.p[0], d.p[1], d.p[2], d.n[0], d.n[1], d.n[2], d.uv[0], d.uv[1]].map(f32::to_bits); q.index.push(*seen.entry(key).or_insert_with(|| { q.dots.push(d); q.dots.len() as u32 - 1 })); }
        car.piles.push(q);
    }
    if !car.piles.iter().any(|q| q.wheel < 0) { return Err("there are only wheels in it".into()); }
    for l in pipes.values() { let end = l.iter().fold(f32::MAX, |m, q| m.min(q[2])); let r: Vec<&P> = l.iter().filter(|q| q[2] < end + 0.02).collect(); car.pipes.push([0, 1, 2].map(|k| r.iter().map(|q| q[k]).sum::<f32>() / r.len() as f32)); }
    car.squeeze();
    car.throw_shadow(0.07);
    Ok(Done { car, left, specs: None })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn cube(o: &mut String, n: &mut usize, name: &str, material: &str, lo: P, hi: P) {
        *o += &format!("o {name}\nusemtl {material}\n");
        for i in 0..8 { let c = [0, 1, 2].map(|k| if i >> k & 1 == 1 { hi[k] } else { lo[k] }); *o += &format!("v {} {} {}\n", c[0], c[1], c[2]); }
        for f in [[0, 2, 3, 1], [4, 5, 7, 6], [0, 1, 5, 4], [2, 6, 7, 3], [0, 4, 6, 2], [1, 3, 7, 5]] { *o += &format!("f {} {} {} {}\n", f[0] + *n, f[1] + *n, f[2] + *n, f[3] + *n); }
        *n += 8;
    }
    pub fn small(turn: f32) -> String {
        let (mut o, mut n) = ("mtllib car.mtl\n".to_string(), 1);
        cube(&mut o, &mut n, "Body", "paint_metal", [-0.8, 0.2, -2.], [0.8, 1.3, 2.]); cube(&mut o, &mut n, "Lamp", "light_tail", [-0.7, 0.6, -2.05], [-0.4, 0.8, -2.]); cube(&mut o, &mut n, "Exhaust.001", "chrome", [0.4, 0.2, -2.1], [0.5, 0.3, -1.9]);
        for (w, x, z) in [("lf", 0.75, 1.3), ("rf", -0.75, 1.3), ("lr", 0.75, -1.3), ("rr", -0.75, -1.3)] { let (x, z) = (x * turn, z * turn); cube(&mut o, &mut n, &format!("Wheel_{w}"), "tyre", [x - 0.1, 0., z - 0.3], [x + 0.1, 0.6, z + 0.3]); }
        o
    }
    #[test]
    fn a_car_of_boxes() {
        let d = std::env::temp_dir().join(format!("uni-redsf-obj-{}", std::process::id())); fs::create_dir_all(&d).unwrap(); let f = d.join("My car.obj");
        fs::write(&f, small(1.)).unwrap(); fs::write(d.join("car.mtl"), "newmtl paint_metal\nKd 0.5 0.1 0.0\nnewmtl light_tail\nKd 0.4 0 0\n").unwrap();
        assert!(is(&f)); let r = read(&f, &Ask::default()).unwrap(); let c = Car::read(&r.car.bytes()).unwrap(); assert!(r.left.is_empty(), "{:?}", r.left);
        assert_eq!((c.name.as_str(), c.triangles(), c.paints.as_slice()), ("My car", 12 * 7, &[([0.5, 0.1, 0.], true)][..])); assert!((c.wheels[2].0[2] + 1.3).abs() < 1e-5 && (c.wheels[2].1 - 0.3).abs() < 1e-5); assert!((c.pipes[0][2] + 2.1).abs() < 1e-5);
        for q in &c.piles { if c.surfaces[q.surface as usize].kind == Kind::Lights { assert!(q.dots.iter().all(|d| d.lamp == 24)); } }
        fs::write(&f, small(-1.)).unwrap(); assert!(read(&f, &Ask::default()).err().unwrap().contains("wrong way"));
        for bad in ["v 1 2\n", "f 1 2 3\n", "v 0 0 0\nf 1/2 1 1\n", "v x 0 0\n", "", "f\n"] { fs::write(&f, bad).unwrap(); assert!(read(&f, &Ask::default()).is_err(), "{bad}"); }
        fs::remove_dir_all(d).unwrap();
    }
}
