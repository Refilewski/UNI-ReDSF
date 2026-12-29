//! uni-ReDSF, the ReDSF unified importer: cars of other games -> mods for ReDSF. One module for every game; all of them give a `car::Car`.
mod assetto; mod beam; mod car; mod dae; mod db; mod forza; mod forza360; mod gta; mod json; mod lzx; mod math; mod obj; mod pic; mod read; mod specs; mod view;
use std::{fs, path::{Path, PathBuf}, process::exit};

pub type Res<T> = Result<T, String>;
/// What the user wants
#[derive(Clone, Debug)]
pub struct Ask { pub name: Option<String>, /* 0: ReDSF looks for the nearest one */ pub like: Option<u32>, pub skin: Option<String>, pub tyres: Option<String>, /* where the game lies that the car is from */ pub game: Option<PathBuf> }
impl Default for Ask { fn default() -> Ask { Ask { name: None, like: None, skin: None, tyres: None, game: None } } }
/// A car, and in words what could not be taken over
/// specs: what the car is like for real, where the game says so
pub struct Done { pub car: car::Car, pub left: Vec<String>, pub specs: Option<specs::Specs> }
/// A game: its name, does this file or folder belong to it, how it is read. A new game is one more line in GAMES
struct Game { name: &'static str, is: fn(&Path) -> bool, read: fn(&Path, &Ask) -> Res<Done> }
const GAMES: &[Game] = &[
    Game { name: "Assetto Corsa", is: assetto::is, read: assetto::read },
    Game { name: "BeamNG.drive", is: beam::is, read: beam::read },
    Game { name: "Forza Horizon 2 to 6 and Forza Motorsport 5 to 8", is: forza::is, read: forza::read },
    Game { name: "Forza Horizon and Forza Motorsport 4 (Xbox 360)", is: forza360::is, read: forza360::read },
    Game { name: "Grand Theft Auto V (cars of mods)", is: gta::is, read: gta::read },
    Game { name: "a model of your own (.obj)", is: obj::is, read: obj::read },
];

const HELP: &str = "uni-redsf FILE OR FOLDER ... [options]
  --to FOLDER      the folder \"mods\" of ReDSF (else: mods, here)
  --name \"NAME\"    what the car is called
  --like NUMBER    the car of the game it drives and sounds like (else ReDSF takes the nearest one, or 62 when nothing is known about the car)
  --skin NAME      Assetto Corsa: the skin it comes with. BeamNG.drive: the configuration (or CAR/CONFIGURATION).
                   GTA V: which of several cars
  --game FOLDER    BeamNG.drive: where the game lies, for the parts its cars share (else it is looked for)
  --tyres SIZE     Forza: 205/60R14, or 205/60R14,225/50R15 for front and rear (else from gamedb.slt of the game)
  --view FILE.png  also a picture of it. With a .car file: only that";

/// Folders and files with letters that every system takes
fn key(name: &str) -> String { let k = name.to_lowercase().chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect::<String>().split('-').filter(|w| !w.is_empty()).collect::<Vec<_>>().join("-"); if k.is_empty() { "car".into() } else { k } }

fn one(path: &Path, to: &Path, ask: &Ask, view: Option<&Path>) -> Res<()> {
    let say = |e: std::io::Error| format!("{}: {e}", path.display());
    let look = |c: &car::Car, f: &Path| -> Res<()> { view::picture(c, 960, 540, 0)?.save(f).map_err(|e| format!("{}: {e}", f.display())) };
    if path.extension().is_some_and(|e| e == "car") { let c = car::Car::read(&fs::read(path).map_err(say)?)?; println!("{} (from {}): {} triangles", c.name, c.from, c.triangles()); return view.map_or(Ok(()), |f| look(&c, f)); }
    fs::metadata(path).map_err(say)?;
    if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("7z") || e.eq_ignore_ascii_case("rar")) { return Err("unpack this archive first and give the folder of the car".into()); }
    let g = GAMES.iter().find(|g| (g.is)(path)).ok_or_else(|| format!("no car that is known here. Known: {}", GAMES.iter().map(|g| g.name).collect::<Vec<_>>().join(", ")))?;
    let mut d = (g.read)(path, ask)?;
    let key = key(&d.car.name);
    let dir = to.join(&key);
    let about = dir.join("cars").join(format!("{key}.specs"));
    let known = d.specs.is_some() || about.exists();
    d.car.like = ask.like.unwrap_or(if known { 0 } else { 62 });
    if !known { d.left.push("how the car drives: nothing was found, so it drives like the one it is based on".into()); }
    let b = d.car.bytes();
    let c = car::Car::read(&b).map_err(|e| format!("what came out is not right ({e}); this is a mistake of the importer"))?;
    let bad = |e: std::io::Error| format!("{}: {e}", dir.display());
    fs::create_dir_all(dir.join("cars")).map_err(bad)?;
    fs::write(dir.join("cars").join(format!("{key}.car")), &b).map_err(bad)?;
    // an older file may have been changed by hand: it stays
    if let Some(s) = &d.specs { if about.exists() { d.left.push(format!("{} is there already and stays as it is", about.display())); } else { fs::write(&about, s.text()).map_err(bad)?; } }
    let note = dir.join("mod.txt");
    if !note.exists() { fs::write(&note, format!("name = {}\nabout = A car from {}, made from your own files. Do not pass it on without a yes of its author\n", c.name, g.name)).map_err(bad)?; }
    println!("{}: from {}, {} triangles, {} surfaces, {} pictures, {} paints, wheels {:.0} and {:.0} cm, drives like {}, {:.1} MB\n  {}", c.name, g.name, c.triangles(), c.surfaces.len(), c.pictures.len(), c.paints.len(), c.wheels[0].1 * 200., c.wheels[2].1 * 200., match c.like { 0 => "itself, with the sound of the nearest car".into(), n => format!("car {n}") }, b.len() as f64 / 1e6, dir.display());
    for l in d.left { println!("  note: {l}"); }
    view.map_or(Ok(()), |f| look(&c, f))
}

fn main() {
    let mut a = std::env::args().skip(1);
    let (mut files, mut to, mut ask, mut view) = (vec![], PathBuf::from("mods"), Ask::default(), None);
    while let Some(x) = a.next() {
        let mut next = || a.next().unwrap_or_else(|| { eprintln!("{x} needs something after it\n\n{HELP}"); exit(2) });
        match x.as_str() {
            "--to" => to = next().into(), "--name" => ask.name = Some(next()), "--skin" => ask.skin = Some(next()), "--tyres" => ask.tyres = Some(next()), "--view" => view = Some(PathBuf::from(next())),
            "--game" => ask.game = Some(next().into()),
            "--like" => ask.like = Some(next().parse().unwrap_or_else(|_| { eprintln!("--like: the number of a car"); exit(2) })),
            "--help" | "-h" => { println!("{HELP}"); return; }
            o if o.starts_with("--") => { eprintln!("{o} is not known\n\n{HELP}"); exit(2) }
            f => files.push(PathBuf::from(f)),
        }
    }
    if files.is_empty() { println!("{HELP}"); exit(2); }
    let mut wrong = 0;
    for f in &files { if let Err(e) = one(f, &to, &ask, view.as_deref()) { eprintln!("{}: {e}", f.display()); wrong += 1; } }
    if wrong > 0 { exit(1); }
    println!("Switch it on in ReDSF under Mods and start again");
}
