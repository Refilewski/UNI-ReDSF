//! A picture of a car without the game, to see what an importer made. Not how ReDSF draws it: one lamp, no shadows, no real reflections
use crate::{car::*, math::*, pic::Pic, Res};

pub fn picture(c: &Car, w: usize, h: usize, paint: usize) -> Res<image::RgbaImage> {
    let pics: Vec<Pic> = c.pictures.iter().map(|p| Pic::read(p, "a picture of the car").map(|p| p.within(2048))).collect::<Res<_>>()?;
    let mut out = image::RgbaImage::new(w as u32 * 2, h as u32 * 2);
    let views: [(f32, f32, f32); 4] = [(35., 12., 1.), (215., 14., 1.), (90., 4., 1.), (0., 50., 1.)];
    let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
    for d in c.piles.iter().flat_map(|p| &p.dots) { for k in 0..3 { lo[k] = lo[k].min(d.p[k]); hi[k] = hi[k].max(d.p[k]); } }
    let mid: P = std::array::from_fn(|k| (lo[k] + hi[k]) / 2.);
    let long = (hi[2] - lo[2]).max(1.);
    let coat = c.paints.get(paint).or(c.paints.first()).map_or([0.3, 0.02, 0.02], |p| p.0);
    const S: usize = 2;
    for (n, (turn, up, near)) in views.into_iter().enumerate() {
        let (a, b) = (turn.to_radians(), up.to_radians());
        let back = [a.sin() * b.cos(), b.sin(), a.cos() * b.cos()]; // from the car to the eye
        let side = unit(across([0., 1., 0.], back));
        let top = across(back, side);
        let eye = plus(mid, back, long * 1.6 * near);
        let (sw, sh) = (w * S, h * S);
        let mut deep = vec![f32::MAX; sw * sh];
        let mut px: Vec<P> = (0..sw * sh).map(|i| { let t = (i / sw) as f32 / sh as f32; [0.32 + 0.2 * t, 0.35 + 0.2 * t, 0.4 + 0.18 * t] }).collect();
        let k = sw as f32 * 1.35;
        let sun = unit([0.5, 0.8, 0.45]);
        let mut order: Vec<&Pile> = c.piles.iter().collect();
        order.sort_by_key(|p| match c.surfaces[p.surface as usize].kind { Kind::Decal => 1, Kind::Glass => 2, _ => 0 });
        for p in order {
            let s = &c.surfaces[p.surface as usize];
            let (solid, away) = (!matches!(s.kind, Kind::Glass | Kind::Decal), if s.inside { 0.06 } else if s.kind == Kind::Decal { -0.004 } else { 0. });
            for t in p.index.chunks_exact(3) {
                let d = [0, 1, 2].map(|i| &p.dots[t[i] as usize]);
                let q = d.map(|d| { let v = plus(d.p, eye, -1.); let z = -along(v, back); [sw as f32 / 2. + along(v, side) / z * k, sh as f32 / 2. - along(v, top) / z * k, z] });
                if q.iter().any(|q| q[2] < 0.1) { continue; }
                let area = (q[1][0] - q[0][0]) * (q[2][1] - q[0][1]) - (q[1][1] - q[0][1]) * (q[2][0] - q[0][0]);
                if area.abs() < 1e-6 { continue; }
                let f = |i: usize, g: fn(f32, f32) -> f32| q[0][i].min(1e9).max(-1e9).pipe(|a| g(g(a, q[1][i]), q[2][i]));
                let (x0, x1, y0, y1) = (f(0, f32::min).max(0.) as usize, f(0, f32::max).min(sw as f32 - 1.) as usize, f(1, f32::min).max(0.) as usize, f(1, f32::max).min(sh as f32 - 1.) as usize);
                for y in y0..=y1 { for x in x0..=x1 {
                    let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
                    let e = |a: usize, b: usize| ((q[b][0] - q[a][0]) * (fy - q[a][1]) - (q[b][1] - q[a][1]) * (fx - q[a][0])) / area;
                    let g = [e(1, 2), e(2, 0), e(0, 1)];
                    if g.iter().any(|x| *x < 0.) { continue; }
                    let iz = g[0] / q[0][2] + g[1] / q[1][2] + g[2] / q[2][2];
                    let z = 1. / iz;
                    let at = y * sw + x;
                    if z + away >= deep[at] { continue; }
                    let g = [0, 1, 2].map(|i| g[i] / q[i][2] * z);
                    let mix = |v: [f32; 3]| v[0] * g[0] + v[1] * g[1] + v[2] * g[2];
                    let mut n = unit(std::array::from_fn(|k| mix([d[0].n[k], d[1].n[k], d[2].n[k]])));
                    let eyed = back;
                    if along(n, eyed) < 0. { n = n.map(|x| -x); }
                    let (c4, has) = match s.picture { Some(i) => { let c = pics[i as usize].at([0, 1].map(|k| mix([d[0].uv[k], d[1].uv[k], d[2].uv[k]]))); ([linear(c[0] as f32 / 255.), linear(c[1] as f32 / 255.), linear(c[2] as f32 / 255.), c[3] as f32 / 255.], true) } None => ([s.colour[0], s.colour[1], s.colour[2], 1.], false) };
                    let _ = has;
                    let ne = along(n, eyed).clamp(0., 1.);
                    let bounce = plus(n.map(|x| x * 2. * along(n, eyed)), eyed, -1.);
                    let sky = |v: P| if v[1] > 0.02 { [0.55 + 0.35 * v[1], 0.6 + 0.35 * v[1], 0.7 + 0.3 * v[1]] } else { [0.12, 0.12, 0.12] };
                    let light = 0.45 + 0.25 * n[1] + 0.9 * along(n, sun).max(0.);
                    let shine = along(bounce, sun).max(0.);
                    let (col, a) = match s.kind {
                        Kind::Paint => { let f = 0.04 + 0.96 * (1. - ne).powi(5); let e = sky(bounce); (std::array::from_fn(|k| c4[0] * (1. + c4[2] * (coat[k] - 1.)) * light + e[k] * f + shine.powi(300) * 0.8), 1.) }
                        Kind::Glass => { let f = (0.04 + 0.96 * (1. - ne).powi(5)) * 1.3; let e = sky(bounce); (std::array::from_fn(|k| c4[0] * light + e[k] * f * c4[1]), (c4[2] + f).min(1.)) }
                        Kind::Chrome => { let e = sky(bounce); (std::array::from_fn(|k| e[k] * c4[k]), 1.) }
                        _ => { let f = s.reflect * (s.f0 + (1. - s.f0) * (1. - ne).powi(5)); let e = sky(bounce); (std::array::from_fn(|k| c4[k] * light + e[k] * f + s.spec * shine.powf(s.power) * 0.5), if s.kind == Kind::Decal { c4[3] } else { 1. }) }
                    };
                    let col: P = col;
                    if solid { deep[at] = z + away; }
                    px[at] = std::array::from_fn(|k| px[at][k] * (1. - a) + col[k] * a);
                } }
            }
        }
        for y in 0..h { for x in 0..w {
            let mut s = [0.; 3];
            for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] { let c = px[(y * S + dy) * sw + x * S + dx]; for k in 0..3 { s[k] += screen(c[k]) / 4.; } }
            let c = s.map(|x| (x * 255.) as u8);
            out.put_pixel((x + n % 2 * w) as u32, (y + n / 2 * h) as u32, image::Rgba([c[0], c[1], c[2], 255]));
        } }
    }
    Ok(out)
}
trait Pipe: Sized { fn pipe<R>(self, f: impl FnOnce(Self) -> R) -> R { f(self) } }
impl Pipe for f32 {}
