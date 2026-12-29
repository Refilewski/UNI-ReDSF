//! BeamNG.drive: the zip or the folder of a mod, or of a car of the game (`content/vehicles/*.zip`). A car there is a tree of parts (`.jbeam`) that a
//! configuration (`.pc`) picks; each part names shapes (`.dae`), the points of the body with their weight, and pieces of the engine and the gearbox.
//! What the files mean was read in the game's own readable scripts (`lua/common/jbeam`, `lua/vehicle/powertrain`) and checked on its cars; everything here is written anew.
//! Its axes: +x left, -y front, +z up.
use crate::{car::*, dae, json::{self, V}, math::*, pic::Pic, read::Big, specs::{Drive, Specs}, Ask, Done, Res};
use std::{collections::{BTreeMap, HashMap, HashSet}, fs, path::{Path, PathBuf}, rc::Rc};

// ---------------------------------------------------------------- files
enum Place { Zip(Big), Folder(HashMap<String, PathBuf>) }
/// Where files are looked for, one place after the other: the mod first, then the game
struct Shelf(Vec<Place>);
impl Shelf {
    fn get(&self, n: &str) -> Res<Vec<u8>> { for p in &self.0 { match p { Place::Zip(z) if z.files.contains_key(n) => return z.get(n), Place::Folder(l) => if let Some(f) = l.get(n) { return fs::read(f).map_err(|e| format!("{n}: {e}")); }, _ => {} } } Err(format!("{n} is not there")) }
    fn begin(&self, n: &str) -> Res<Vec<u8>> { for p in &self.0 { if let Place::Zip(z) = p { if z.files.contains_key(n) { return z.begin(n, 1 << 18); } } } self.get(n) }
    fn has(&self, n: &str) -> bool { self.0.iter().any(|p| match p { Place::Zip(z) => z.files.contains_key(n), Place::Folder(l) => l.contains_key(n) }) }
    fn names(&self) -> Vec<&str> { let mut l: Vec<&str> = self.0.iter().flat_map(|p| match p { Place::Zip(z) => z.files.keys().map(|s| s.as_str()).collect::<Vec<_>>(), Place::Folder(l) => l.keys().map(|s| s.as_str()).collect() }).collect(); l.sort_unstable(); l.dedup(); l }
}
fn walk(dir: &Path, deep: usize, l: &mut Vec<PathBuf>) { if deep > 12 || l.len() > 100_000 { return; } for e in fs::read_dir(dir).into_iter().flatten().flatten() { let p = e.path(); if p.is_dir() { walk(&p, deep + 1, l); } else { l.push(p); } } }
/// A folder with `vehicles/` in it, or the folder of one car out of there. Every name begins with `vehicles/`
fn folder(dir: &Path) -> HashMap<String, PathBuf> {
    let mut l = vec![];
    walk(dir, 0, &mut l);
    let whole = fs::canonicalize(dir).unwrap_or(dir.into()).to_string_lossy().replace('\\', "/").to_lowercase();
    let above = whole.rfind("/vehicles/").map(|i| whole[i + 1..].to_string()).unwrap_or_else(|| if whole.ends_with("/vehicles") { "vehicles".into() } else { format!("vehicles/{}", whole.rsplit('/').next().unwrap_or("car")) });
    l.into_iter().filter_map(|p| { let n = p.strip_prefix(dir).ok()?.to_string_lossy().replace('\\', "/").to_lowercase(); let n = if n.starts_with("vehicles/") { n } else if let Some(i) = n.find("/vehicles/") { n[i + 1..].into() } else { format!("{above}/{n}") }; Some((n, p)) }).collect()
}
fn a_car<'a>(n: impl Iterator<Item = &'a String>) -> bool { let mut n = n; n.any(|n| n.starts_with("vehicles/") && n.ends_with(".jbeam") && !n.starts_with("vehicles/common/")) }
pub fn is(path: &Path) -> bool {
    if path.is_dir() { let mut l = vec![]; walk(path, 0, &mut l); return l.iter().any(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("jbeam"))); }
    path.extension().is_some_and(|e| e.eq_ignore_ascii_case("zip")) && Big::open(path).is_ok_and(|z| a_car(z.files.keys()))
}
/// A picture may lie with another car of the game
fn far(home: &Option<PathBuf>, n: &str) -> Option<Vec<u8>> { let d = n.strip_prefix("vehicles/")?.split_once('/')?.0; Big::open(&home.as_ref()?.join(format!("{d}.zip"))).ok()?.get(n).ok() }
/// `content/vehicles` of the game
fn game(path: &Path, ask: &Ask) -> Option<PathBuf> {
    let mut l: Vec<PathBuf> = vec![];
    if let Some(g) = &ask.game { l.extend([g.join("content/vehicles"), g.clone()]); }
    l.extend(path.parent().map(Path::to_path_buf));
    for d in ["C:/Program Files (x86)/Steam", "C:/Program Files/Steam", "D:/Steam", "D:/SteamLibrary", "E:/SteamLibrary"] { l.push(Path::new(d).join("steamapps/common/BeamNG.drive/content/vehicles")); }
    if let Some(h) = std::env::var_os("HOME") { l.push(Path::new(&h).join(".steam/steam/steamapps/common/BeamNG.drive/content/vehicles")); }
    l.into_iter().find(|p| p.join("common.zip").is_file())
}

// ---------------------------------------------------------------- parts
struct Part { name: String, v: V, dir: String }
/// The parts the car is made of, from the top down, each with what its place gives to it
struct Whole { parts: Vec<(Part, V)>, vars: HashMap<String, V>, bits: V, /* tables in files of their own */ files: HashMap<String, V> }
type Row = HashMap<String, V>;
fn bare(k: &str) -> &str { k.trim_start_matches('[').trim_end_matches(':').trim_end_matches(']') }
impl Whole {
    /// Names and sums become what they stand for
    fn real(&self, v: &V) -> V {
        match v {
            V::S(s) if s.starts_with("$=") => json::sum(&s[2..], &|k| self.known(k)).unwrap_or_default(),
            V::S(s) if s.starts_with('$') && s.len() > 1 && !s.starts_with("$+") && !s.starts_with("$*") => self.known(s),
            V::L(l) => V::L(l.iter().map(|v| self.real(v)).collect()),
            V::D(d) => V::D(d.iter().map(|(k, v)| (k.clone(), self.real(v))).collect()),
            v => v.clone(),
        }
    }
    fn known(&self, k: &str) -> V { if let Some(p) = k.strip_prefix("$components.") { return p.split('.').fold(&self.bits, |v, k| v.get(k)).clone(); } if let Some(f) = k.strip_prefix("include ") { return self.files.get(f).cloned().unwrap_or_default(); } self.vars.get(k).cloned().unwrap_or_default() }
    /// The rows of a table through all parts. What stands alone in braces holds for all rows after it, in the parts after it too
    fn rows(&self, table: &str) -> Vec<Row> {
        let (mut head, mut on, mut out): (Vec<String>, Row, Vec<Row>) = Default::default();
        for (p, slot) in &self.parts {
            let l = p.v.get(table).l();
            if l.is_empty() { continue; }
            let slot = self.real(slot);
            for (k, v) in slot.d() { on.insert(bare(k).into(), v.clone()); }
            for (i, r) in l.iter().enumerate() {
                match r {
                    V::L(c) if i == 0 && c.iter().all(|c| c.s().is_some()) => { let h: Vec<String> = c.iter().filter_map(|c| c.s()).map(|c| bare(c).into()).collect(); if !h.is_empty() { head = h; } }
                    V::L(c) => {
                        let mut row = on.clone();
                        for v in c.iter().skip(head.len()) { for (k, v) in v.d() { row.insert(bare(k).into(), self.real(v)); } }
                        // a short row may have its extras in the place of a column
                        for (k, v) in head.iter().zip(c) { row.insert(k.clone(), self.real(v)); }
                        if row.get("disable").is_some_and(|v| *v == V::B(true)) || out.len() > 500_000 { continue; }
                        out.push(row);
                    }
                    V::D(d) => for (k, v) in d { on.insert(bare(k).into(), self.real(v)); },
                    _ => {}
                }
            }
            for (k, _) in slot.d() { on.remove(bare(k)); }
        }
        out
    }
    /// What all parts say about one thing (an engine, a gearbox). `$*power` multiplies what was there, `$+power` adds
    fn thing(&self, name: &str) -> V {
        let mut o = V::D(vec![]);
        for (p, _) in &self.parts { for (k, v) in p.v.get(name).d() {
            let v = self.real(v);
            let own = k.strip_prefix("$*").or(k.strip_prefix("$+")).or(k.strip_prefix("$<")).or(k.strip_prefix("$>"));
            match (own, v.n()) {
                (Some(own), Some(x)) => { let old = o.get(own).n(); let y = match (old, &k[1..2]) { (Some(a), "*") => a * x, (Some(a), "+") => a + x, (Some(a), "<") => a.min(x), (Some(a), _) => a.max(x), (None, _) => continue }; o.put(own, V::N(y)); }
                _ => o.put(k, v),
            }
        } }
        o
    }
    fn word(&self, k: &str) -> Vec<(&str, &str)> { self.parts.iter().filter_map(|(p, _)| Some((p.v.get("slotType").s().or(p.v.get("slotType").l().first().and_then(V::s)).unwrap_or(""), p.v.get(k).s()?))).collect() }
}

/// Every part in the car's folder, then in the game's common one. Files that cannot be read are told
fn all_parts(shelf: &Shelf, dir: &str, left: &mut Vec<String>) -> HashMap<String, Part> {
    let mut o: HashMap<String, Part> = HashMap::new();
    for at in [format!("vehicles/{dir}/"), "vehicles/common/".into()] { for n in shelf.names() {
        if !n.starts_with(&at) || !n.ends_with(".jbeam") { continue; }
        match shelf.get(n).and_then(|b| json::read(&b)) {
            Ok(V::D(d)) => for (k, v) in d { o.entry(k.clone()).or_insert_with(|| Part { name: k, v, dir: n[..n.rfind('/').unwrap_or(0)].into() }); },
            Ok(_) => {}
            Err(e) => left.push(format!("{n}: {e}")),
        }
    } }
    o
}
/// The places in a part: name, what is in it unless something else is asked for, what it gives to that
fn places(p: &Part) -> Vec<(String, String, V)> {
    let l = if p.v.get("slots2").l().is_empty() { p.v.get("slots").l() } else { p.v.get("slots2").l() };
    let mut on = V::D(vec![]);
    let mut o = vec![];
    let head: Vec<&str> = l.first().map_or(vec![], |h| h.l().iter().filter_map(V::s).collect());
    let col = |n: &str| head.iter().position(|h| *h == n);
    let (Some(name), Some(first)) = (col("name").or(col("type")), col("default")) else { return o };
    for r in l.iter().skip(1) { match r {
        V::D(_) => on.over(r),
        V::L(c) => if let Some(n) = c.get(name).and_then(V::s) { let mut give = on.clone(); for v in c.iter().skip(head.len()) { give.over(v); } if let V::D(d) = &mut give { d.retain(|e| !matches!(e.0.as_str(), "coreSlot" | "variables")); } o.push((n.into(), c.get(first).and_then(V::s).unwrap_or("").into(), give)); },
        _ => {}
    } }
    o
}
/// `"$=include('some/curve.csv')"`: a table as text, its head in the first line
fn includes(v: &V, shelf: &Shelf, to: &mut HashMap<String, V>, left: &mut Vec<String>) {
    match v {
        V::S(s) if s.starts_with("$=") && s.contains("include(") => for p in s.split("include(").skip(1) {
            let Some(f) = p.split(['\'', '"']).nth(1) else { continue };
            if to.contains_key(f) { continue; }
            let n = f.trim_start_matches('/').to_lowercase();
            let t = if n.ends_with(".csv") { shelf.get(&n) } else { Err(format!("{f}: only .csv is read")) };
            to.insert(f.into(), match t { Ok(b) => V::L(String::from_utf8_lossy(&b).trim_start_matches('\u{feff}').lines().filter(|l| !l.trim().is_empty()).map(|l| V::L(l.split([',', ';', '\t']).map(|c| { let c = c.trim().trim_matches('"'); c.parse().map(V::N).unwrap_or_else(|_| V::S(c.into())) }).collect())).collect()), Err(e) => { left.push(e); V::Nil } });
        },
        V::L(l) => for v in l { includes(v, shelf, to, left); },
        V::D(d) => for (_, v) in d { includes(v, shelf, to, left); },
        _ => {}
    }
}
fn build(shelf: &Shelf, mut all: HashMap<String, Part>, root: &str, wish: &V, left: &mut Vec<String>) -> Res<Whole> {
    let mut w = Whole { parts: vec![], vars: HashMap::new(), bits: V::D(vec![]), files: HashMap::new() };
    fn add(all: &HashMap<String, Part>, name: &str, give: V, wish: &V, tree: &V, path: &str, deep: usize, l: &mut Vec<(String, V)>, left: &mut Vec<String>) {
        if deep > 40 || l.len() > 5000 { return; }
        let p = &all[name];
        l.push((name.into(), give.clone()));
        for (slot, first, more) in places(p) {
            let here = format!("{path}{slot}/");
            let parts = wish.get("parts");
            let own = tree.get("children").get(&slot);
            let asked = parts.get(&slot).s().or(parts.get(&here).s()).or(own.get("chosenPartName").s());
            let mut pick = match asked { Some("none" | "") => continue, Some(n) => n, None => first.as_str() };
            if !all.contains_key(pick) { if !pick.is_empty() { left.push(format!("the part {pick} is nowhere")); } pick = first.as_str(); }
            if !all.contains_key(pick) { continue; }
            let mut g = give.clone();
            g.over(&more);
            add(all, pick, g, wish, own, &here, deep + 1, l, left);
        }
    }
    let mut l = vec![];
    add(&all, root, V::D(vec![]), wish, wish.get("partsTree"), "/", 0, &mut l, left);
    // a part can stand in several places
    let mut count: HashMap<String, usize> = HashMap::new();
    for (n, _) in &l { *count.entry(n.clone()).or_default() += 1; }
    for (n, give) in l { let c = count.get_mut(&n).unwrap(); *c -= 1; let p = if *c == 0 { all.remove(&n).unwrap() } else { let p = &all[&n]; Part { name: p.name.clone(), v: p.v.clone(), dir: p.dir.clone() } }; w.parts.push((p, give)); }
    for (p, _) in &w.parts { includes(&p.v, shelf, &mut w.files, left); }
    let mut vars = HashMap::new();
    for r in w.rows("variables") { if let (Some(n), Some(v)) = (r.get("name").and_then(V::s), r.get("default")) { vars.insert(n.to_string(), v.clone()); } }
    // sums in the parts may have lost their names in `rows`, which knew none yet: names are taken as they stand
    for (p, _) in &w.parts { for r in p.v.get("variables").l() { if let [n, _, _, _, v, ..] = r.l() { if let Some(n) = n.s().filter(|n| n.starts_with('$')) { vars.insert(n.into(), v.clone()); } } } }
    for (k, v) in wish.get("vars").d() { vars.insert(k.clone(), if v.get("val").n().is_some() { v.get("val").clone() } else { v.clone() }); }
    w.vars = vars;
    let mut bits = V::D(vec![]);
    for (p, _) in &w.parts { let v = w.real(p.v.get("components")); bits.over(&v); }
    w.bits = bits;
    Ok(w)
}

// ---------------------------------------------------------------- where things stand
type D3 = [f64; 3];
fn moved(p: D3) -> Turn { let mut o = STILL; for k in 0..3 { o[12 + k] = p[k] as f32; } o }
/// First about y, then x, then z, all in the axes of the car
fn turned(r: D3) -> Turn { let [x, y, z] = r.map(|v| v as f32); then(&then(&dae::about([0., 1., 0.], y), &dae::about([1., 0., 0.], x)), &dae::about([0., 0., 1.], z)) }
/// nodeRotate, nodeOffset and nodeMove with their numbers, which a place gives to all that is in it. side: +1 left, -1 right, 0 in the middle
fn shift(r: &Row, side: f64) -> Turn {
    let mut m = STILL;
    for i in 0..=20 { for what in ["nodeRotate", "nodeOffset", "nodeMove"] {
        let mut both = [r.get(&format!("{what}{i}")), if i == 0 { r.get(what) } else { None }].into_iter().flatten();
        let Some((v, p)) = both.find_map(|v| v.xyz().map(|p| (v, p))) else { continue };
        let op = match what {
            "nodeRotate" => { let c = ["px", "py", "pz"].map(|k| v.get(k).n().unwrap_or(0.)); then(&then(&moved(c.map(|x| -x)), &turned(p)), &moved(c)) }
            "nodeOffset" => { if r.get("ignoreNodeOffset").is_some_and(V::yes) { continue; } moved([p[0] * side, p[1], p[2]]) }
            _ => moved(p),
        };
        m = then(&op, &m);
    } }
    m
}
fn side(x: f64) -> f64 { if x == 0. { 0. } else { x.signum() } }
fn xyz(r: &Row, k: &str) -> D3 { r.get(k).and_then(V::xyz).unwrap_or([0.; 3]) }
fn number(r: &Row, k: &str) -> Option<f64> { r.get(k).and_then(V::n) }
fn text<'a>(r: &'a Row, k: &str) -> &'a str { r.get(k).and_then(V::s).unwrap_or("") }
fn words(r: &Row, k: &str) -> Vec<String> { match r.get(k) { Some(V::S(s)) if !s.is_empty() => vec![s.clone()], Some(V::L(l)) => l.iter().filter_map(V::s).filter(|s| !s.is_empty()).map(String::from).collect(), _ => vec![] } }

struct Node { p: P, weight: f64 }
struct Wheel { name: String, at: P, radius: Option<f64>, groups: Vec<String>, weight: f64 }
struct Frame { nodes: HashMap<String, Node>, groups: HashSet<String>, wheels: Vec<Wheel> }
fn frame(w: &Whole) -> Frame {
    let mut f = Frame { nodes: HashMap::new(), groups: HashSet::new(), wheels: vec![] };
    for r in w.rows("nodes") {
        let (Some(x), Some(y), Some(z)) = (number(&r, "posX"), number(&r, "posY"), number(&r, "posZ")) else { continue };
        let p = point(&shift(&r, side(x)), [x as f32, y as f32, z as f32]);
        if p.iter().any(|x| !x.is_finite() || x.abs() > 100.) { continue; }
        f.groups.extend(words(&r, "group"));
        f.nodes.insert(text(&r, "id").into(), Node { p, weight: number(&r, "nodeWeight").filter(|x| *x >= 0.).unwrap_or(25.) });
    }
    for table in ["pressureWheels", "wheels", "monoHubWheels", "hubWheelsTSV", "hubWheelsTSI", "hubWheels"] { for r in w.rows(table) {
        let (Some(a), Some(b)) = (f.nodes.get(text(&r, "node1")), f.nodes.get(text(&r, "node2"))) else { continue };
        let axis = unit(plus(b.p, a.p, -1.));
        let hub = number(&r, "hubWidth").unwrap_or(1.) as f32;
        let mut at = plus(a.p, b.p, 1.).map(|x| x / 2.);
        match number(&r, "offsetFromNode") { Some(1.) => at = plus(a.p, axis, hub / 2.), Some(2.) => at = plus(b.p, axis, -hub / 2.), _ => {} }
        at = plus(at, axis, number(&r, "wheelOffset").unwrap_or(0.) as f32);
        let groups: Vec<String> = ["hubGroup", "group", "hubcapGroup"].iter().flat_map(|k| words(&r, k)).collect();
        f.groups.extend(groups.iter().cloned());
        let tyre = number(&r, "radius").is_some() && number(&r, "pressurePSI").is_some() && r.get("hasTire") != Some(&V::B(false));
        let rays = number(&r, "numRays").unwrap_or(10.);
        let each = |all: &str, one: &str, none: f64| number(&r, all).map(|x| x / rays / 2.).or(number(&r, one)).unwrap_or(none);
        let weight = 2. * rays * (each("hubWeight", "hubNodeWeight", 25.) + if tyre { each("tireWeight", "nodeWeight", 25.) } else { 0. });
        f.wheels.push(Wheel { name: text(&r, "name").into(), at, radius: number(&r, "radius").filter(|_| tyre).or(number(&r, "hubRadius")), groups, weight });
    } }
    f
}

// ---------------------------------------------------------------- how it drives
/// Points of a table `[["rpm", "torque"], [0, 0], ...]`
fn curve(v: &V) -> Vec<(f64, f64)> { let mut l: Vec<_> = v.l().iter().filter_map(|r| Some((r.l().first()?.n()?, r.l().get(1)?.n()?))).collect(); l.sort_by(|a, b| a.0.total_cmp(&b.0)); l }
fn on(l: &[(f64, f64)], x: f64, none: f64) -> f64 {
    let Some(i) = l.iter().position(|p| p.0 >= x) else { return l.last().map_or(none, |p| p.1) };
    if i == 0 { return l[0].1; }
    let (a, b) = (l[i - 1], l[i]);
    if b.0 > a.0 { a.1 + (b.1 - a.1) * (x - a.0) / (b.0 - a.0) } else { b.1 }
}
const PSI: f64 = 6894.757293178;
/// Torque at full throttle, with what the intake, the exhaust, a turbo and a compressor do to it, and without what the engine itself eats
fn pull(w: &Whole, e: &V) -> (Vec<(f64, f64)>, f64) {
    let (base, times, inn, out) = (curve(e.get("torque")), curve(e.get("torqueModMult")), curve(e.get("torqueModIntake")), curve(e.get("torqueModExhaust")));
    let top = base.last().map_or(0., |p| p.0);
    let end = e.get("revLimiterRPM").n().or(e.get("maxRPM").n()).unwrap_or(top).min(top.max(inn.last().map_or(0., |p| p.0)));
    let (rub, more) = (e.get("friction").n().unwrap_or(0.), e.get("dynamicFriction").n().unwrap_or(0.));
    let named = |k: &str| e.get(k).s().map(|n| w.thing(n)).filter(|v| !v.d().is_empty());
    let (turbo, blower) = (named("turbocharger"), named("supercharger"));
    let mut boost: Box<dyn Fn(f64) -> f64> = Box::new(|_| 1.);
    if let Some(t) = turbo {
        let (press, engine) = (curve(t.get("pressurePSI")), t.get("engineDef").clone());
        let col = |k: usize| -> Vec<(f64, f64)> { let mut l: Vec<_> = engine.l().iter().filter_map(|r| Some((r.l().first()?.n()?, r.l().get(k)?.n()?))).collect(); l.sort_by(|a, b| a.0.total_cmp(&b.0)); l };
        let (good, gas) = (col(1), col(2));
        let most = |v: &V| v.n().or(v.l().iter().filter_map(V::n).reduce(f64::max));
        let start = most(t.get("wastegateStart")).unwrap_or(0.);
        let gate = most(t.get("wastegateLimit")).map_or(start, |l| (start + l) / 2.);
        let (fric, back, av, strong) = (t.get("frictionCoef").n().unwrap_or(0.01), t.get("backPressureCoef").n().unwrap_or(0.0005), t.get("maxTurboRPM").n(), t.get("maxExhaustPower").n().unwrap_or(1.));
        let av = av.unwrap_or(press.last().map_or(0., |p| p.0));
        boost = Box::new(move |rpm| { let turns = ((0.9 * rpm / end.max(1.) * on(&gas, rpm, 1.) * strong - fric).max(0.) / back.max(1e-9)).sqrt() * 9.5493; 1. + 0.0000087 * PSI * on(&press, turns.min(av), 0.).min(gate) * on(&good, rpm, 0.) });
    }
    if let Some(b) = blower {
        let (press, ratio, loss) = (curve(b.get("pressurePSI")), b.get("gearRatio").n().unwrap_or(1.), b.get("crankLossPer1kRPM").n().unwrap_or(0.) / 1000.);
        let (from, wide) = (b.get("clutchEngageRPM").n().unwrap_or(0.), b.get("clutchEngageRange").n().unwrap_or(100.).max(1.));
        let old = boost;
        boost = Box::new(move |rpm| { let turns = rpm * ratio * if from > 0. { ((rpm - from) / wide).clamp(0., 1.) } else { 1. }; old(rpm) * (1. + 0.0000087 * PSI * on(&press, turns, 0.) - loss * turns).max(0.) });
    }
    let mut at: Vec<f64> = (0..=60).map(|i| end * i as f64 / 60.).chain(base.iter().map(|p| p.0).filter(|x| *x < end)).collect();
    at.sort_by(f64::total_cmp);
    at.dedup_by(|a, b| (*a - *b).abs() < 1.);
    (at.into_iter().map(|x| (x, (on(&base, x, 0.) * on(&times, x, 1.) + on(&inn, x, 0.) + on(&out, x, 0.)) * boost(x) - rub - more * x * 0.104719755)).collect(), end)
}
fn drives(w: &Whole, f: &Frame, info: &V) -> Option<Specs> {
    let mut s = Specs::default();
    // the points of the frame, and the wheels as rings
    let all: Vec<(P, f64)> = f.nodes.values().map(|n| (n.p, n.weight)).chain(f.wheels.iter().map(|w| (w.at, w.weight))).collect();
    s.mass = all.iter().map(|n| n.1).sum();
    if s.mass <= 0. { return None; }
    // the fuel, which the game puts in while it runs: kg in a litre
    let fuel: f64 = w.rows("energyStorage").iter().map(|r| { let t = w.thing(text(r, "name")); let weight = match t.get("energyType").s().unwrap_or("") { "gasoline" => 0.75, "diesel" => 0.84, _ => 0. }; t.get("startingFuelCapacity").n().or(t.get("fuelCapacity").n()).unwrap_or(0.).clamp(0., 2000.) * weight }).sum();
    let mean: [f64; 3] = std::array::from_fn(|k| all.iter().map(|n| n.0[k] as f64 * n.1).sum::<f64>() / s.mass);
    let wide = |k: usize| (12. * all.iter().map(|n| (n.0[k] as f64 - mean[k]).powi(2) * n.1).sum::<f64>() / s.mass).sqrt();
    s.box_ = Some([wide(0), wide(2), wide(1)]);
    let (y0, y1) = f.wheels.iter().fold((f64::MAX, f64::MIN), |(a, b), w| (a.min(w.at[1] as f64), b.max(w.at[1] as f64)));
    if y1 - y0 > 0.5 { s.front = Some((y1 - mean[1]) / (y1 - y0)); }
    s.mass += fuel;
    let ground = f.wheels.iter().filter_map(|w| Some(w.at[2] as f64 - w.radius?)).reduce(f64::min).unwrap_or(0.);
    s.height = Some(mean[2] - ground);

    let rows = w.rows("powertrain");
    let find = |n: &str| rows.iter().rev().find(|r| text(r, "name") == n);
    let say = |r: &Row, k: &str| w.thing(text(r, "name")).get(k).n().or(number(r, k));
    let motor = |r: &Row| matches!(text(r, "type"), "combustionEngine" | "electricMotor");
    // from every wheel back to what turns it: ratio, share, motor
    let mut turns: Vec<(&Wheel, f64, f64, String)> = vec![];
    let (mut ratios, mut reverse) = (vec![], None);
    for r in &rows {
        let Some(wheel) = f.wheels.iter().find(|x| !x.name.is_empty() && x.name == text(r, "connectedWheel")) else { continue };
        let (mut now, mut ratio, mut share) = (r, 1., 1.);
        for _ in 0..40 {
            if motor(now) { turns.push((wheel, ratio, share, text(now, "name").into())); break; }
            let gears = w.thing(text(now, "name")).get("gearRatios").clone();
            let kind = text(now, "type");
            if kind.ends_with("Gearbox") {
                let l: Vec<f64> = gears.l().iter().filter_map(V::n).collect();
                ratios = l.iter().copied().filter(|x| *x > 0.).collect();
                reverse = l.iter().copied().find(|x| *x < 0.);
                if let (Some(lo), Some(hi)) = (say(now, "minGearRatio"), say(now, "maxGearRatio")) { if ratios.is_empty() && lo > 0. && hi > lo { ratios = (0..6).map(|i| hi * (lo / hi).powf(i as f64 / 5.)).collect(); reverse = Some(-hi); } }
            } else if kind == "rangeBox" { ratio *= gears.l().iter().filter_map(V::n).filter(|x| *x > 0.).reduce(f64::min).unwrap_or(1.); }
            else { ratio *= say(now, "gearRatio").filter(|x| *x != 0.).unwrap_or(1.).abs(); }
            let Some(up) = find(text(now, "inputName")) else { break };
            if matches!(text(up, "type"), "differential" | "splitShaft") && !std::ptr::eq(up, now) { let q = say(up, "diffTorqueSplit").unwrap_or(0.5); let q = if number(now, "inputIndex") == Some(2.) { 1. - q } else { q }; share *= q; }
            now = up;
        }
    }
    if !turns.is_empty() {
        let mid = (y0 + y1) / 2.;
        let sum = |front: Option<bool>| turns.iter().filter(|t| front.is_none_or(|f| f == ((t.0.at[1] as f64) < mid))).map(|t| t.2).sum::<f64>();
        let q = sum(Some(true)) / sum(None).max(1e-9);
        s.drive = Some(if q > 0.98 { Drive::Front } else if q < 0.02 { Drive::Rear } else { Drive::All });
        if s.drive == Some(Drive::All) { s.front_share = Some(q); }
        s.last = Some(turns.iter().map(|t| t.1 * t.2).sum::<f64>() / sum(None).max(1e-9));
        s.radius = turns.iter().filter_map(|t| t.0.radius).reduce(f64::max);
        s.gears = if ratios.is_empty() { vec![1.] } else { ratios };
        s.reverse = reverse;
        let mut own: Vec<&str> = turns.iter().map(|t| t.3.as_str()).collect();
        own.sort_unstable();
        own.dedup();
        for n in own { let (c, end) = pull(w, &w.thing(n)); if s.curve.is_empty() { s.curve = c; s.redline = Some(end); } else { for p in &mut s.curve { p.1 += on(&c, p.0, 0.); } } }
        s.curve = crate::specs::few(&s.curve);
    }
    s.to_60 = info.get("0-60 mph").n(); s.to_100 = info.get("0-100 mph").n(); s.top = info.get("Top Speed").n().map(|v| v * 3.6);
    s.tidy()
}

// ---------------------------------------------------------------- how it looks
/// Materials by the name a shape calls them; pictures once read
struct Looks<'a> { shelf: &'a Shelf, home: Option<PathBuf>, by: HashMap<String, (V, String)>, pics: HashMap<String, Option<Rc<Pic>>>, left: Vec<String> }
const ENDS: [&str; 5] = [".dds", ".png", ".jpg", ".jpeg", ".tga"];
impl Looks<'_> {
    fn pic(&mut self, name: &str, home: &str) -> Option<Rc<Pic>> {
        let n = name.trim_start_matches('/').replace('\\', "/").to_lowercase();
        if n.is_empty() || n.starts_with('@') { return None; }
        let n = if n.contains('/') { n } else { format!("{home}/{n}") };
        if let Some(p) = self.pics.get(&n) { return p.clone(); }
        let stem = ENDS.iter().find_map(|e| n.strip_suffix(e)).unwrap_or(&n);
        // the game packs its pictures as .dds and still calls them .png
        let file = std::iter::once(n.clone()).chain(ENDS.iter().map(|e| format!("{stem}{e}"))).find(|f| self.shelf.has(f));
        let p = match file { None => { let p = ENDS.iter().find_map(|e| { let f = format!("{stem}{e}"); far(&self.home, &f).and_then(|b| Pic::read(&b, &f).ok()) }); if p.is_none() { self.left.push(format!("the picture {n} is nowhere")); } p.map(|p| Rc::new(p.within(2048))) } Some(f) => match self.shelf.get(&f).and_then(|b| Pic::read(&b, &f)) { Ok(p) => Some(Rc::new(p.within(2048))), Err(e) => { self.left.push(e); None } } };
        self.pics.insert(n, p.clone());
        p
    }
}
fn seen(p: &Pic, uv: [f32; 2]) -> [f32; 4] { p.at(uv).map(|x| x as f32 / 255.) }
/// All layers of a material laid over each other: colour as on a screen and alpha, and how much of it takes the paint
struct Look { px: Pic, paint: Vec<u8>, clear: bool, holes: bool, metal: (Option<Rc<Pic>>, f32), rough: (Option<Rc<Pic>>, f32), shines: bool }
fn look(k: &mut Looks, name: &str, most: usize) -> Option<Look> {
    let (m, home) = k.by.get(&name.to_lowercase())?.clone();
    let new = m.get("version").n().unwrap_or(0.) >= 1.5;
    let stages = m.get("Stages").l();
    let count = m.get("activeLayers").n().map_or(4, |n| n as usize).min(stages.len());
    struct Layer { base: Option<Rc<Pic>>, tint: [f32; 4], clear: Option<Rc<Pic>>, mask: Option<Rc<Pic>>, coat: bool }
    let mut l: Vec<Layer> = vec![];
    let (mut metal, mut rough, mut shines) = ((None, 0.), (None, 0.6), false);
    for s in &stages[..count] {
        let name = |keys: &[&str]| keys.iter().find_map(|k| s.get(k).s().filter(|v| !v.is_empty()).map(String::from));
        let (base, mask, clear) = (name(&["baseColorMap", "colorMap", "diffuseMap"]), name(&["colorPaletteMap"]), name(&["opacityMap"]).filter(|_| new));
        let tint = ["baseColorFactor", "diffuseColor"].iter().map(|k| s.get(k).l()).find(|l| l.len() >= 3).map(|l| std::array::from_fn(|i| l.get(i).and_then(V::n).unwrap_or(1.).clamp(0., 1.) as f32));
        let coat = mask.is_some() || s.get("instanceDiffuse").yes();
        if base.is_none() && tint.is_none() && !coat { continue; }
        // a second set of places in the picture (for liveries) is not kept: such a picture is seen by its middle
        let second = |k: &str| s.get(k).n() == Some(1.);
        let mut get = |n: Option<String>, flat: bool| n.and_then(|n| k.pic(&n, &home)).map(|p| if flat { Rc::new((*p).clone().within(1)) } else { p });
        let mut tint = tint.unwrap_or([1.; 4]);
        for c in &mut tint[..3] { *c = if new { screen(*c) } else { *c }; }
        tint[3] = if new { s.get("opacityFactor").n().unwrap_or(1.) as f32 } else { tint[3] };
        l.push(Layer { base: get(base, second("diffuseMapUseUV") || second("baseColorMapUseUV")), tint, clear: get(clear, second("opacityMapUseUV")), mask: get(mask, second("colorPaletteMapUseUV")), coat });
        if new && (l.len() == 1 || l.last().is_some_and(|l| l.clear.is_none())) { metal = (get(name(&["metallicMap"]), false), s.get("metallicFactor").n().unwrap_or(0.) as f32); rough = (get(name(&["roughnessMap"]), false), s.get("roughnessFactor").n().unwrap_or(1.) as f32); }
        shines |= s.get("clearCoatFactor").n().unwrap_or(0.) > 0.3;
    }
    if l.is_empty() { return None; }
    let clear = m.get("translucent").yes() && m.get("translucentBlendOp").s() != Some("None");
    let holes = m.get("alphaTest").yes();
    let (mut w, mut h) = (1, 1);
    for x in &l { for p in [&x.base, &x.clear, &x.mask].into_iter().flatten() { w = w.max(p.w); h = h.max(p.h); } }
    while w > most || h > most { w = (w / 2).max(1); h = (h / 2).max(1); }
    let (mut px, mut paint) = (Vec::with_capacity(w * h), Vec::with_capacity(w * h));
    for i in 0..w * h {
        let uv = [((i % w) as f32 + 0.5) / w as f32, ((i / w) as f32 + 0.5) / h as f32];
        let (mut c, mut part, mut through) = ([0f32; 3], 0f32, 1f32);
        for (n, x) in l.iter().enumerate() {
            let b = x.base.as_ref().map_or([1.; 4], |p| seen(p, uv));
            let o = if new { x.clear.as_ref().map_or(1., |p| seen(p, uv)[0]) * x.tint[3] } else { b[3] * x.tint[3] };
            let a = if n == 0 { through = o; 1. } else { o };
            let own = match (&x.mask, x.coat) { (Some(p), _) => seen(p, uv)[..3].iter().sum::<f32>().min(1.), (None, true) => 1., _ => 0. };
            for k in 0..3 { c[k] += (b[k] * x.tint[k] - c[k]) * a; }
            part += (own - part) * a;
        }
        px.push([(c[0] * 255.).round() as u8, (c[1] * 255.).round() as u8, (c[2] * 255.).round() as u8, (through.clamp(0., 1.) * 255.).round() as u8]);
        paint.push((part.clamp(0., 1.) * 255.).round() as u8);
    }
    Some(Look { px: Pic { w, h, px }, paint, clear, holes, metal, rough, shines })
}

const CABIN: [&str; 30] = ["interior", "_int", "seat", "dash", "gauge", "needle", "steer", "pedal", "shift", "carpet", "doorpanel", "console", "radio", "sunvisor", "headliner", "belt", "engine", "radiator", "battery", "trunk", "transmission", "airbox", "intake", "fueltank", "firewall", "brakebooster", "navi", "screen", "handbrake", "rollcage"];
const LAMPS: [&str; 8] = ["light", "lamp", "signal", "reflector", "indicator", "foglight", "blinker", "led"];
/// The number for a lamp of ReDSF out of what switches it on
fn lamp(does: &V) -> u8 {
    let has = |w: &str| does.d().iter().any(|d| d.0.to_lowercase().contains(w)) || does.s().is_some_and(|s| s.to_lowercase().contains(w));
    if has("brake") { 24 } else if has("signal_l") { 4 | 1 << 5 } else if has("signal_r") { 5 | 1 << 5 } else if has("reverse") { 8 | 3 << 5 } else { 0 }
}
/// A shape of the car: which, where, on which wheel, with other materials than its own
struct Body { mesh: String, at: Turn, wheel: i8, other: Vec<(String, String)>, /* a moving part; true: its place is known */ prop: Option<bool> }

pub fn read(path: &Path, ask: &Ask) -> Res<Done> {
    let mut left = vec![];
    let own = if path.is_dir() { Place::Folder(folder(path)) } else { Place::Zip(Big::open(path)?) };
    let mut shelf = Shelf(vec![own]);
    // which car, and which of its configurations: NAME, or FOLDER/NAME when there are several cars
    let mut dirs: Vec<String> = shelf.names().iter().filter(|n| n.ends_with(".jbeam")).filter_map(|n| Some(n.strip_prefix("vehicles/")?.split_once('/')?.0.to_string())).filter(|d| d != "common").collect();
    dirs.dedup();
    let pcs = |s: &Shelf, d: &str| -> Vec<String> { let at = format!("vehicles/{d}/"); s.names().iter().filter_map(|n| n.strip_prefix(&at)?.strip_suffix(".pc")).filter(|n| !n.contains('/')).map(String::from).collect() };
    let (want_dir, want) = match ask.skin.as_deref().map(str::to_lowercase) { Some(s) => match s.split_once('/') { Some((d, c)) => (Some(d.to_string()), Some(c.to_string())), None => (None, Some(s)) }, None => (None, None) };
    let dir = match &want_dir { Some(d) => dirs.iter().find(|x| *x == d).cloned(), None => dirs.iter().find(|d| want.as_ref().is_some_and(|w| pcs(&shelf, d).contains(w))).or(dirs.iter().find(|d| shelf.has(&format!("vehicles/{d}/info.json")))).or(dirs.iter().find(|d| !pcs(&shelf, d).is_empty())).or(dirs.first()).cloned() }.ok_or_else(|| format!("no such car in it. There are: {}", dirs.join(", ")))?;
    if dirs.len() > 1 { left.push(format!("several cars are in it ({}); this is {dir}. Another one: --skin CAR/CONFIGURATION", dirs.join(", "))); }
    let home = game(path, ask);
    match &home {
        Some(g) => {
            let twin = g.join(format!("{dir}.zip"));
            // a mod may only add parts to a car of the game
            if twin.is_file() && fs::canonicalize(&twin).ok() != fs::canonicalize(path).ok() { shelf.0.push(Place::Zip(Big::open(&twin)?)); }
            shelf.0.push(Place::Zip(Big::open(&g.join("common.zip"))?));
        }
        None => left.push("BeamNG.drive was not found, so parts that it shares between cars (most wheels and tyres) may be missing: --game FOLDER".into()),
    }
    let open = |n: &str| shelf.get(n).and_then(|b| json::read(&b));
    let info = open(&format!("vehicles/{dir}/info.json")).unwrap_or_default();
    let list = pcs(&shelf, &dir);
    let config = match &want { Some(w) => Some(list.iter().find(|p| *p == w).cloned().ok_or_else(|| format!("no configuration {w}. There are: {}", list.join(", ")))?), None => info.get("default_pc").s().map(str::to_lowercase).filter(|p| list.contains(p)).or(list.first().cloned()) };
    let wish = match &config { Some(c) => {
        let v = open(&format!("vehicles/{dir}/{c}.pc"))?;
        // the oldest ones are nothing but the list of parts
        if v.get("parts").yes() || v.get("partsTree").yes() { v } else { V::D(vec![("parts".into(), v)]) }
    } None => V::Nil };
    let card = config.as_ref().and_then(|c| open(&format!("vehicles/{dir}/info_{c}.json")).ok()).unwrap_or_default();

    let all = all_parts(&shelf, &dir, &mut left);
    let at = format!("vehicles/{dir}");
    let mains = |p: &&Part| p.v.get("slotType").s() == Some("main") && p.dir.starts_with(&at);
    let root = wish.get("mainPartName").s().filter(|n| all.contains_key(*n)).map(String::from).or_else(|| all.get(&dir).filter(mains).map(|p| p.name.clone())).or_else(|| all.values().filter(mains).map(|p| p.name.clone()).min()).ok_or("no part here is a whole car; it belongs to another one")?;
    let whole = build(&shelf, all, &root, &wish, &mut left)?;
    let frame = frame(&whole);

    // ---- four wheels
    let (y0, y1) = frame.wheels.iter().fold((f32::MAX, f32::MIN), |(a, b), w| (a.min(w.at[1]), b.max(w.at[1])));
    let mut four: [Option<usize>; 4] = [None; 4];
    for (i, w) in frame.wheels.iter().enumerate() { let k = (w.at[1] > (y0 + y1) / 2.) as usize * 2 + (w.at[0] < 0.) as usize; let named = ["FL", "FR", "RL", "RR"][k] == w.name; if four[k].is_none() || named { four[k] = Some(i); } }
    let [Some(a), Some(b), Some(c), Some(d)] = four else { return Err(format!("{} wheels; a car needs one at each corner", frame.wheels.len())) };
    let four = [a, b, c, d];
    if y1 - y0 < 0.5 { return Err("its wheels stand all in one place".into()); }
    if frame.wheels.len() > 4 { left.push(format!("{} wheels: only four turn", frame.wheels.len())); }

    // ---- its shapes
    let mut bodies: Vec<Body> = vec![];
    let other = |r: &Row| -> Vec<(String, String)> { r.get("materialOverride").map_or(vec![], |l| l.l().iter().filter_map(|p| Some((p.l().first()?.s()?.to_lowercase(), p.l().get(1)?.s()?.to_string()))).collect()) };
    for r in whole.rows("flexbodies") {
        let groups = words(&r, "group");
        if text(&r, "mesh").is_empty() || !groups.iter().any(|g| frame.groups.contains(g)) { continue; }
        let p = xyz(&r, "pos");
        let size = r.get("scale").and_then(V::xyz).unwrap_or([1.; 3]);
        let mut m = STILL;
        for k in 0..3 { m[k * 5] = size[k] as f32; }
        let m = then(&then(&then(&m, &turned(xyz(&r, "rot"))), &moved(p)), &shift(&r, side(p[0])));
        // a wheel of a second axle does not turn with the first
        let wheel = frame.wheels.iter().position(|w| w.groups.iter().any(|g| groups.contains(g))).and_then(|i| four.iter().position(|&f| f == i || { let (a, b) = (frame.wheels[f].at, frame.wheels[i].at); (a[1] - b[1]).hypot(a[2] - b[2]) < 0.05 && a[0] * b[0] > 0. }));
        bodies.push(Body { mesh: text(&r, "mesh").into(), at: m, wheel: wheel.map_or(-1, |w| w as i8), other: other(&r), prop: None });
    }
    let mut small = 0;
    for r in whole.rows("props") {
        let mesh = text(&r, "mesh");
        // lamps without a shape, and the crew
        if mesh.is_empty() || matches!(mesh, "SPOTLIGHT" | "POINTLIGHT") || ["helmet", "dummy", "character_"].iter().any(|w| mesh.to_lowercase().contains(w)) { continue; }
        let m = prop(&r);
        bodies.push(Body { mesh: mesh.into(), at: m.unwrap_or(STILL), wheel: -1, other: other(&r), prop: Some(m.is_some()) });
    }

    let mut wanted: HashSet<String> = bodies.iter().map(|b| b.mesh.to_lowercase()).collect();
    let mut found: HashMap<String, Vec<dae::Shape>> = HashMap::new();
    let mut files: Vec<String> = shelf.names().iter().filter(|n| n.ends_with(".dae") && (n.starts_with(&format!("{at}/")) || n.starts_with("vehicles/common/"))).map(|n| n.to_string()).collect();
    // the car's own first; among the common ones those beside the parts in use
    files.sort_by_key(|n| (n.starts_with("vehicles/common/"), !whole.parts.iter().any(|p| n.starts_with(&p.0.dir)), n.clone()));
    for f in files {
        if wanted.is_empty() { break; }
        // the same shapes packed (.cdae) have a list of names at their beginning, which saves reading the large file
        let packed = format!("{}.cdae", &f[..f.len() - 4]);
        if shelf.has(&packed) {
            let head = shelf.begin(&packed)?;
            if head.windows(11).any(|w| w == b"objectNames") && !names_in(&head).iter().any(|n| wanted.contains(n)) { continue; }
        }
        let b = shelf.get(&f)?;
        match dae::read(&String::from_utf8_lossy(&b), &|n| wanted.contains(&n.to_lowercase())) { Ok(l) => for (n, s) in l { let n = n.to_lowercase(); if wanted.remove(&n) { found.insert(n, s); } }, Err(e) => left.push(format!("{f}: {e}")) }
    }
    let mut lost: Vec<String> = wanted.into_iter().collect();
    lost.sort();
    if !lost.is_empty() { left.push(format!("{} shapes are nowhere: {}{}", lost.len(), lost[..lost.len().min(6)].join(", "), if lost.len() > 6 { " ..." } else { "" })); }

    // ---- its materials
    let mut looks = Looks { shelf: &shelf, home: home.clone(), by: HashMap::new(), pics: HashMap::new(), left: vec![] };
    for place in ["vehicles/common/".to_string(), format!("{at}/")] { for n in shelf.names() {
        if !n.starts_with(&place) || !n.ends_with("materials.cs") { continue; }
        if let Ok(b) = shelf.get(n) { for (k, v) in script(&String::from_utf8_lossy(&b)) { looks.by.insert(k, (v, n[..n.rfind('/').unwrap_or(0)].to_string())); } }
    }
    for n in shelf.names() {
        if !n.starts_with(&place) || !n.ends_with("materials.json") { continue; }
        match open(n) { Ok(V::D(d)) => for (k, v) in d { let home = n[..n.rfind('/').unwrap_or(0)].to_string(); let name = v.get("mapTo").s().filter(|s| !s.is_empty() && *s != "unmapped_mat").unwrap_or(&k).to_lowercase(); looks.by.insert(name, (v, home)); }, Ok(_) => {} Err(e) => left.push(format!("{n}: {e}")) }
    } }
    let mut glow: HashMap<String, (String, V)> = HashMap::new();
    for (p, _) in &whole.parts { for (k, v) in p.v.get("glowMap").d() { let v = whole.real(v); if let Some(o) = v.get("off").s() { glow.insert(k.to_lowercase(), (o.into(), if v.get("simpleFunction").yes() { v.get("simpleFunction").clone() } else { v.get("advancedFunction").get("triggers").l().iter().filter_map(V::s).fold(V::D(vec![]), |mut d, t| { d.put(t, V::B(true)); d }) })); } } }
    let skins: Vec<String> = whole.word("globalSkin").into_iter().chain(whole.word("skinName")).flat_map(|(t, n)| [format!(".{t}.{n}").to_lowercase(), format!(".skin.{n}").to_lowercase()]).collect();

    // ---- piles: material, wheel, inside or not, lamp
    #[derive(PartialEq, Eq, PartialOrd, Ord, Clone)]
    struct Key { stuff: String, wheel: i8, inside: bool, lamp: u8, lit: bool }
    let mut lone: HashSet<&str> = HashSet::new();
    let mut piles: BTreeMap<Key, Vec<[(P, P, [f32; 2]); 3]>> = BTreeMap::new();
    for b in &bodies { for s in found.get(&b.mesh.to_lowercase()).into_iter().flatten() {
        let mut at = b.at;
        match b.prop {
            // it is told where it hangs, so where it was drawn does not count
            Some(true) => at = then(&moved(s.at.map(|x| -x as f64)), &at),
            // not told, but drawn in its place
            Some(false) => if along(s.at, s.at) < 0.04 { if lone.insert(&b.mesh) { small += 1; } continue; },
            // the body: the game does not look where its node stands (seen on a mirror of the Grand Marshal and a lamp of a mod, both right only without it)
            None => at = then(&moved(s.at.map(|x| -x as f64)), &at),
        }
        let mut stuff = s.material.to_lowercase();
        if let Some(o) = b.other.iter().find(|o| o.0 == stuff) { stuff = o.1.to_lowercase(); }
        let (mut kind, mut lit) = (0, false);
        if let Some((off, does)) = glow.get(&stuff) { kind = lamp(does); lit = LAMPS.iter().any(|l| off.contains(l)) || kind > 0 || ["beam", "fog"].iter().any(|w| does.d().iter().any(|d| d.0.contains(w))); stuff = off.to_lowercase(); }
        if let Some(n) = skins.iter().map(|k| format!("{stuff}{k}")).find(|n| looks.by.contains_key(n)) { stuff = n; }
        if stuff.is_empty() || stuff.contains("invis") || stuff == "null" { continue; }
        let word = format!("{} {}", b.mesh.to_lowercase(), stuff);
        let key = Key { lit: lit || LAMPS.iter().any(|w| stuff.contains(w)), inside: b.wheel < 0 && CABIN.iter().any(|c| word.contains(c)), stuff, wheel: b.wheel, lamp: kind };
        // a mirrored shape would be inside out
        let r = |k: usize| [at[k * 4], at[k * 4 + 1], at[k * 4 + 2]];
        let flip = along(across(r(0), r(1)), r(2)) < 0.;
        let to = piles.entry(key).or_default();
        for t in s.corners.chunks_exact(3) { let mut t = [0, 1, 2].map(|k| { let c = t[k]; (ours(point(&at, c.0)), unit(ours(way(&at, c.1))), c.2) }); if flip { t.swap(1, 2); } if t.iter().all(|c| c.0.iter().chain(&c.2).all(|x| x.is_finite() && x.abs() < 500.)) { to.push(t); } }
    } }

    if small > 0 { left.push(format!("{small} small moving parts whose place is not known")); }

    // ---- the car
    let title = |s: &str| s.split(['_', ' ']).filter(|w| !w.is_empty()).map(|w| w[..1].to_uppercase() + &w[1..]).collect::<Vec<_>>().join(" ");
    let real = |v: &V| v.s().filter(|s| !s.is_empty() && !(s.contains('.') && !s.contains(' '))).map(String::from);
    let name = ask.name.clone().unwrap_or_else(|| { let n = real(info.get("Name")).unwrap_or_else(|| title(&dir)); let n = match real(info.get("Brand")) { Some(b) if !n.starts_with(&b) => format!("{b} {n}"), _ => n }; match real(card.get("Configuration")).or(want.as_deref().map(title)) { Some(c) if want.is_some() => format!("{n} {c}"), _ => n } });
    let mut car = Car { name, from: "BeamNG.drive".into(), ..Default::default() };
    for (k, &i) in four.iter().enumerate() {
        let w = &frame.wheels[i];
        let at = ours(w.at);
        let r = piles.iter().filter(|p| p.0.wheel == k as i8).flat_map(|p| p.1).flatten().map(|c| (c.0[1] - at[1]).hypot(c.0[2] - at[2])).fold(0., f32::max);
        if r <= 0. { left.push(format!("the wheel {} has no shape", w.name)); }
        car.wheels.push((at, if (0.1..1.5).contains(&r) { r } else { w.radius.unwrap_or(0.32).clamp(0.1, 1.5) as f32 }));
    }
    car.paints = paints(&shelf, &dir, &info, &card, &wish);
    let mut made: HashMap<(String, bool, Kind, Option<u32>), u32> = HashMap::new();
    let mut known: HashMap<String, Option<Rc<Look>>> = HashMap::new();
    let mut drawn: HashMap<(String, u8), u32> = HashMap::new();
    let mut none: Vec<String> = vec![];
    for (k, l) in &piles {
        if l.is_empty() { continue; }
        let look = known.entry(k.stuff.clone()).or_insert_with(|| look(&mut looks, &k.stuff, 2048).map(Rc::new)).clone();
        if look.is_none() { none.push(k.stuff.clone()); }
        let has = |w: &[&str]| w.iter().any(|w| k.stuff.contains(w));
        // what of it is really seen, each piece as heavy as it is large
        let (mut sum, mut c, mut rough, mut metal, mut coat) = (1e-9, [0f32; 4], 0., 0., 0.);
        if let Some(q) = &look { for t in l {
            let f = face(t[0].0, t[1].0, t[2].0);
            let size = along(f, f).sqrt();
            let uv = [0, 1].map(|k| (t[0].2[k] + t[1].2[k] + t[2].2[k]) / 3.);
            let s = seen(&q.px, uv);
            sum += size;
            for k in 0..4 { c[k] += s[k] * size; }
            rough += size * q.rough.1 * q.rough.0.as_ref().map_or(1., |p| seen(p, uv)[0]);
            metal += size * q.metal.1 * q.metal.0.as_ref().map_or(1., |p| seen(p, uv)[0]);
            let i = { let p = &q.px; let f = |x: f32, n: usize| ((x.rem_euclid(1.) * n as f32) as usize).min(n - 1); f(uv[1], p.h) * p.w + f(uv[0], p.w) };
            coat += size * q.paint[i] as f32 / 255.;
        } } else { c = [0.3, 0.3, 0.3, 1.]; rough = 0.7; sum = 1.; }
        let (c, rough, metal, coat) = (c.map(|x| x / sum), rough / sum, metal / sum, coat / sum);
        let (clear, holes, shines) = look.as_ref().map_or((false, false, false), |q| (q.clear, q.holes, q.shines));
        let red = c[0] > 0.25 && c[1] < 0.6 * c[0];
        let tyre = k.wheel >= 0 && has(&["tire", "tyre"]);
        let dark = linear((c[0] + c[1] + c[2]) / 3.);
        let mut q = Surface { name: k.stuff.clone(), kind: Kind::Chassis, inside: k.inside, picture: None, colour: [c[0], c[1], c[2]].map(linear), spec: (0.12 * (1. - rough)).max(0.02), power: 20., reflect: 0., f0: 0. };
        if coat > 0.05 { (q.kind, q.colour, q.spec, q.power) = (Kind::Paint, [1.; 3], 1., 1500.); }
        else if has(&["glass", "windshield", "window"]) && !(k.lit && red) && (clear || look.is_none()) || clear && !k.lit && c[3] < 0.5 && !holes && !has(&["decal", "letter", "badge", "sticker", "gauge"]) { (q.kind, q.colour, q.spec, q.power) = (Kind::Glass, [dark.clamp(0.004, 0.2), 0.7, if k.lit { 0.1 } else { (c[3] * 0.9).clamp(0.06, 0.95) }], 0., 1.); }
        else if k.lit { (q.kind, q.spec, q.power, q.reflect, q.f0) = (Kind::Lights, 0.8, 300., 0.5, 0.05); }
        else if clear || holes { q.kind = Kind::Decal; }
        else if tyre { (q.kind, q.spec, q.power) = (Kind::Tyre, 0.3, 14.); }
        else if has(&["mirror", "chrome"]) || metal > 0.6 && rough < 0.25 { (q.kind, q.colour, q.spec, q.power, q.reflect, q.f0) = (Kind::Chrome, [0.62 + 0.2 * c[0], 0.62 + 0.2 * c[1], 0.63 + 0.2 * c[2]], 1., 150., 1., 1.); }
        else if !k.inside && (rough < 0.45 || shines) { (q.kind, q.spec, q.power, q.reflect, q.f0) = (Kind::Gloss, 0.5, 90., (0.7 - rough).clamp(0.15, 0.6), 0.05 + 0.25 * metal); }
        if let (Some(p), false) = (&look, matches!(q.kind, Kind::Glass | Kind::Chrome)) {
            let how = if q.kind == Kind::Paint { 1 } else if q.kind == Kind::Decal { 2 } else { 0 };
            let plain = how == 1 && p.paint.iter().all(|x| *x > 250) || how == 0 && p.px.px.iter().all(|x| *x == p.px.px[0]);
            if !plain {
                let next = car.pictures.len() as u32;
                let n = *drawn.entry((k.stuff.clone(), how)).or_insert_with(|| {
                    let most = if how == 1 { 2048 } else if k.inside { 512 } else { 1024 };
                    // paint: how bright, how glossy, how much of it is paint
                    let o = Pic { w: p.px.w, h: p.px.h, px: if how == 1 { p.px.px.iter().zip(&p.paint).map(|(c, a)| { let g = (c[0] as u32 * 3 + c[1] as u32 * 6 + c[2] as u32) / 10; [g as u8, if *a > 128 { 255 } else { 110 }, *a, 255] }).collect() } else { p.px.px.clone() } }.within(most);
                    car.pictures.push(o.dds(how == 2));
                    next
                });
                q.picture = Some(n);
            }
        }
        if q.kind == Kind::Decal && q.picture.is_none() { continue; }
        let next = car.surfaces.len() as u32;
        let surface = *made.entry((k.stuff.clone(), k.inside, q.kind, q.picture)).or_insert_with(|| { car.surfaces.push(q); next });
        let mut o = Pile { surface, wheel: k.wheel, dots: vec![], index: vec![] };
        let mut seen: HashMap<[u32; 8], u32> = HashMap::new();
        for d in l.iter().flatten() { let key = [d.0[0], d.0[1], d.0[2], d.1[0], d.1[1], d.1[2], d.2[0], d.2[1]].map(f32::to_bits); o.index.push(*seen.entry(key).or_insert_with(|| { o.dots.push(Dot { p: d.0, n: d.1, uv: d.2, light: 1., lamp: k.lamp }); o.dots.len() as u32 - 1 })); }
        car.piles.push(o);
    }
    none.sort();
    none.dedup();
    none.retain(|n| !n.starts_with("mirror"));
    if !none.is_empty() { left.push(format!("{} materials are nowhere: {}", none.len(), none.join(", "))); }
    if !car.piles.iter().any(|q| q.wheel < 0) { return Err("none of its shapes was found".into()); }
    if !car.surfaces.iter().any(|s| s.kind == Kind::Paint) { left.push("nothing on it takes the paint, so its colour cannot be changed".into()); }
    for r in whole.rows("beams") { if r.get("isExhaust").is_some_and(V::yes) { if let Some(n) = frame.nodes.get(text(&r, "id2")) { let p = ours(n.p); if car.pipes.len() < 8 && !car.pipes.iter().any(|q| plus(*q, p, -1.).iter().all(|x| x.abs() < 0.03)) { car.pipes.push(p); } } } }
    left.append(&mut looks.left);
    let specs = drives(&whole, &frame, &card);
    car.squeeze();
    car.throw_shadow(0.07);
    left.sort();
    left.dedup();
    Ok(Done { car, left, specs })
}
fn ours(p: P) -> P { [p[0], p[2], -p[1]] }

/// The names in the head of a packed shape: a length, then the letters (MessagePack)
fn names_in(b: &[u8]) -> HashSet<String> {
    let mut o = HashSet::new();
    let Some(mut i) = b.windows(11).position(|w| w == b"objectNames").map(|i| i + 11) else { return o };
    i += match b.get(i) { Some(0x90..=0x9f) => 1, Some(0xdc) => 3, Some(0xdd) => 5, _ => return o };
    loop { let (n, at) = match b.get(i) { Some(c @ 0xa0..=0xbf) => ((c & 31) as usize, i + 1), Some(0xd9) => (b.get(i + 1).copied().unwrap_or(0) as usize, i + 2), _ => return o }; let Some(s) = b.get(at..at + n) else { return o }; let s = String::from_utf8_lossy(s).to_lowercase(); if s == "bodysize" { return o; } o.insert(s); i = at + n; }
}

/// Steering wheel, needles, pedals: they hang on three points of the body. With `...Global` the place is told outright
fn prop(r: &Row) -> Option<Turn> {
    let g = r.get("baseTranslationGlobal").or(r.get("baseTranslationGlobalElastic")).or(r.get("baseTranslationGlobalRigid")).and_then(V::xyz)?;
    let t = xyz(r, "baseRotationGlobal").map(|x| x as f32);
    // about x first, then z, then y
    let m = then(&then(&dae::about([1., 0., 0.], t[0]), &dae::about([0., 0., 1.], t[2])), &dae::about([0., 1., 0.], t[1]));
    Some(then(&then(&m, &moved(g)), &shift(r, side(g[0]))))
}

/// The materials of old mods: `singleton Material(name) { mapTo = "x"; colorMap[0] = "y"; }`. They come out as the newer files have them
fn script(t: &str) -> Vec<(String, V)> {
    let mut o = vec![];
    for m in t.split("singleton Material").skip(1) {
        let Some((head, rest)) = m.split_once('{') else { continue };
        let body = rest.split('}').next().unwrap_or("");
        let mut name = head.trim().trim_start_matches('(').split([')', ':']).next().unwrap_or("").trim_matches([' ', '"']).to_lowercase();
        let (mut v, mut stages) = (V::D(vec![]), vec![V::D(vec![]); 4]);
        for line in body.lines().flat_map(|l| l.split("//").next()).flat_map(|l| l.split(';')) {
            let Some((k, x)) = line.split_once('=') else { continue };
            let (k, x) = (k.trim(), x.trim().trim_matches('"'));
            let n: Vec<V> = x.split_whitespace().map_while(|n| n.parse().ok().map(V::N)).collect();
            let x = if x == "true" || x == "false" { V::B(x == "true") } else if n.len() > 1 && n.len() == x.split_whitespace().count() { V::L(n) } else if let [n] = &n[..] { n.clone() } else { V::S(x.into()) };
            match k.split_once('[') { Some((k, i)) => if let Some(s) = i.trim_end_matches(']').parse().ok().and_then(|i: usize| stages.get_mut(i)) { s.put(k.trim(), x); }, None if k == "mapTo" => if let Some(s) = x.s().filter(|s| !s.is_empty() && *s != "unmapped_mat") { name = s.to_lowercase(); }, None => { let x = if ["translucent", "alphaTest", "doubleSided"].contains(&k) { V::B(x.n().map_or(x.yes(), |n| n != 0.)) } else { x }; v.put(k, x) } }
        }
        v.put("Stages", V::L(stages));
        if !name.is_empty() { o.push((name, v)); }
    }
    o
}

/// The colours the car comes in: linear, does it have metal in it
fn paints(shelf: &Shelf, dir: &str, info: &V, card: &V, wish: &V) -> Vec<([f32; 3], bool)> {
    let mut o: Vec<([f32; 3], bool)> = vec![];
    let mut add = |v: &V| { let c: Vec<f64> = v.get("baseColor").l().iter().filter_map(V::n).collect(); if c.len() >= 3 { let c = [c[0], c[1], c[2]].map(|x| linear(x as f32)); if o.len() < 24 && !o.iter().any(|p| plus(p.0, c, -1.).iter().all(|x| x.abs() < 0.01)) { o.push((c, v.get("metallic").n().unwrap_or(0.) > 0.3)); } } };
    if let Some(p) = wish.get("paints").l().first() { add(p); }
    // the library of the game: every paint with its name, and in which collections it is
    let mut all: Vec<(String, V)> = info.get("paints").d().to_vec();
    for n in shelf.names() { if n.ends_with(".paintlibrary.json") && (n.starts_with("vehicles/common/") || n.starts_with(&format!("vehicles/{dir}/"))) { if let Ok(v) = shelf.get(n).and_then(|b| json::read(&b)) { all.extend(v.get("paints").d().iter().map(|(k, v)| (v.get("name").s().unwrap_or(k).to_string(), v.clone()))); } } }
    for n in [card.get("defaultPaintName1"), info.get("defaultPaintName1")] { if let Some(p) = n.s().and_then(|n| all.iter().find(|p| p.0 == n)) { add(&p.1); } }
    for (_, p) in info.get("paints").d() { add(p); }
    let mine: Vec<&str> = info.get("paintCollections").l().iter().filter_map(V::s).collect();
    for (_, p) in &all { if ["collections", "paintCollections", "tags"].iter().any(|k| p.get(k).l().iter().filter_map(V::s).any(|c| mine.contains(&c))) { add(p); } }
    if o.is_empty() { o.push(([0.3, 0.02, 0.02], false)); }
    o
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dae::tests::{cube, file};
    const PARTS: &str = r#"{
// comments and forgotten commas are usual
"box": { "information":{"authors":"me", "name":"Box"}, "slotType":"main",
  "slots":[["type","default","description"], ["box_engine","box_engine_a","Engine"]],
  "refNodes":[["ref:","back:","left:","up:"],["a","b","c","d"]],
  "flexbodies":[["mesh","[group]:","nonFlexMaterials"], ["box_body",["body"]], ["box_glass",["body"]], ["box_wheel",["wheel_FL"],[],{"pos":{"x":0.8,"y":-1.3,"z":0.3}}], ["box_wheel",["wheel_FR"],[],{"pos":{"x":-0.8,"y":-1.3,"z":0.3}}], ["box_wheel",["wheel_RL"],[],{"pos":{"x":0.8,"y":1.3,"z":0.3}}], ["box_wheel",["wheel_RR"],[],{"pos":{"x":-0.8,"y":1.3,"z":0.3}}]]
  "nodes":[["id","posX","posY","posZ"], {"nodeWeight":300}, {"group":"body"}, ["a",0,-1,0.5],["b",0,1,0.5],["c",0.5,0,0.5],["d",0,0,1.0], {"nodeWeight":1}, {"group":""},
    ["fl1",0.7,-1.3,0.3],["fl2",0.9,-1.3,0.3],["fr1",-0.7,-1.3,0.3],["fr2",-0.9,-1.3,0.3],["rl1",0.7,1.3,0.3],["rl2",0.9,1.3,0.3],["rr1",-0.7,1.3,0.3],["rr2",-0.9,1.3,0.3]],
  "pressureWheels":[["name","hubGroup","group","node1:","node2:","nodeS","nodeArm:","wheelDir"], {"radius":0.3, "numRays":8, "nodeWeight":0.1, "hubNodeWeight":0.1},
    ["FL","wheel_FL","tire_FL","fl1","fl2",9999,"a",1],["FR","wheel_FR","tire_FR","fr1","fr2",9999,"a",-1],["RL","wheel_RL","tire_RL","rl1","rl2",9999,"b",1],["RR","wheel_RR","tire_RR","rr1","rr2",9999,"b",-1]],
},
"box_engine_a": { "information":{"name":"Small"}, "slotType":"box_engine", "powertrain":[["type","name","inputName","inputIndex"],["combustionEngine","mainEngine","dummy",0],["manualGearbox","gearbox","mainEngine",1],["differential","diff","gearbox",1,{"gearRatio":4}],["shaft","axleL","diff",1,{"connectedWheel":"RL"}],["shaft","axleR","diff",2,{"connectedWheel":"RR"}]], "gearbox":{"gearRatios":[-3,0,3,2,1]}, "mainEngine":{"torque":[["rpm","torque"],[0,0],[1000,100],[4000,150],[6000,120]], "maxRPM":6000} },
"box_engine_b": { "information":{"name":"Big"}, "slotType":"box_engine", "powertrain":[["type","name","inputName","inputIndex"],["combustionEngine","mainEngine","dummy",0],["manualGearbox","gearbox","mainEngine",1],["differential","diff","gearbox",1,{"gearRatio":4}],["shaft","axleL","diff",1,{"connectedWheel":"RL"}],["shaft","axleR","diff",2,{"connectedWheel":"RR"}]], "gearbox":{"gearRatios":[-3,0,3,2,1]}, "mainEngine":{"torque":[["rpm","torque"],[0,0],[1000,200],[4000,300],[6000,220]], "maxRPM":6000} }
}"#;
    #[test]
    fn a_car_of_boxes() {
        let home = std::env::temp_dir().join(format!("uni-redsf-beam-{}", std::process::id()));
        let d = home.join("mod/vehicles/box");
        fs::create_dir_all(&d).unwrap();
        let put = |n: &str, t: &str| fs::write(d.join(n), t).unwrap();
        let shapes = file(&[("box_body".into(), cube("box_body", "box", [0., 0., 0.6], [0.9, 2., 0.3])), ("box_glass".into(), cube("box_glass", "box_window", [0., 0., 1.], [0.7, 0.8, 0.2])), ("box_wheel".into(), cube("box_wheel", "tire_01", [0.; 3], [0.1, 0.3, 0.3]))]);
        // the node of the glass stands elsewhere: the game does not care
        let shapes = shapes.replace("<node id=\"box_glass\" name=\"box_glass\"><matrix sid=\"transform\">1 0 0 0 0 1 0 0 0 0 1 0", "<node id=\"box_glass\" name=\"box_glass\"><matrix sid=\"transform\">1 0 0 0 0 1 0 0 0 0 1 5");
        put("box.dae", &shapes);
        put("box.jbeam", PARTS);
        put("info.json", r#"{"Name":"Box","Brand":"Test","default_pc":"a"}"#);
        put("a.pc", r#"{"format":2,"model":"box","parts":{"box_engine":"box_engine_a"}}"#);
        put("old.pc", r#"{"box_engine":"box_engine_b"}"#);
        put("materials.cs", "singleton Material(box)\n{\n mapTo = \"box\"; // paint\n diffuseColor[0] = \"0.5 0.1 0.1 1\";\n};\nsingleton Material(\"box_window\") { mapTo = \"box_window\"; translucent = \"1\"; diffuseColor[0] = \"0.1 0.1 0.1 0.4\"; };\n");
        let ask = |c: Option<&str>| Ask { skin: c.map(String::from), game: Some(home.join("no game")), ..Default::default() };
        let path = home.join("mod");
        assert!(is(&path));
        let r = read(&path, &ask(None)).unwrap();
        let c = Car::read(&r.car.bytes()).unwrap();
        assert_eq!((c.name.as_str(), c.triangles()), ("Test Box", 12 * 6), "{:?}", r.left);
        assert!((c.wheels[0].0[0] - 0.8).abs() < 1e-4 && (c.wheels[0].0[2] - 1.3).abs() < 1e-4 && (c.wheels[3].0[0] + 0.8).abs() < 1e-4, "{:?}", c.wheels);
        assert!(c.piles.iter().flat_map(|p| &p.dots).all(|d| d.p[1] < 1.3), "the glass stands in the air");
        let best = |s: &Specs| s.curve.iter().map(|c| c.1).fold(0., f64::max);
        let s = r.specs.unwrap(); assert!((1200. ..1400.).contains(&s.mass) && (120. ..151.).contains(&best(&s)) && s.drive == Some(Drive::Rear) && s.gears == [3., 2., 1.] && s.last == Some(4.), "{s:?}");
        let s = read(&path, &ask(Some("old"))).unwrap().specs.unwrap(); assert!((250. ..301.).contains(&best(&s)), "{s:?}");
        assert!(read(&path, &ask(Some("none"))).is_err());
        for i in (0..PARTS.len()).step_by(97) { put("box.jbeam", &PARTS[..i]); let _ = read(&path, &ask(None)); }
        fs::remove_dir_all(home).unwrap();
    }
    #[test]
    fn old_materials() {
        let l = script("singleton Material(A) { mapTo = \"Skin_A\"; colorMap[0] = \"x/y.png\"; diffuseColor[1] = \"1 0.5 0 1\"; translucent = \"0\"; };\nsingleton Material(B : A) { doubleSided = true;");
        assert_eq!((l.len(), l[0].0.as_str(), l[1].0.as_str()), (2, "skin_a", "b"));
        assert_eq!((l[0].1.get("Stages").l()[0].get("colorMap").s(), l[0].1.get("Stages").l()[1].get("diffuseColor").l()[1].n(), l[0].1.get("translucent").yes(), l[1].1.get("doubleSided").yes()), (Some("x/y.png"), Some(0.5), false, true));
    }
}
