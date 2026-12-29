//! The database of the cars that every Forza has (`gamedb.slt`, SQLite): sizes of the tyres, and on the Xbox 360 where the wheels stand. Only read
use rusqlite::{Connection, OpenFlags};
use std::{fs, path::{Path, PathBuf}};

/// The database of the game a car lies in: some folders above it
pub fn near(car: &Path) -> Option<PathBuf> {
    let car = fs::canonicalize(car).ok()?;
    let inside = |dir: &Path, name: &str| fs::read_dir(dir).ok()?.flatten().find(|e| e.file_name().to_string_lossy().eq_ignore_ascii_case(name)).map(|e| e.path());
    car.ancestors().skip(1).take(4).find_map(|d| [("", "gamedb.slt"), ("db", "gamedb.slt"), ("stripped", "gamedb.slt"), ("stripped", "gamedbRC.slt")].iter().find_map(|(sub, name)| if sub.is_empty() { inside(d, name) } else { inside(&inside(d, sub)?, name) }))
}
fn row<const N: usize>(db: &Path, sql: &str, car: &str) -> Option<[f32; N]> {
    let c = Connection::open_with_flags(db, OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX).ok()?;
    let v = c.query_row(sql, [car], |r| { let mut o = [0f32; N]; for (i, x) in o.iter_mut().enumerate() { *x = r.get::<_, Option<f64>>(i)?.unwrap_or(0.) as f32; } Ok(o) }).ok()?;
    v.iter().all(|x| x.is_finite()).then_some(v)
}
/// Front and rear: width in metres, height of the side in metres, rim in inches
pub fn tyres(db: &Path, car: &str) -> Option<[[f32; 3]; 2]> {
    let v: [f32; 6] = row(db, "SELECT FrontTireWidthMM, FrontTireAspect, FrontWheelDiameterIN, RearTireWidthMM, RearTireAspect, RearWheelDiameterIN FROM Data_Car WHERE lower(MediaName) = lower(?)", car)?;
    let one = |i: usize| [v[i] / 1000., v[i] * v[i + 1] / 1e5, v[i + 2]];
    let good = |t: &[f32; 3]| (0.05..0.6).contains(&t[0]) && (0.01..0.3).contains(&t[1]) && (8. ..=30.).contains(&t[2]);
    let l = [one(0), one(3)];
    l.iter().all(good).then_some(l)
}
/// How the wheels stand, in metres: wheelbase, its middle along the car, outer track in front and behind, how far the ground is below 0
pub struct Stand { pub base: f32, pub mid: f32, pub track: [f32; 2], pub ground: f32 }
pub fn stand(db: &Path, car: &str) -> Option<Stand> {
    let v: [f32; 7] = row(db, "SELECT b.ModelWheelbase, b.BottomCenterWheelbasePosZ, b.ModelFrontTrackOuter, b.ModelRearTrackOuter, b.ModelFrontStockRideHeight, b.ModelRearStockRideHeight, b.BottomCenterWheelbasePosy FROM Data_Car c JOIN Data_CarBody b ON b.Id = c.Id * 1000 WHERE lower(c.MediaName) = lower(?)", car)?;
    (v[0] > 0.5 && v[2] > 0.5).then(|| Stand { base: v[0], mid: v[1], track: [v[2], if v[3] > 0.5 { v[3] } else { v[2] }], ground: (v[4] + v[5]) / 2. - v[6].min(0.) })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_database_beside_the_car() {
        let d = std::env::temp_dir().join(format!("uni-redsf-db-{}", std::process::id()));
        fs::create_dir_all(d.join("Media/cars")).unwrap(); fs::create_dir_all(d.join("Media/DB")).unwrap(); fs::write(d.join("Media/cars/X_1.zip"), b"").unwrap();
        assert!(near(&d.join("Media/cars/X_1.zip")).is_none());
        let f = d.join("Media/DB/gamedb.slt");
        Connection::open(&f).unwrap().execute_batch("CREATE TABLE Data_Car(Id, MediaName, FrontTireWidthMM, FrontTireAspect, FrontWheelDiameterIN, RearTireWidthMM, RearTireAspect, RearWheelDiameterIN); INSERT INTO Data_Car VALUES(7,'X_1',205,60,14,225,50,15),(8,'BAD',0,0,0,0,0,0);
            CREATE TABLE Data_CarBody(Id, ModelWheelbase, BottomCenterWheelbasePosZ, ModelFrontTrackOuter, ModelRearTrackOuter, ModelFrontStockRideHeight, ModelRearStockRideHeight, BottomCenterWheelbasePosy); INSERT INTO Data_CarBody VALUES(7000,2.5,0.1,1.7,NULL,0.12,0.14,-0.05);").unwrap();
        let g = near(&d.join("Media/cars/X_1.zip")).unwrap();
        let t = tyres(&g, "x_1").unwrap(); assert!((t[0][0] - 0.205).abs() < 1e-6 && (t[1][1] - 0.1125).abs() < 1e-6 && t[1][2] == 15.);
        assert!(tyres(&g, "BAD").is_none() && tyres(&g, "nobody").is_none());
        let s = stand(&g, "X_1").unwrap(); assert!(s.track == [1.7, 1.7] && (s.ground - 0.18).abs() < 1e-6);
        fs::remove_dir_all(d).unwrap();
    }
}
