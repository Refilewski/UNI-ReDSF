//! What a car is like for real: weight, engine, gears. Written beside the car as `cars/<name>.specs`, which people can read and change; ReDSF turns it into the
//! handling of Driver: San Francisco (`handling.rs` there), so nothing of Driver has to be known here. docs/handling.md.
//! Which column of Forza's database means what: driversf-forza (MIT), src/dsfforza/build/handling.py
use rusqlite::{Connection, OpenFlags, Row};
use std::{collections::HashMap, fmt::Write, fs, path::Path};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Drive { Front, Rear, All }
/// SI units; torque in Nm, top in km/h, lock in degrees. gears: engine turns for one turn of the shaft, without the last gear (`last`). box_: width, height and length of a block that is as hard to turn as the car
#[derive(Clone, Default, PartialEq, Debug)]
pub struct Specs {
    pub mass: f64, pub front: Option<f64>, pub height: Option<f64>, pub box_: Option<[f64; 3]>, pub drive: Option<Drive>, pub front_share: Option<f64>, pub radius: Option<f64>,
    pub curve: Vec<(f64, f64)>, pub redline: Option<f64>, pub gears: Vec<f64>, pub last: Option<f64>, pub reverse: Option<f64>, pub shift: Option<f64>, pub top: Option<f64>, pub lock: Option<f64>, pub to_60: Option<f64>, pub to_100: Option<f64>,
}

impl Specs {
    /// Numbers without sense go, so one bad value does not spoil the others. None: not even the weight is known
    pub fn tidy(mut self) -> Option<Specs> {
        let keep = |x: &mut Option<f64>, lo: f64, hi: f64| if x.is_some_and(|v| !(lo..=hi).contains(&v)) { *x = None; };
        if !(150. ..=30_000.).contains(&self.mass) { return None; }
        keep(&mut self.front, 0.2, 0.8); keep(&mut self.height, 0.1, 2.); keep(&mut self.front_share, 0., 1.); keep(&mut self.radius, 0.1, 1.); keep(&mut self.redline, 1000., 25_000.); keep(&mut self.last, 0.3, 20.); keep(&mut self.shift, 0.01, 3.); keep(&mut self.top, 30., 600.); keep(&mut self.lock, 10., 75.); keep(&mut self.to_60, 0.5, 60.); keep(&mut self.to_100, 1., 200.);
        self.reverse = self.reverse.map(f64::abs); keep(&mut self.reverse, 0.3, 20.);
        if self.box_.is_some_and(|b| b.iter().any(|x| !(0.2..=20.).contains(x))) { self.box_ = None; }
        self.curve.retain(|c| (0. ..=25_000.).contains(&c.0) && (0. ..=20_000.).contains(&c.1));
        self.curve.sort_by(|a, b| a.0.total_cmp(&b.0));
        if self.curve.len() < 2 || self.curve.iter().all(|c| c.1 <= 0.) { self.curve.clear(); }
        if self.gears.iter().any(|g| !(0.1..=30.).contains(g)) || self.gears.len() > 12 { self.gears.clear(); }
        Some(self)
    }
    pub fn text(&self) -> String {
        let mut t = String::from("# What this car is like for real. ReDSF makes the handling of Driver from it; take a line away and that part comes from the car it is like.\n# Everything can be changed. Finer changes, in the numbers of the game: handling.txt\n");
        let round = |x: f64| { let s = format!("{x:.4}"); s.trim_end_matches('0').trim_end_matches('.').to_string() };
        let mut put = |k: &str, v: Option<f64>, what: &str| if let Some(v) = v { let _ = writeln!(t, "{k} = {}   # {what}", round(v)); };
        put("mass", Some(self.mass), "kg"); put("front", self.front, "share of the weight on the front wheels"); put("height", self.height, "centre of mass above the road, m"); put("radius", self.radius, "driven wheels, m"); put("front_share", self.front_share, "how much of the drive goes to the front"); put("redline", self.redline, "turns a minute"); put("last", self.last, "ratio of the last gear"); put("reverse", self.reverse, "ratio"); put("shift", self.shift, "a change of gear, s"); put("top", self.top, "km/h"); put("lock", self.lock, "how far the wheels turn, degrees"); put("to_60", self.to_60, "0 to 60 mph in the other game, s: only to compare"); put("to_100", self.to_100, "0 to 100 mph there, s: only to compare");
        if let Some(d) = self.drive { let _ = writeln!(t, "drive = {}   # front, rear or all", match d { Drive::Front => "front", Drive::Rear => "rear", Drive::All => "all" }); }
        if let Some(b) = self.box_ { let _ = writeln!(t, "box = {}   # width, height, length of a block as hard to turn, m", b.map(round).join(" ")); }
        if !self.gears.is_empty() { let _ = writeln!(t, "gears = {}   # ratios, first gear first", self.gears.iter().map(|g| round(*g)).collect::<Vec<_>>().join(" ")); }
        if !self.curve.is_empty() { let _ = writeln!(t, "torque = {}   # turns a minute:Nm", self.curve.iter().map(|c| format!("{:.0}:{:.1}", c.0, c.1)).collect::<Vec<_>>().join(" ")); }
        t
    }
}

// ---------------------------------------------------------------- Forza
fn number(r: &Row, k: &str) -> Option<f64> { r.get::<_, Option<f64>>(k).ok().flatten().filter(|x| x.is_finite()) }
/// Every Forza from Motorsport 4 to Horizon 2 has these tables
pub fn forza(db: &Path, car: &str) -> Option<Specs> {
    let c = Connection::open_with_flags(db, OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX).ok()?;
    let mut s = Specs::default();
    let (id, peak, tyre) = c.query_row("SELECT * FROM Data_Car WHERE lower(MediaName) = lower(?)", [car], |r| {
        let n = |k: &str| number(r, k);
        s.mass = n("CurbWeight").unwrap_or(0.) * 100.; s.front = n("WeightDistribution"); s.top = n("TopSpeed-mph").map(|v| v * 1.609344); s.lock = n("SteerMaxAngle"); s.to_60 = n("SimTimeTo60MPH"); s.to_100 = n("SimTimeTo100MPH");
        let round = |a: &str, b: &str, d: &str| Some(n(d)? * 0.0127 + n(a)? * n(b)? / 1e5);
        Ok((r.get::<_, i64>("Id")?, n("SimPeakTorque").map(|t| t * 100.), [round("FrontTireWidthMM", "FrontTireAspect", "FrontWheelDiameterIN"), round("RearTireWidthMM", "RearTireAspect", "RearWheelDiameterIN")]))
    }).ok()?;
    let part = |sql: &str, id: i64| c.query_row(sql, [id], |r| r.get::<_, i64>(0)).ok();
    if let Some(body) = part("SELECT CarBodyID FROM List_UpgradeCarBody WHERE Ordinal = ? AND IsStock = 1", id) {
        let _ = c.query_row("SELECT * FROM List_UpgradeCarBodyWeight WHERE CarBodyId = ? AND IsStock = 1", [body], |r| { let n = |k: &str| number(r, k); s.mass = n("Mass").unwrap_or(s.mass); s.front = n("CMBackFront").or(s.front); s.height = n("CMHeight"); s.box_ = (|| Some([n("BlockDimX")?, n("BlockDimY")?, n("BlockDimZ")?]))(); Ok(()) });
    }
    if let Some(train) = part("SELECT DrivetrainID FROM List_UpgradeDrivetrain WHERE Ordinal = ? AND IsStock = 1", id) {
        s.drive = match part("SELECT DrivetypeID FROM Data_Drivetrain WHERE DrivetrainID = ?", train) { Some(1) => Some(Drive::Front), Some(2) => Some(Drive::Rear), Some(3) => Some(Drive::All), _ => None };
        let _ = c.query_row("SELECT * FROM List_UpgradeDrivetrainTransmission WHERE DrivetrainID = ? AND IsStock = 1", [train], |r| {
            let n = |k: &str| number(r, k);
            // number 0 is the reverse gear, and it counts as one of NumGears
            s.reverse = n("GearRatio0").filter(|g| *g < 0.); s.last = n("FinalDriveRatio"); s.shift = n("GearShiftTime"); s.gears = (1..n("NumGears").unwrap_or(0.) as usize).filter_map(|i| n(&format!("GearRatio{i}"))).filter(|g| *g > 0.).collect(); Ok(())
        });
        if s.drive == Some(Drive::All) { s.front_share = c.query_row("SELECT * FROM List_UpgradeDrivetrainDifferential WHERE DrivetrainID = ? AND IsStock = 1", [train], |r| Ok(number(r, "RearToqueSplit"))).ok().flatten().map(|x| 1. - x); }
    }
    s.radius = match (s.drive, tyre) { (Some(Drive::Front), t) => t[0], (Some(Drive::All), [Some(f), Some(r)]) => { let q = s.front_share.unwrap_or(0.5); Some(q * f + (1. - q) * r) } (_, t) => t[1] };
    if let Some(engine) = part("SELECT EngineID FROM List_UpgradeEngine WHERE Ordinal = ? AND IsStock = 1", id) {
        let cam = c.query_row("SELECT * FROM List_UpgradeEngineCamshaft WHERE EngineID = ? AND IsStock = 1", [engine], |r| { s.redline = number(r, "RedlineRPM"); Ok((number(r, "TorqueCurveMaxRPM"), r.get::<_, i64>("TorqueCurveFullThrottleID")?)) }).ok();
        if let Some((Some(end), curve)) = cam {
            let l = c.query_row("SELECT * FROM List_TorqueCurve WHERE TorqueCurveID = ?", [curve], |r| { let n = number(r, "NumTorqueValues").unwrap_or(0.) as usize; Ok((0..n).filter_map(|i| Some((end * i as f64 / (n.max(2) - 1) as f64, number(r, &format!("v{i}"))? * number(r, "TorqueScale")?))).collect::<Vec<_>>()) }).unwrap_or_default();
            // behind the peak a value below 0 ends the curve; turbos and other parts are only in the peak that the game worked out itself
            let red = s.redline.unwrap_or(end); let best = l.iter().enumerate().max_by(|a, b| a.1.1.total_cmp(&b.1.1)).map_or(0, |b| b.0); let stop = l.iter().skip(best).position(|q| q.1 <= 0.).map_or(l.len(), |i| best + i);
            let l = &l[..stop]; let top = l.iter().filter(|q| q.0 <= red + 1.).map(|q| q.1).fold(0., f64::max); let k = peak.filter(|p| *p > 0. && top > 0.).map_or(1., |p| p / top);
            s.curve = few(&l.iter().map(|q| (q.0, q.1 * k)).collect::<Vec<_>>());
        }
    }
    s.tidy()
}
/// A curve of at most some 25 points, with its peaks of torque and power
pub fn few(l: &[(f64, f64)]) -> Vec<(f64, f64)> {
    if l.len() <= 25 { return l.to_vec(); }
    let best = |f: &dyn Fn(&(f64, f64)) -> f64| l.iter().enumerate().max_by(|a, b| f(a.1).total_cmp(&f(b.1))).map_or(0, |b| b.0);
    let mut i: Vec<usize> = (0..23).map(|i| i * (l.len() - 1) / 22).chain([best(&|q| q.1), best(&|q| q.0 * q.1)]).collect();
    i.sort(); i.dedup(); i.into_iter().map(|i| l[i]).collect()
}

// ---------------------------------------------------------------- Assetto Corsa
/// The sections of an .ini, in capitals
fn ini(t: &str) -> HashMap<(String, String), String> {
    let (mut m, mut at) = (HashMap::new(), String::new());
    for l in t.lines() { let l = l.split(';').next().unwrap_or("").trim(); if let Some(s) = l.strip_prefix('[') { at = s.trim_end_matches(']').trim().to_uppercase(); } else if let Some((k, v)) = l.split_once('=') { m.insert((at.clone(), k.trim().to_uppercase()), v.trim().to_string()); } }
    m
}
/// "1240 kg", "250km/h", "1,240": the number at the beginning
fn amount(s: &str) -> Option<f64> { let s = s.trim(); s[..s.find(|c: char| !c.is_ascii_digit() && c != '.').unwrap_or(s.len())].parse().ok() }
/// The text behind "key": in a .json, which in many mods is not quite right, so it is only looked through
fn after<'a>(t: &'a str, key: &str) -> Option<&'a str> { let i = t.to_lowercase().find(&format!("\"{}\"", key.to_lowercase()))?; Some(t.get(i + key.len() + 2..)?.trim_start().strip_prefix(':')?.trim_start()) }
/// dir: the folder of the car. The folder `data` has everything; it is there in some mods only, others have it packed as data.acd, which is not opened. Then `ui/ui_car.json` tells weight, engine and top speed
pub fn assetto(dir: &Path) -> Option<Specs> {
    let read = |f: &str| fs::read(dir.join(f)).ok().map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default();
    let (ui, mut s) = (read("ui/ui_car.json"), Specs::default());
    let word = |k: &str| after(&ui, k).and_then(|t| t.strip_prefix('"')).and_then(|t| amount(t.split('"').next()?));
    s.mass = word("weight").unwrap_or(0.);
    s.top = after(&ui, "topspeed").and_then(|t| t.strip_prefix('"')?.split('"').next()).and_then(|t| Some(amount(t)? * if t.to_lowercase().contains("mph") { 1.609344 } else { 1. }));
    if let Some(t) = after(&ui, "torqueCurve") { let end = t.find("]]").or_else(|| t.find("] ]")).unwrap_or(0); let l: Vec<f64> = t[..end].split(|c: char| !c.is_ascii_digit() && c != '.').filter_map(|x| x.parse().ok()).collect(); s.curve = few(&l.chunks_exact(2).map(|q| (q[0], q[1])).collect::<Vec<_>>()); }
    let (car, sus, engine, train) = (ini(&read("data/car.ini")), ini(&read("data/suspensions.ini")), ini(&read("data/engine.ini")), ini(&read("data/drivetrain.ini")));
    let text = |m: &HashMap<(String, String), String>, a: &str, b: &str| m.get(&(a.to_string(), b.to_string())).cloned();
    let get = |m: &HashMap<(String, String), String>, a: &str, b: &str| text(m, a, b)?.parse::<f64>().ok().filter(|x| x.is_finite());
    if let Some(m) = get(&car, "BASIC", "TOTALMASS") { s.mass = m - 75.; } // with the driver
    s.box_ = text(&car, "BASIC", "INERTIA").and_then(|t| { let l: Vec<f64> = t.split(',').filter_map(|x| x.trim().parse().ok()).collect(); l.try_into().ok() });
    s.front = get(&sus, "BASIC", "CG_LOCATION");
    s.lock = (|| Some((get(&car, "CONTROLS", "STEER_LOCK")? / get(&car, "CONTROLS", "STEER_RATIO")?).abs()))();
    s.redline = get(&engine, "ENGINE_DATA", "LIMITER").filter(|x| *x > 0.);
    s.drive = match text(&train, "TRACTION", "TYPE").as_deref() { Some("FWD") => Some(Drive::Front), Some("RWD") => Some(Drive::Rear), Some(t) if t.starts_with("AWD") => Some(Drive::All), _ => None };
    s.front_share = get(&train, "AWD", "FRONT_SHARE").map(|x| x / 100.).filter(|_| s.drive == Some(Drive::All));
    s.last = get(&train, "GEARS", "FINAL"); s.reverse = get(&train, "GEARS", "GEAR_R"); s.shift = get(&train, "GEARBOX", "CHANGE_UP_TIME").map(|x| x / 1000.);
    s.gears = (1..=get(&train, "GEARS", "COUNT").unwrap_or(0.).clamp(0., 12.) as usize).map_while(|i| get(&train, "GEARS", &format!("GEAR_{i}"))).collect();
    let file = text(&engine, "HEADER", "POWER_CURVE").filter(|f| !f.contains(['/', '\\', ':'])).unwrap_or_else(|| "power.lut".into());
    let l: Vec<(f64, f64)> = read(&format!("data/{file}")).lines().filter_map(|l| { let (a, b) = l.split(';').next()?.split_once('|')?; Some((a.trim().parse().ok()?, b.trim().parse().ok()?)) }).collect();
    if l.len() > 1 {
        // the file has the engine without its turbos: each adds its pressure, in full from its own number of turns on
        let turbo: Vec<(f64, f64)> = (0..8).filter_map(|i| { let g = |k: &str| get(&engine, &format!("TURBO_{i}"), k); let most = g("MAX_BOOST")?; Some((g("WASTEGATE").filter(|w| *w > 0.).map_or(most, |w| w.min(most)), g("REFERENCE_RPM").unwrap_or(3000.).max(1.))) }).collect();
        s.curve = few(&l.iter().map(|q| (q.0, q.1 * (1. + turbo.iter().map(|t| t.0 * (q.0 / t.1).min(1.)).sum::<f64>()))).collect::<Vec<_>>());
    }
    s.tidy()
}

#[cfg(test)]
mod tests {
    use super::*;
    fn base() -> (std::path::PathBuf, std::path::PathBuf) {
        let d = std::env::temp_dir().join(format!("uni-redsf-specs-{}-{:?}", std::process::id(), std::thread::current().id())); fs::create_dir_all(d.join("data")).unwrap(); fs::create_dir_all(d.join("ui")).unwrap(); let f = d.join("gamedb.slt"); (d, f)
    }
    #[test]
    fn out_of_a_database() {
        let (d, f) = base();
        Connection::open(&f).unwrap().execute_batch("CREATE TABLE Data_Car(Id, MediaName, CurbWeight, WeightDistribution, 'TopSpeed-mph', SteerMaxAngle, SimPeakTorque, SimTimeTo60MPH, SimTimeTo100MPH, FrontTireWidthMM, FrontTireAspect, FrontWheelDiameterIN, RearTireWidthMM, RearTireAspect, RearWheelDiameterIN); INSERT INTO Data_Car VALUES(7,'X_1',14.0,0.55,150,40,4.0,5.5,12.0,200,50,16,250,40,18),(8,'LIGHT',0.1,0.5,0,0,0,0,0,0,0,0,0,0,0);
            CREATE TABLE List_UpgradeCarBody(Ordinal, IsStock, CarBodyID); INSERT INTO List_UpgradeCarBody VALUES(7,0,1),(7,1,7000); CREATE TABLE List_UpgradeCarBodyWeight(CarBodyId, IsStock, Mass, CMBackFront, CMHeight, BlockDimX, BlockDimY, BlockDimZ); INSERT INTO List_UpgradeCarBodyWeight VALUES(7000,1,1420,0.53,0.48,1.5,1.0,3.9);
            CREATE TABLE List_UpgradeDrivetrain(Ordinal, IsStock, DrivetrainID); INSERT INTO List_UpgradeDrivetrain VALUES(7,1,3); CREATE TABLE Data_Drivetrain(DrivetrainID, DrivetypeID); INSERT INTO Data_Drivetrain VALUES(3,2);
            CREATE TABLE List_UpgradeDrivetrainTransmission(DrivetrainID, IsStock, NumGears, FinalDriveRatio, GearShiftTime, GearRatio0, GearRatio1, GearRatio2, GearRatio3); INSERT INTO List_UpgradeDrivetrainTransmission VALUES(3,1,4,3.7,0.2,-3.4,3.8,2.1,1.0);
            CREATE TABLE List_UpgradeEngine(Ordinal, IsStock, EngineID); INSERT INTO List_UpgradeEngine VALUES(7,1,5); CREATE TABLE List_UpgradeEngineCamshaft(EngineID, IsStock, RedlineRPM, TorqueCurveMaxRPM, TorqueCurveFullThrottleID); INSERT INTO List_UpgradeEngineCamshaft VALUES(5,1,7000,8000,9);
            CREATE TABLE List_TorqueCurve(TorqueCurveID, NumTorqueValues, TorqueScale, v0, v1, v2, v3, v4); INSERT INTO List_TorqueCurve VALUES(9,5,100,1,1.5,2,1.8,-50);").unwrap();
        let s = forza(&f, "x_1").unwrap();
        assert_eq!((s.mass, s.front, s.height, s.drive, s.reverse, s.last, s.redline), (1420., Some(0.53), Some(0.48), Some(Drive::Rear), Some(3.4), Some(3.7), Some(7000.))); assert_eq!(s.gears, [3.8, 2.1, 1.]); assert!((s.radius.unwrap() - 0.3286).abs() < 1e-9);
        assert_eq!(s.curve, [(0., 200.), (2000., 300.), (4000., 400.), (6000., 360.)]); // twice as much as the file has, and not beyond its end
        let t = s.text(); for l in ["mass = 1420 ", "front = 0.53 ", "drive = rear ", "gears = 3.8 2.1 1 ", "torque = 0:200.0 2000:300.0 "] { assert!(t.contains(l), "{l} in {t}"); }
        assert!(forza(&f, "LIGHT").is_none() && forza(&f, "nobody").is_none()); fs::remove_dir_all(d).unwrap();
    }
    #[test]
    fn out_of_assetto_corsa() {
        let (d, _) = base(); let w = |f: &str, t: &str| fs::write(d.join(f), t).unwrap();
        assert!(assetto(&d).is_none());
        w("ui/ui_car.json", "{ \"name\": \"X\", \"specs\": { \"bhp\": \"200bhp\", \"weight\": \"1250 kg\", \"topspeed\": \"140mph\" }, \"torqueCurve\": [[\"0\",\"100\"],[\"3000\",\"250\"],[\"6000\",\"200\"]], \"powerCurve\": [[\"0\",\"0\"]] }");
        let s = assetto(&d).unwrap(); assert_eq!((s.mass, s.curve.len(), s.gears.len()), (1250., 3, 0)); assert!((s.top.unwrap() - 225.3).abs() < 0.1);
        w("data/car.ini", "[BASIC]\nTOTALMASS=1275 ; with the driver\nINERTIA=1.7,1.2,4.0\n[CONTROLS]\nSTEER_LOCK=450\nSTEER_RATIO=-15\n"); w("data/suspensions.ini", "[BASIC]\nCG_LOCATION=0.52\n"); w("data/engine.ini", "[HEADER]\nPOWER_CURVE=power.lut\n[ENGINE_DATA]\nLIMITER=7200\n[TURBO_0]\nMAX_BOOST=1.0\nWASTEGATE=0.5\nREFERENCE_RPM=4000\n");
        w("data/power.lut", "0|100\n2000|200\n4000|240\n7000|200\n"); w("data/drivetrain.ini", "[TRACTION]\nTYPE=RWD\n[GEARS]\nCOUNT=3\nGEAR_R=-3.1\nGEAR_1=3.2\nGEAR_2=1.9\nGEAR_3=1.0\nFINAL=4.1\n[GEARBOX]\nCHANGE_UP_TIME=150\n");
        let s = assetto(&d).unwrap(); assert_eq!((s.mass, s.lock, s.drive, s.shift, s.reverse), (1200., Some(30.), Some(Drive::Rear), Some(0.15), Some(3.1))); assert_eq!(s.gears, [3.2, 1.9, 1.]); assert_eq!(s.curve, [(0., 100.), (2000., 250.), (4000., 360.), (7000., 300.)]);
        fs::remove_dir_all(d).unwrap();
    }
}
