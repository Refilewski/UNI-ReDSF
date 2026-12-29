//! Assetto Corsa: the folder of a car, with its `.kn5`, `skins/` and `ui/ui_car.json`.
//! KN5 holds pictures, materials and a tree of shapes. The layout is known from the community's tools; everything here is written anew and was checked on two cars.
//! Its axes are ours (+x left, +y up, +z front), so nothing is mirrored.
use crate::{car::*, math::*, pic::Pic, read::{Big, Read}, Ask, Done, Res};
use std::{collections::{BTreeMap, HashMap}, fs, path::{Path, PathBuf}, rc::Rc};

struct Stuff { name: String, shader: String, blend: bool, holes: bool, numbers: HashMap<String, f32>, pictures: HashMap<String, String> }
impl Stuff {
    fn n(&self, k: &str, none: f32) -> f32 { self.numbers.get(k).copied().filter(|x| x.is_finite()).unwrap_or(none) }
    fn picture(&self) -> &str { self.pictures.get("txDiffuse").map_or("", |s| s) }
}
/// A shape where it stands in the car. path: the names above it, in small letters
struct Shape { path: String, stuff: usize, wheel: i8, dots: Vec<Dot>, index: Vec<u32> }
#[derive(Default)]
struct Model { pictures: HashMap<String, Vec<u8>>, stuff: Vec<Stuff>, shapes: Vec<Shape>, hubs: [Option<P>; 4] }

const HUBS: [&str; 4] = ["wheel_lf", "wheel_rf", "wheel_lr", "wheel_rr"];
/// Shapes that are only there at speed, from afar, after a crash or for the driver
const NOT: [&str; 9] = ["blur", "cockpit_lr", "steer_lr", "damage_glass", "cinture_on", "driver:", "collider", "ac_crew", "lod_"];

fn kn5(b: &[u8]) -> Res<Model> {
    let mut r = Read::new(b);
    if r.take(6)? != b"sc6969" { return Err("not a KN5 file, or an encrypted one".into()); }
    let version = r.u32()?;
    if !(3..=6).contains(&version) { return Err(format!("KN5 of version {version}")); }
    if version > 5 { r.u32()?; }
    let mut m = Model::default();
    for _ in 0..r.count(12)? { let kind = r.u32()?; if kind == 0 { continue; } let name = r.text()?; let n = r.count(1)?; m.pictures.insert(name.to_lowercase(), r.take(n)?.to_vec()); }
    for _ in 0..r.count(18)? {
        let (name, shader) = (r.text()?, r.text()?);
        let (blend, holes) = (r.u8()? != 0, r.u8()? != 0);
        if version > 4 { r.u32()?; }
        let mut s = Stuff { name, shader, blend, holes, numbers: HashMap::new(), pictures: HashMap::new() };
        for _ in 0..r.count(44)? { let k = r.text()?; s.numbers.insert(k, r.f32()?); r.take(36)?; }
        for _ in 0..r.count(12)? { let k = r.text()?; r.u32()?; s.pictures.insert(k, r.text()?.to_lowercase()); }
        m.stuff.push(s);
    }
    node(&mut r, &mut m, &STILL, "", -1, true, 0)?;
    if r.left() > 0 { return Err(format!("{} bytes behind the last shape", r.left())); }
    Ok(m)
}

fn node(r: &mut Read, m: &mut Model, over: &Turn, path: &str, wheel: i8, on: bool, deep: usize) -> Res<()> {
    if deep > 200 { return Err("a tree without an end".into()); }
    let kind = r.u32()?;
    let name = r.text()?;
    let low = name.to_lowercase();
    let kids = r.u32()? as usize;
    let mut on = r.u8()? != 0 && on && !NOT.iter().any(|n| low.contains(n));
    let path = format!("{path}/{low}");
    let (mut at, mut wheel) = (*over, wheel);
    match kind {
        1 => {
            at = then(&r.floats()?, over);
            if let Some(i) = HUBS.iter().position(|h| *h == low) { wheel = i as i8; m.hubs[i] = Some([at[12], at[13], at[14]]); }
        }
        2 | 3 => {
            r.take(1)?;
            on &= r.u8()? != 0; // seen at all
            r.take(1)?;
            // moved by bones: the driver's hands and such. They stand as they are
            if kind == 3 { for _ in 0..r.count(68)? { r.text()?; r.take(64)?; } }
            let size = if kind == 3 { 76 } else { 44 };
            let mut dots = vec![];
            for _ in 0..r.count(size)? {
                let (p, n, uv) = (r.floats()?, r.floats()?, r.floats()?);
                r.take(size - 32)?;
                dots.push(Dot { p: point(&at, p), n: way(&at, n), uv, light: 1., lamp: 0 });
            }
            let mut index = vec![];
            for _ in 0..r.count(2)? { index.push(r.u16()? as u32); }
            let stuff = r.u32()? as usize;
            r.take(4)?;
            let near = r.f32()?;
            r.take(4)?;
            if kind == 2 { r.take(16)?; on &= r.u8()? != 0; }
            if index.len() % 3 != 0 || index.iter().any(|&i| i as usize >= dots.len()) { return Err(format!("{name}: a triangle without its corners")); }
            if stuff >= m.stuff.len() { return Err(format!("{name}: no material")); }
            if on && near <= 0. && !index.is_empty() && dots.iter().all(|d| d.p.iter().chain(&d.uv).all(|x| x.is_finite() && x.abs() < 500.)) {
                // a mirrored matrix turns the triangles inside out
                let same: f32 = index.chunks_exact(3).map(|t| { let [a, b, c] = [0, 1, 2].map(|k| &dots[t[k] as usize]); let f = face(a.p, b.p, c.p); along(f, a.n).signum() * along(f, f).sqrt() }).sum();
                if same < 0. { for t in index.chunks_exact_mut(3) { t.swap(1, 2); } }
                m.shapes.push(Shape { path: path.clone(), stuff, wheel, dots, index });
            }
        }
        k => return Err(format!("{name}: a node of an unknown kind ({k})")),
    }
    for _ in 0..kids { node(r, m, &at, &path, wheel, on, deep + 1)?; }
    Ok(())
}

/// The files of the car and of one of its skins; a skin replaces pictures by their names
struct Shelf<'a> { model: &'a HashMap<String, Vec<u8>>, skins: Vec<(String, HashMap<String, PathBuf>)>, known: HashMap<(String, usize), Option<Rc<Pic>>>, left: Vec<String> }
impl Shelf<'_> {
    fn get(&mut self, name: &str, skin: usize) -> Option<Rc<Pic>> {
        if name.is_empty() { return None; }
        let file = self.skins.get(skin).and_then(|s| s.1.get(name)).cloned();
        let key = (name.to_string(), if file.is_some() { skin } else { usize::MAX });
        if let Some(p) = self.known.get(&key) { return p.clone(); }
        let p = match &file { Some(f) => fs::read(f).map_err(|e| e.to_string()).and_then(|b| Pic::read(&b, name)), None => self.model.get(name).ok_or(format!("{name}: not there")).and_then(|b| Pic::read(b, name)) };
        let p = match p { Ok(p) => Some(Rc::new(p.within(4096))), Err(e) => { self.left.push(e); None } };
        if self.known.len() > 40 && file.is_some() { return p; }
        self.known.insert(key, p.clone());
        p
    }
}
fn skins(dir: &Path) -> Vec<(String, HashMap<String, PathBuf>)> {
    let mut all: Vec<_> = fs::read_dir(dir.join("skins")).into_iter().flatten().flatten().filter(|e| e.path().is_dir()).map(|e| (e.file_name().to_string_lossy().into_owned(), fs::read_dir(e.path()).into_iter().flatten().flatten().map(|f| (f.file_name().to_string_lossy().to_lowercase(), f.path())).collect())).collect();
    all.sort_by_key(|s: &(String, _)| s.0.to_lowercase());
    all
}

fn grey(c: P) -> f32 { (c[0] + c[1] + c[2]) / 3. }
/// How different two linear colours look on a screen
fn apart(a: P, b: P) -> f32 { far(a.map(screen), b.map(screen)) }
fn far(a: P, b: P) -> f32 { (0..3).map(|k| (a[k] - b[k]).abs()).fold(0., f32::max) }
/// The points of a picture that a material really shows, each as heavy as its triangle is large. Colours 0 to 1 as on a screen, with alpha
struct Seen { all: Vec<([f32; 4], f32)>, mean: [f32; 4], wide: [f32; 4] }
fn seen(p: &Pic, detail: Option<[f32; 3]>, shapes: &[&Shape]) -> Seen {
    let mut all = vec![];
    for s in shapes { for t in s.index.chunks_exact(3) {
        let [a, b, c] = [0, 1, 2].map(|k| &s.dots[t[k] as usize]);
        let f = face(a.p, b.p, c.p);
        let size = along(f, f).sqrt() / 8.;
        for w in [[1. / 3.; 3], [0.6, 0.2, 0.2], [0.2, 0.6, 0.2], [0.2, 0.2, 0.6]] {
            let uv = [0, 1].map(|k| a.uv[k] * w[0] + b.uv[k] * w[1] + c.uv[k] * w[2]);
            all.push((mixed(p.at(uv), detail), size));
        }
    } }
    let sum = all.iter().map(|a| a.1).sum::<f32>().max(1e-9);
    let mean = std::array::from_fn(|k| all.iter().map(|a| a.0[k] * a.1).sum::<f32>() / sum);
    let wide = std::array::from_fn(|k| (all.iter().map(|a| (a.0[k] - mean[k]).powi(2) * a.1).sum::<f32>() / sum).sqrt());
    Seen { all, mean, wide }
}
/// As the shader of the game does it: where alpha is 0 the detail lies over the picture, where it is 1 not
fn mixed(c: [u8; 4], detail: Option<[f32; 3]>) -> [f32; 4] {
    let c = c.map(|x| x as f32 / 255.);
    match detail { Some(d) => [0, 1, 2, 3].map(|k| if k < 3 { c[k] * (d[k] + c[3] - d[k] * c[3]) } else { 1. }), None => c }
}
fn rgb(c: [f32; 4]) -> P { [c[0], c[1], c[2]] }

/// The colour of the paint: the brightest that a good part of the car has, so shadows painted into the picture do not count. Linear
fn coat(s: &Seen) -> P {
    // white stripes and black trims must not win over a colour: what has a colour counts more
    let weight = |c: P, w: f32| { let (hi, lo) = (c[0].max(c[1]).max(c[2]), c[0].min(c[1]).min(c[2])); if hi < 0.02 { 0. } else { w * (0.05 + (hi - lo) / hi) } };
    let mut l: Vec<(P, f32)> = s.all.iter().map(|a| (rgb(a.0), weight(rgb(a.0), a.1))).filter(|a| a.1 > 0.).collect();
    if l.is_empty() { return [0.005; 3]; }
    l.sort_by(|a, b| grey(b.0).total_cmp(&grey(a.0)));
    let all: f32 = l.iter().map(|a| a.1).sum();
    let (mut from, mut got, mut sum) = (0., 0., [0f32; 3]);
    for (c, w) in l { from += w; if from < all * 0.02 { continue; } if from > all * 0.3 && got > 0. { break; } got += w; for k in 0..3 { sum[k] += c[k] * w; } }
    sum.map(|x| linear(x / got.max(1e-9)))
}
/// A colour on the car as paint in a certain light. Gives how much light and how much of it is paint, and what is left over
fn split(c: P, coat: P) -> (f32, f32, f32) {
    let c = c.map(linear);
    let own = along(c, coat) / along(coat, coat).max(1e-9);
    let (as_paint, as_grey) = (far(c, coat.map(|x| x * own)), far(c, [grey(c); 3]));
    if as_paint <= as_grey + 0.01 { (own, 1., as_paint) } else { (grey(c), 0., as_grey) }
}

const CABIN: [&str; 16] = ["cockpit_hr", "steer_hr", "arrow_", "interior", "_i_", "seat", "dash", "console", "doorcard", "gauge", "pedal", "shifter", "trunk", "parcel", "enginebay", "carpet"];
const LAMPS: [&str; 8] = ["light", "lamp", "stop", "signal", "reflector", "indicator", "headl", "taill"];
/// The number for a lamp of ReDSF: what kind (5 bits) and which colour (3 bits)
fn lamp(c: P, at: P) -> u8 {
    let [r, g, b] = c;
    if r > 0.3 && g < 0.45 * r && b < 0.45 * r && at[2] < 0. { 24 } else if r > 0.4 && g > 0.3 * r && g < 0.8 * r && b < 0.4 * r { if at[0] > 0. { 4 | 1 << 5 } else { 5 | 1 << 5 } } else { 0 }
}

/// "name": "Nissan Skyline R31". Many of these files are no real JSON, so only this is looked for
fn title(t: &str) -> Option<String> { let t = &t[t.find("\"name\"")? + 6..]; let t = &t[t.find('"')? + 1..]; let n = t[..t.find('"')?].trim(); (!n.is_empty()).then(|| n.into()) }
fn model(dir: &Path) -> Option<PathBuf> {
    fs::read_dir(dir).ok()?.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("kn5")) && !p.file_stem().unwrap_or_default().to_string_lossy().to_lowercase().contains("collider")).max_by_key(|p| fs::metadata(p).map_or(0, |m| m.len()))
}
fn zip(path: &Path) -> Option<Big> { if !path.is_file() || !path.extension().is_some_and(|e| e.eq_ignore_ascii_case("zip")) { return None; } let z = Big::open(path).ok()?; if z.files.keys().any(|n| n.to_lowercase().ends_with(".kn5")) { Some(z) } else { None } }
/// Its files, for as long as they are needed, in a folder of ours
fn unpacked(path: &Path, z: &Big, ask: &Ask) -> Res<Done> {
    let dir = std::env::temp_dir().join(format!("uni-redsf-{}", std::process::id()));
    let done = (|| {
        let bad = |e: std::io::Error| format!("{}: {e}", dir.display());
        // the folder with the largest model in it
        let main = z.files.iter().filter(|f| f.0.to_lowercase().ends_with(".kn5")).max_by_key(|f| f.1.3).map(|f| f.0.clone()).ok_or("no .kn5 in it")?;
        let top = main.rfind(['/', '\\']).map_or("", |i| &main[..i + 1]);
        let home = dir.join(path.file_stem().unwrap_or_default());
        for n in z.files.keys().filter(|n| n.starts_with(top) && !n.ends_with(['/', '\\'])) {
            let low = n[top.len()..].to_lowercase();
            // a name must not lead out of the folder
            if n[top.len()..].split(['/', '\\']).any(|p| p.is_empty() || p == ".." || p.contains(':')) || !(*n == main || ["skins", "ui", "data"].iter().any(|d| low.starts_with(d))) || low.ends_with(".bank") { continue; }
            let to = home.join(&n[top.len()..]);
            fs::create_dir_all(to.parent().unwrap()).map_err(bad)?;
            fs::write(&to, z.get(n)?).map_err(bad)?;
        }
        read(&home, ask)
    })();
    let _ = fs::remove_dir_all(&dir);
    done
}
pub fn is(path: &Path) -> bool { zip(path).is_some() || path.extension().is_some_and(|e| e.eq_ignore_ascii_case("kn5")) || path.is_dir() && model(path).is_some() }

pub fn read(path: &Path, ask: &Ask) -> Res<Done> {
    if let Some(z) = zip(path) { return unpacked(path, &z, ask); }
    let (file, dir) = if path.is_dir() { (model(path).ok_or("no .kn5 in this folder")?, path.to_path_buf()) } else { (path.to_path_buf(), path.parent().unwrap_or(Path::new(".")).to_path_buf()) };
    let m = kn5(&fs::read(&file).map_err(|e| format!("{}: {e}", file.display()))?)?;
    let name = ask.name.clone().or_else(|| fs::read(dir.join("ui/ui_car.json")).ok().and_then(|b| title(&String::from_utf8_lossy(&b)))).unwrap_or_else(|| file.file_stem().unwrap_or_default().to_string_lossy().replace('_', " "));
    let mut shelf = Shelf { model: &m.pictures, skins: skins(&dir), known: HashMap::new(), left: vec![] };
    let car = build(&m, &mut shelf, ask, name)?;
    let mut left = shelf.left;
    left.sort();
    left.dedup();
    Ok(Done { car, left, specs: crate::specs::assetto(&dir) })
}

fn build(m: &Model, shelf: &mut Shelf, ask: &Ask, name: String) -> Res<Car> {
    let mut car = Car { name, from: "Assetto Corsa".into(), ..Default::default() };
    for (i, h) in m.hubs.iter().enumerate() {
        let h = h.ok_or_else(|| format!("no {} in this car", HUBS[i].to_uppercase()))?;
        let r = m.shapes.iter().filter(|s| s.wheel == i as i8).flat_map(|s| &s.dots).map(|d| (d.p[1] - h[1]).hypot(d.p[2] - h[2])).fold(0., f32::max);
        car.wheels.push((h, r));
    }
    let of = |i: usize| -> Vec<&Shape> { m.shapes.iter().filter(|s| s.stuff == i).collect() };
    let size = |l: &[&Shape]| -> f32 { l.iter().flat_map(|s| s.index.chunks_exact(3).map(|t| { let f = face(s.dots[t[0] as usize].p, s.dots[t[1] as usize].p, s.dots[t[2] as usize].p); along(f, f).sqrt() / 2. })).sum() };

    // ---- which material is the paint: a large, mirroring one outside whose pictures the skins replace
    let detail = |s: &Stuff| (s.n("useDetail", 0.) > 0.5).then(|| s.pictures.get("txDetail").cloned()).flatten();
    let score = |i: usize| -> f32 {
        let (s, l) = (&m.stuff[i], of(i));
        if s.blend || l.iter().all(|s| s.wheel >= 0 || CABIN.iter().any(|c| s.path.contains(c))) { return 0.; }
        let own = |n: &str| shelf.skins.iter().filter(|k| k.1.contains_key(n)).count() as f32;
        let named = ["paint", "body", "skin", "livery"].iter().any(|w| s.name.to_lowercase().contains(w) || s.picture().contains(w)) as i32 as f32;
        size(&l) * s.n("fresnelMaxLevel", 0.).clamp(0.02, 0.6) * (1. + 4. * (own(s.picture()) + detail(s).map_or(0., |d| own(&d))).min(1.)) * (1. + named) * if s.shader.contains("MultiMap") { 2. } else { 1. }
    };
    let main = (0..m.stuff.len()).max_by(|&a, &b| score(a).total_cmp(&score(b))).filter(|&i| score(i) > 0.).ok_or("nothing that looks like paint")?;
    let twin = |i: usize| i != main && m.stuff[i].shader == m.stuff[main].shader && m.stuff[i].picture() == m.stuff[main].picture();
    let view = |shelf: &mut Shelf, i: usize, skin: usize| -> Option<Seen> {
        let s = &m.stuff[i];
        let d = detail(s).and_then(|d| shelf.get(&d, skin)).map(|p| { let mut t = [0f64; 3]; for c in &p.px { for k in 0..3 { t[k] += c[k] as f64; } } t.map(|x| (x / p.px.len() as f64 / 255.) as f32) });
        shelf.get(s.picture(), skin).map(|p| seen(&p, d, &of(i)))
    };
    let many = shelf.skins.len().max(1);
    let coats: Vec<P> = (0..many).map(|k| view(shelf, main, k).map_or([0.3, 0.02, 0.02], |s| coat(&s))).collect();
    let lower: Vec<P> = match (0..m.stuff.len()).find(|&i| twin(i)) { Some(i) => (0..many).map(|k| view(shelf, i, k).map_or(coats[k], |s| coat(&s))).collect(), None => coats.clone() };
    // the skin the car comes with: the one asked for, else one with a real colour all over, because there paint and white stripes can be told apart
    let vivid = |c: P| { let (hi, lo) = (c[0].max(c[1]).max(c[2]), c[0].min(c[1]).min(c[2])); (hi - lo) / hi.max(1e-6) };
    let skin = match &ask.skin {
        Some(n) => shelf.skins.iter().position(|s| s.0.eq_ignore_ascii_case(n)).ok_or_else(|| format!("no skin {n}. There are: {}", shelf.skins.iter().map(|s| s.0.as_str()).collect::<Vec<_>>().join(", ")))?,
        None => (0..many).max_by(|&a, &b| { let f = |k: usize| vivid(coats[k]).min(0.6) - if apart(coats[k], lower[k]) > 0.06 { 1. } else { 0. }; f(a).total_cmp(&f(b)).then(b.cmp(&a)) }).unwrap_or(0),
    };
    for k in std::iter::once(skin).chain(0..many) { let c = coats[k]; if !car.paints.iter().any(|p| apart(p.0, c) < 0.02) { car.paints.push((c, grey(c) < 0.6 && vivid(c) > 0.15)); } }

    // ---- every material becomes a surface
    let mut made: BTreeMap<(String, Vec<u8>, bool), u32> = BTreeMap::new();
    for i in 0..m.stuff.len() {
        let s = &m.stuff[i];
        let all = of(i);
        if all.is_empty() { continue; }
        for inside in [false, true] {
            let shapes: Vec<&Shape> = all.iter().copied().filter(|q| (q.wheel < 0 && CABIN.iter().any(|c| q.path.contains(c))) == inside).collect();
            if shapes.is_empty() { continue; }
            let turns = shapes.iter().any(|q| q.wheel >= 0);
            let tone = detail(s).and_then(|d| shelf.get(&d, skin)).map(|p| { let mut t = [0f64; 3]; for c in &p.px { for k in 0..3 { t[k] += c[k] as f64; } } t.map(|x| (x / p.px.len() as f64 / 255.) as f32) });
            let pic = shelf.get(s.picture(), skin).unwrap_or_else(|| Rc::new(Pic { w: 1, h: 1, px: vec![[90, 90, 90, 255]] }));
            let v = seen(&pic, tone, &shapes);
            let words = format!("{} {} {}", s.name.to_lowercase(), s.picture(), shapes.iter().map(|q| q.path.as_str()).collect::<String>());
            let has = |l: &[&str]| l.iter().any(|w| words.contains(w));
            let (most, least, strong, power) = (s.n("fresnelMaxLevel", 0.), s.n("fresnelC", 0.), s.n("ksSpecular", 0.), s.n("ksSpecularEXP", 10.));
            let lit = s.n("ksAmbient", 0.5) + s.n("ksDiffuse", 0.5);
            let bright = lit.clamp(0.01, 1.).sqrt(); // the game adds light and reflections on top, so not all of the way down
            let (alpha, spread) = (v.mean[3], v.wide[3]);
            let clear = s.blend && tone.is_none() && !(alpha > 0.93 && spread < 0.1);
            let lights = !inside && !turns && has(&LAMPS);
            let red = v.mean[0] > 0.25 && v.mean[1] < 0.6 * v.mean[0];
            let paint = i == main || twin(i) && apart(lower[skin], coats[skin]) < 0.06;

            let mut q = Surface { name: s.name.clone(), kind: Kind::Chassis, inside, picture: None, colour: [0.; 3], spec: (strong * 0.2).clamp(0., 0.12), power: power.clamp(4., 200.), reflect: 0., f0: 0. };
            let mut keep_alpha = false;
            let mut change: Box<dyn Fn([u8; 4]) -> [u8; 4]> = Box::new(move |c| { let c = mixed(c, tone); [0, 1, 2, 3].map(|k| if k < 3 { (c[k] * bright * 255.).round() as u8 } else { 255 }) });
            if paint {
                let coat = coats[skin];
                let odd: f32 = v.all.iter().map(|a| if split(rgb(a.0), coat).2 > 0.08 { a.1 } else { 0. }).sum::<f32>() / v.all.iter().map(|a| a.1).sum::<f32>().max(1e-9);
                if odd < 0.08 {
                    (q.kind, q.colour, q.spec, q.power) = (Kind::Paint, [1.; 3], 1., 1500.);
                    change = Box::new(move |c| { let (light, part, _) = split(rgb(mixed(c, tone)), coat); [(screen(light) * 255.).round() as u8, 255, (part * 255.) as u8, 255] });
                } else {
                    // more than one colour: the picture stays as it is, and the paints of the menu change nothing
                    (q.kind, q.spec, q.power, q.reflect, q.f0) = (Kind::Gloss, 0.8, 400., 1., 0.05);
                    shelf.left.push(format!("{}: a livery of several colours, so its paint cannot be changed in the menu", s.name));
                }
            } else if clear && !(lights && red && alpha > 0.5) {
                if spread > 0.1 || s.holes { q.kind = Kind::Decal; keep_alpha = true; } else { q.kind = Kind::Glass; q.colour = [linear(grey(rgb(v.mean))).clamp(0.004, 0.2), (most * 1.5).clamp(0.3, 0.9), (alpha * 0.9).clamp(0.06, 0.95)]; q.spec = 0.; q.power = 1.; }
            } else if s.holes && spread > 0.05 { q.kind = Kind::Decal; keep_alpha = true; }
            else if s.shader == "ksTyres" || turns && has(&["tyre", "tire", "sidewall", "tread", "ad08", "advan"]) { (q.kind, q.spec, q.power) = (Kind::Tyre, 0.3, 14.); }
            else if lights { (q.kind, q.spec, q.power, q.reflect, q.f0) = (Kind::Lights, 0.8, 300., 0.5, 0.05); }
            else if most >= 0.8 || !inside && most >= 0.4 && lit <= 0.5 && tone.is_none_or(|t| grey(t) > 0.1) || has(&["chrome"]) && most >= 0.1 && grey(rgb(v.mean)) > 0.1 { (q.kind, q.spec, q.power, q.reflect, q.f0) = (Kind::Chrome, 1., 150., 1., 1.); }
            else if most >= 0.04 && !inside { (q.kind, q.spec, q.reflect, q.f0) = (Kind::Gloss, 0.4, (most * 1.5).min(1.), least.clamp(0.03, 0.3)); }
            else if turns && grey(rgb(v.mean)) > 0.12 { (q.kind, q.spec, q.power, q.reflect, q.f0) = (Kind::Gloss, 0.4, 60., 0.3, 0.15); }

            if q.kind == Kind::Chrome { q.colour = [0.62 + 0.2 * v.mean[0], 0.62 + 0.2 * v.mean[1], 0.63 + 0.2 * v.mean[2]]; }
            else if q.kind != Kind::Glass {
                let flat = v.wide[..3].iter().all(|w| *w < 0.03) && !keep_alpha;
                if flat && q.kind != Kind::Paint { q.colour = rgb(v.mean).map(|x| linear(x * bright)); }
                else if !(flat && q.kind == Kind::Paint && split(rgb(v.mean), coats[skin]).1 > 0.5 && far(rgb(v.mean).map(linear), coats[skin]) < 0.02) {
                    let limit = if i == main { 4096 } else if q.kind == Kind::Lights || turns || !inside { 1024 } else { 512 };
                    let small = (*pic).clone().within(limit);
                    // the detail lies over the whole picture; behind clear parts the colour is black in the game's files, so alpha stays apart
                    let out = Pic { w: small.w, h: small.h, px: small.px.iter().map(|&c| { let mut o = change(c); if keep_alpha { o[3] = c[3]; } o }).collect() };
                    let d = out.dds(keep_alpha);
                    q.picture = Some(car.pictures.iter().position(|p| *p == d).unwrap_or_else(|| { car.pictures.push(d); car.pictures.len() - 1 }) as u32);
                }
            }
            let key = (format!("{:?}{:?}", q.kind, q.picture), [q.colour.to_vec(), vec![q.spec, q.power, q.reflect, q.f0]].concat().iter().flat_map(|x| x.to_le_bytes()).collect(), inside);
            let n = *made.entry(key).or_insert_with(|| { car.surfaces.push(q.clone()); car.surfaces.len() as u32 - 1 });
            for g in &shapes {
                let mut p = Pile { surface: n, wheel: g.wheel, dots: vec![], index: vec![] };
                let mut known: HashMap<(u32, u8), u32> = HashMap::new();
                for t in g.index.chunks_exact(3) {
                    let d = [0, 1, 2].map(|k| g.dots[t[k] as usize]);
                    let mid = |f: fn(&Dot, usize) -> f32, k: usize| (f(&d[0], k) + f(&d[1], k) + f(&d[2], k)) / 3.;
                    let l = if q.kind == Kind::Lights { lamp(rgb(mixed(pic.at([mid(|d, k| d.uv[k], 0), mid(|d, k| d.uv[k], 1)]), tone)), [mid(|d, k| d.p[k], 0), 0., mid(|d, k| d.p[k], 2)]) } else { 0 };
                    for k in 0..3 { p.index.push(*known.entry((t[k], l)).or_insert_with(|| { p.dots.push(Dot { lamp: l, ..d[k] }); p.dots.len() as u32 - 1 })); }
                }
                car.piles.push(p);
            }
        }
    }
    let before = car.surfaces.len();
    car.squeeze();
    if before > MOST { shelf.left.push(format!("{before} materials became {}: small ones lost their pictures or took the colour of others", car.surfaces.len())); }
    car.throw_shadow(0.07);
    Ok(car)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn paint_and_stripes() {
        let red = [0.5, 0.01, 0.01];
        let on = |l: f32| red.map(|x| screen(x * l));
        let (l, p, rest) = split(on(0.5), red); assert!((l - 0.5).abs() < 0.02 && p == 1. && rest < 0.01);
        let (l, p, _) = split([1.; 3], red); assert!(l > 0.99 && p == 0.);
        assert!(split([0., 0., 1.], red).2 > 0.3);
    }
    #[test]
    fn names() { assert_eq!(title("{\n \"name\" : \"Ford X\",\n \"brand\": \"Ford\"").as_deref(), Some("Ford X")); assert_eq!(title("{}"), None); }
    #[test]
    fn lamps() { assert_eq!((lamp([0.8, 0.1, 0.1], [1., 0., -2.]), lamp([0.8, 0.1, 0.1], [1., 0., 2.]), lamp([0.9, 0.5, 0.1], [-1., 0., 2.]), lamp([0.9; 3], [1., 0., 2.])), (24, 0, 37, 0)); }
    #[test]
    fn rubbish() { assert!(kn5(b"").is_err()); assert!(kn5(b"sc6969\x05\0\0\0\xff\xff\xff\xff").is_err()); }
    /// A whole car, when there is one here: REDSF_AC_CAR=folder
    #[test]
    fn a_real_car() {
        let Some(f) = std::env::var_os("REDSF_AC_CAR") else { return };
        let d = read(Path::new(&f), &Ask::default()).unwrap(); let c = Car::read(&d.car.bytes()).unwrap(); assert_eq!(c.triangles(), d.car.triangles()); assert!(c.surfaces.len() <= MOST);
        let b = fs::read(model(Path::new(&f)).unwrap()).unwrap(); for n in (0..b.len()).step_by(b.len() / 60) { assert!(kn5(&b[..n]).is_err()); }
    }
    #[test]
    fn zips_that_are_no_car() {
        let f = std::env::temp_dir().join(format!("uni-redsf-ac-{}.zip", std::process::id()));
        for b in [&b"PK\x05\x06\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0"[..], b"PK", b"no zip at all", b""] { fs::write(&f, b).unwrap(); assert!(!is(&f) || read(&f, &Ask::default()).is_err()); }
        fs::remove_file(f).unwrap();
    }
}
