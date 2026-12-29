//! COLLADA (`.dae`): shapes with their materials, as BeamNG.drive and Blender write them. An open standard of Khronos; written anew after its specification
use crate::{math::*, Res};
use std::collections::HashMap;

struct El<'a> { name: &'a str, has: Vec<(&'a str, &'a str)>, kids: Vec<usize>, text: &'a str }
struct Tree<'a>(Vec<El<'a>>);
impl<'a> Tree<'a> {
    fn read(t: &'a str) -> Res<Tree<'a>> {
        let mut l = vec![El { name: "", has: vec![], kids: vec![], text: "" }];
        let (mut open, mut at) = (vec![0usize], 0);
        while let Some(i) = t[at..].find('<') {
            let s = at + i;
            let now = *open.last().unwrap();
            if l[now].text.is_empty() { l[now].text = t[at..s].trim(); }
            let rest = &t[s..];
            let skip = |end: &str| rest.find(end).map(|e| s + e + end.len()).ok_or("the file ends too early");
            if rest.starts_with("<!--") { at = skip("-->")?; continue; }
            if rest.starts_with("<?") || rest.starts_with("<!") { at = skip(">")?; continue; }
            at = skip(">")?;
            let tag = &t[s + 1..at - 1];
            if tag.starts_with('/') { if open.len() < 2 { return Err("an end without a beginning".into()); } open.pop(); continue; }
            let (tag, closed) = tag.strip_suffix('/').map_or((tag, false), |t| (t, true));
            let (name, mut more) = tag.split_once(char::is_whitespace).unwrap_or((tag, ""));
            let mut has = vec![];
            while let Some((k, v)) = more.split_once('=') { let v = v.trim_start(); let Some(q) = v.chars().next().filter(|q| *q == '"' || *q == '\'') else { break }; let Some(e) = v[1..].find(q) else { break }; has.push((k.trim(), &v[1..1 + e])); more = &v[e + 2..]; }
            if open.len() > 100 { return Err("a tree without an end".into()); }
            l.push(El { name, has, kids: vec![], text: "" });
            let n = l.len() - 1;
            l[now].kids.push(n);
            if !closed { open.push(n); }
        }
        Ok(Tree(l))
    }
    fn has(&self, i: usize, k: &str) -> &'a str { self.0[i].has.iter().find(|h| h.0 == k).map_or("", |h| h.1) }
    fn kids<'b>(&'b self, i: usize, name: &'b str) -> impl Iterator<Item = usize> + 'b { self.0[i].kids.iter().copied().filter(move |&k| self.0[k].name == name) }
    fn kid(&self, i: usize, name: &str) -> Option<usize> { self.0[i].kids.iter().copied().find(|&k| self.0[k].name == name) }
    fn floats(&self, i: usize) -> Vec<f32> { self.0[i].text.split_ascii_whitespace().map(|x| x.parse().unwrap_or(f32::NAN)).collect() }
}

/// Every <Item> of an XML file as a table: names in small letters, and what stands in `value="..."` or between the tags
pub fn items(t: &str) -> Res<Vec<HashMap<String, String>>> {
    let t = Tree::read(t.trim_start_matches('\u{feff}'))?;
    Ok((0..t.0.len()).filter(|&i| t.0[i].name == "Item").map(|i| t.0[i].kids.iter().map(|&k| (t.0[k].name.to_lowercase(), plain(match t.has(k, "value") { "" => t.0[k].text, v => v }))).collect()).collect())
}

/// Corners: place, direction, place in the picture (counted from its top)
/// at: where its node stands, the point it turns about
pub struct Shape { pub at: P, pub material: String, pub corners: Vec<(P, P, [f32; 2])> }
fn plain(s: &str) -> String { if s.contains('&') { s.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&apos;", "'").replace("&amp;", "&") } else { s.into() } }

/// Every shape that `want` asks for by the name of its node. +z up, metres
pub fn read(text: &str, want: &dyn Fn(&str) -> bool) -> Res<HashMap<String, Vec<Shape>>> {
    let t = Tree::read(text)?;
    let root = t.kid(0, "COLLADA").ok_or("not a COLLADA file")?;
    let asset = t.kid(root, "asset");
    let size: f32 = asset.and_then(|a| t.kid(a, "unit")).and_then(|u| t.has(u, "meter").parse().ok()).filter(|x: &f32| *x > 1e-6 && *x < 1e6).unwrap_or(1.);
    let up = asset.and_then(|a| t.kid(a, "up_axis")).map_or("Y_UP", |u| t.0[u].text);
    let s = size;
    // rows: where x, y and z of the file go
    let over: Turn = match up { "Z_UP" => [s, 0., 0., 0., 0., s, 0., 0., 0., 0., s, 0., 0., 0., 0., 1.], "X_UP" => [0., s, 0., 0., -s, 0., 0., 0., 0., 0., s, 0., 0., 0., 0., 1.], _ => [s, 0., 0., 0., 0., 0., s, 0., 0., -s, 0., 0., 0., 0., 0., 1.] };
    let mut ids = HashMap::new();
    for (i, e) in t.0.iter().enumerate() { if matches!(e.name, "geometry" | "material" | "source" | "vertices" | "node") { ids.entry(t.has(i, "id")).or_insert(i); } }
    let mut out: HashMap<String, Vec<Shape>> = HashMap::new();
    for lib in t.kids(root, "library_visual_scenes") { for scene in t.kids(lib, "visual_scene") {
        let mut todo: Vec<(usize, Turn, usize)> = t.kids(scene, "node").map(|n| (n, over, 0)).collect();
        while let Some((n, m, deep)) = todo.pop() {
            if deep > 60 || t.has(n, "type") == "JOINT" { continue; }
            let mut m = m;
            for &k in &t.0[n].kids {
                let v = || { let v = t.floats(k); if v.iter().all(|x| x.is_finite()) { v } else { vec![] } };
                let own: Turn = match (t.0[k].name, v().as_slice()) {
                    ("matrix", v) if v.len() == 16 => std::array::from_fn(|i| v[i % 4 * 4 + i / 4]),
                    ("translate", v) if v.len() == 3 => { let mut o = STILL; o[12..15].copy_from_slice(v); o }
                    ("scale", v) if v.len() == 3 => { let mut o = STILL; for k in 0..3 { o[k * 5] = v[k]; } o }
                    ("rotate", v) if v.len() == 4 => about([v[0], v[1], v[2]], v[3]),
                    _ => continue,
                };
                m = then(&own, &m);
            }
            todo.extend(t.kids(n, "node").map(|k| (k, m, deep + 1)));
            let name = plain(if t.has(n, "name").is_empty() { t.has(n, "id") } else { t.has(n, "name") });
            if !want(&name) { continue; }
            for g in t.kids(n, "instance_geometry") {
                let Some(&geo) = ids.get(t.has(g, "url").trim_start_matches('#')) else { continue };
                let mut names = HashMap::new();
                for b in t.kids(g, "bind_material") { for c in t.kids(b, "technique_common") { for i in t.kids(c, "instance_material") { if let Some(&x) = ids.get(t.has(i, "target").trim_start_matches('#')) { names.insert(t.has(i, "symbol"), plain(if t.has(x, "name").is_empty() { t.has(x, "id") } else { t.has(x, "name") })); } } } }
                shapes(&t, &ids, geo, &names, &m, out.entry(name.clone()).or_default()).map_err(|e| format!("{name}: {e}"))?;
            }
        }
    } }
    Ok(out)
}

/// Turning about an axis, degrees
pub fn about(a: P, deg: f32) -> Turn {
    let (a, (s, c)) = (unit(a), deg.to_radians().sin_cos());
    std::array::from_fn(|i| { let (r, k) = (i / 4, i % 4); if r == 3 || k == 3 { return STILL[i]; } let same = (r == k) as i32 as f32; let side = if r == k { 0. } else { let o = 3 - r - k; if (r + 1) % 3 == k { a[o] } else { -a[o] } }; same * c + a[r] * a[k] * (1. - c) + side * s })
}

fn shapes(t: &Tree, ids: &HashMap<&str, usize>, geo: usize, names: &HashMap<&str, String>, m: &Turn, out: &mut Vec<Shape>) -> Res<()> {
    let list = |at: &str| -> Option<(Vec<f32>, usize)> {
        let s = *ids.get(at.trim_start_matches('#'))?;
        let step = t.kid(s, "technique_common").and_then(|c| t.kid(c, "accessor")).and_then(|a| t.has(a, "stride").parse().ok()).filter(|n| (1..=16).contains(n)).unwrap_or(1);
        Some((t.floats(t.kid(s, "float_array")?), step))
    };
    // a mirrored shape would be inside out
    let turned = { let r = |k: usize| [m[k * 4], m[k * 4 + 1], m[k * 4 + 2]]; along(across(r(0), r(1)), r(2)) < 0. };
    for mesh in t.kids(geo, "mesh") { for &q in &t.0[mesh].kids {
        let kind = t.0[q].name;
        if !matches!(kind, "triangles" | "polylist" | "polygons") { continue; }
        let (mut place, mut way_, mut uv, mut step) = (None, None, None, 0usize);
        for i in t.kids(q, "input") {
            let off: usize = t.has(i, "offset").parse().map_err(|_| "a shape without an order")?;
            step = step.max(off + 1);
            match t.has(i, "semantic") {
                "VERTEX" => for v in ids.get(t.has(i, "source").trim_start_matches('#')).into_iter().flat_map(|&v| t.kids(v, "input")) { match t.has(v, "semantic") { "POSITION" => place = list(t.has(v, "source")).map(|l| (l, off)), "NORMAL" if way_.is_none() => way_ = list(t.has(v, "source")).map(|l| (l, off)), _ => {} } },
                "NORMAL" => way_ = list(t.has(i, "source")).map(|l| (l, off)),
                "TEXCOORD" if uv.is_none() || t.has(i, "set") == "0" => uv = list(t.has(i, "source")).map(|l| (l, off)),
                _ => {}
            }
        }
        let place = place.ok_or("a shape without points")?;
        if step > 64 { return Err("a shape without an order".into()); }
        let ints = |i: usize| -> Vec<usize> { t.0[i].text.split_ascii_whitespace().map(|x| x.parse().unwrap_or(usize::MAX)).collect() };
        let mut faces: Vec<(Vec<usize>, usize)> = vec![];
        match kind {
            "polygons" => for p in t.kids(q, "p") { let l = ints(p); let n = l.len() / step; faces.push((l, n)); },
            _ => { let Some(p) = t.kid(q, "p") else { continue }; let l = ints(p); let count: Vec<usize> = if kind == "polylist" { t.kid(q, "vcount").map(ints).unwrap_or_default() } else { vec![3; l.len() / step / 3] }; let mut at = 0; for n in count { let end = n.checked_mul(step).and_then(|n| n.checked_add(at)).filter(|e| *e <= l.len()).ok_or("a face without its corners")?; faces.push((l[at..end].to_vec(), n)); at = end; } }
        }
        let some = |l: &Option<((Vec<f32>, usize), usize)>, c: &[usize], n: usize| -> Res<Option<Vec<f32>>> { let Some(((l, s), off)) = l else { return Ok(None) }; let i = c[*off].checked_mul(*s).filter(|i| i.checked_add(n).is_some_and(|e| e <= l.len()) && n <= *s).ok_or("a face without its corners")?; let v = &l[i..i + n]; if v.iter().any(|x| !x.is_finite()) { return Err("a number without sense".into()); } Ok(Some(v.to_vec())) };
        let place = Some(place);
        let mut corners = Vec::with_capacity(faces.len() * 3);
        for (l, n) in &faces {
            let mut c = vec![];
            for k in 0..*n { let i = &l[k * step..(k + 1) * step]; let p = some(&place, i, 3)?.unwrap(); c.push((point(m, [p[0], p[1], p[2]]), some(&way_, i, 3)?.map(|w| way(m, [w[0], w[1], w[2]])), some(&uv, i, 2)?.map_or([0.; 2], |u| [u[0], 1. - u[1]]))); }
            for k in 1..n.saturating_sub(1) { let mut f = [c[0], c[k], c[k + 1]]; if turned { f.swap(1, 2); } let flat = unit(face(f[0].0, f[1].0, f[2].0)); corners.extend(f.map(|x| (x.0, x.1.unwrap_or(flat), x.2))); }
        }
        let own = t.has(q, "material");
        if !corners.is_empty() { out.push(Shape { at: [m[12], m[13], m[14]], material: names.get(own).cloned().unwrap_or_else(|| plain(own).trim_end_matches("-material").into()), corners }); }
    } }
    Ok(())
}

#[cfg(test)]
pub mod tests {
    use super::*;
    /// A box round a point, with one material; nodes turned by `matrix`
    pub fn cube(name: &str, material: &str, at: P, half: P) -> String {
        let v: Vec<P> = (0..8).map(|i| std::array::from_fn(|k| at[k] + if i >> k & 1 == 1 { half[k] } else { -half[k] })).collect();
        let f = [[0, 2, 3, 1], [4, 5, 7, 6], [0, 1, 5, 4], [2, 6, 7, 3], [0, 4, 6, 2], [1, 3, 7, 5]];
        format!("<geometry id=\"{name}-mesh\" name=\"{name}\"><mesh><source id=\"{name}-p\"><float_array count=\"24\">{}</float_array><technique_common><accessor stride=\"3\"/></technique_common></source><source id=\"{name}-u\"><float_array count=\"8\">0 0 1 0 1 1 0 1</float_array><technique_common><accessor stride=\"2\"/></technique_common></source><vertices id=\"{name}-v\"><input semantic=\"POSITION\" source=\"#{name}-p\"/></vertices><polylist material=\"{material}-material\" count=\"6\"><input semantic=\"VERTEX\" source=\"#{name}-v\" offset=\"0\"/><input semantic=\"TEXCOORD\" source=\"#{name}-u\" offset=\"1\" set=\"0\"/><vcount>4 4 4 4 4 4</vcount><p>{}</p></polylist></mesh></geometry>", v.iter().flatten().map(f32::to_string).collect::<Vec<_>>().join(" "), f.iter().flat_map(|q| q.iter().enumerate().map(|(k, i)| format!("{i} {k}"))).collect::<Vec<_>>().join(" "))
    }
    pub fn file(l: &[(String, String)]) -> String {
        format!("<?xml version=\"1.0\"?><!-- a > b --><COLLADA><asset><unit name=\"m\" meter=\"1\"/><up_axis>Z_UP</up_axis></asset><library_geometries>{}</library_geometries><library_visual_scenes><visual_scene id=\"s\">{}</visual_scene></library_visual_scenes></COLLADA>", l.iter().map(|x| x.1.as_str()).collect::<String>(), l.iter().map(|x| format!("<node id=\"{0}\" name=\"{0}\"><matrix sid=\"transform\">1 0 0 0 0 1 0 0 0 0 1 0 0 0 0 1</matrix><instance_geometry url=\"#{0}-mesh\"/></node>", x.0)).collect::<String>())
    }
    #[test]
    fn a_box_and_broken_files() {
        let t = file(&[("a".into(), cube("a", "red", [1., 2., 3.], [0.5; 3])), ("b".into(), cube("b", "red", [0.; 3], [0.5; 3]))]);
        let m = read(&t, &|n| n == "a").unwrap();
        assert_eq!(m.len(), 1);
        let s = &m["a"][0];
        assert_eq!((s.material.as_str(), s.corners.len()), ("red", 36));
        for c in s.corners.chunks_exact(3) { let f = face(c[0].0, c[1].0, c[2].0); let out = plus(c[0].0, [1., 2., 3.], -1.); assert!(along(f, out) > 0. && along(f, c[0].1) > 0.); }
        let up = read(&t.replace("Z_UP", "Y_UP").replace("1 0 0 0 0 1 0 0 0 0 1 0 0 0 0 1", "2 0 0 7 0 2 0 0 0 0 2 0 0 0 0 1"), &|n| n == "a").unwrap();
        let mid = up["a"][0].corners.iter().fold([0.; 3], |a, c| plus(a, c.0, 1. / 36.));
        assert!(plus(mid, [9., -6., 4.], -1.).iter().all(|x| x.abs() < 0.2), "{mid:?}");
        for (a, b) in [("<vcount>4", "<vcount>9999"), ("<p>0", "<p>99"), ("<p>0", "<p>x"), ("count=\"24\">0.5", "count=\"24\">nan"), ("#a-p", "#none"), ("COLLADA", "HTML")] { let t = t.replace(a, b); assert!(read(&t, &|_| true).is_err(), "{b}"); }
        for i in (0..t.len()).step_by(37) { let _ = read(&t[..i], &|_| true); }
        let r = about([0., 0., 1.], 90.);
        assert!(plus(point(&r, [1., 0., 0.]), [0., 1., 0.], -1.).iter().all(|x| x.abs() < 1e-6));
    }
}
