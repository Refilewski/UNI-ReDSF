//! JSON as games write it by hand: comments, commas forgotten or too many, keys twice. And the small sums that BeamNG.drive has in it (`"$=$width/2+0.1"`)
use crate::Res;

#[derive(Clone, PartialEq, Debug, Default)]
pub enum V { #[default] Nil, B(bool), N(f64), S(String), L(Vec<V>), D(Vec<(String, V)>) }
impl V {
    pub fn get(&self, k: &str) -> &V { static NIL: V = V::Nil; match self { V::D(d) => d.iter().rev().find(|e| e.0 == k).map_or(&NIL, |e| &e.1), _ => &NIL } }
    pub fn n(&self) -> Option<f64> { match self { V::N(x) if x.is_finite() => Some(*x), V::S(s) => s.trim().parse().ok().filter(|x: &f64| x.is_finite()), _ => None } }
    pub fn s(&self) -> Option<&str> { if let V::S(s) = self { Some(s) } else { None } }
    pub fn l(&self) -> &[V] { if let V::L(l) = self { l } else { &[] } }
    pub fn d(&self) -> &[(String, V)] { if let V::D(d) = self { d } else { &[] } }
    pub fn yes(&self) -> bool { !matches!(self, V::Nil | V::B(false)) }
    /// Three numbers x, y, z
    pub fn xyz(&self) -> Option<[f64; 3]> { Some([self.get("x").n()?, self.get("y").n()?, self.get("z").n()?]) }
    pub fn put(&mut self, k: &str, v: V) { if let V::D(d) = self { match d.iter_mut().find(|e| e.0 == k) { Some(e) => e.1 = v, None => d.push((k.into(), v)) } } }
    /// Lays another tree over this one
    pub fn over(&mut self, o: &V) { for (k, v) in o.d() { match (self.get(k), v) { (V::D(_), V::D(_)) => { let mut t = self.get(k).clone(); t.over(v); self.put(k, t); } _ => self.put(k, v.clone()) } } }
}

struct Text<'a> { b: &'a [u8], at: usize }
impl Text<'_> {
    fn gap(&mut self) {
        while let Some(&c) = self.b.get(self.at) {
            let next = self.b.get(self.at + 1);
            if c == b'/' && next == Some(&b'/') { while self.b.get(self.at).is_some_and(|c| *c != b'\n') { self.at += 1; } }
            else if c == b'/' && next == Some(&b'*') { self.at += 2; while self.at < self.b.len() && !self.b[self.at..].starts_with(b"*/") { self.at += 1; } self.at += 2; }
            else if c.is_ascii_whitespace() || c == b',' || c == 0xEF || c == 0xBB || c == 0xBF { self.at += 1; } else { break; }
        }
    }
    fn wrong(&self, what: &str) -> String { format!("line {}: {what}", self.b[..self.at.min(self.b.len())].iter().filter(|c| **c == b'\n').count() + 1) }
    fn text(&mut self) -> Res<String> {
        self.at += 1;
        let mut o = vec![];
        loop { match self.b.get(self.at) {
            None => return Err(self.wrong("a text without an end")),
            Some(b'"') => { self.at += 1; return Ok(String::from_utf8_lossy(&o).into_owned()); }
            Some(b'\\') => { let c = self.b.get(self.at + 1).copied().unwrap_or(b'\\'); self.at += 2; match c { b'n' => o.push(b'\n'), b't' => o.push(b'\t'), b'r' => {} b'u' => { let h = self.b.get(self.at..self.at + 4).and_then(|h| std::str::from_utf8(h).ok()).and_then(|h| u32::from_str_radix(h, 16).ok()); self.at += 4; o.extend(h.and_then(char::from_u32).unwrap_or('?').to_string().bytes()); } c => o.push(c) } }
            Some(&c) => { o.push(c); self.at += 1; }
        } }
    }
    fn value(&mut self, deep: usize) -> Res<V> {
        if deep > 60 { return Err(self.wrong("too deep")); }
        self.gap();
        match self.b.get(self.at) {
            None => Err(self.wrong("the file ends too early")),
            Some(b'"') => self.text().map(V::S),
            Some(b'[') => { self.at += 1; let mut l = vec![]; loop { self.gap(); if self.b.get(self.at) == Some(&b']') { self.at += 1; return Ok(V::L(l)); } l.push(self.value(deep + 1)?); } }
            Some(b'{') => {
                self.at += 1;
                let mut d = vec![];
                loop {
                    self.gap();
                    let k = match self.b.get(self.at) { Some(b'}') => { self.at += 1; return Ok(V::D(d)); } Some(b'"') => self.text()?, Some(c) if c.is_ascii_alphabetic() || *c == b'_' => self.word(), _ => return Err(self.wrong("no name where one has to be")) };
                    self.gap();
                    if self.b.get(self.at) == Some(&b':') { self.at += 1; }
                    d.push((k, self.value(deep + 1)?));
                }
            }
            Some(c) if c.is_ascii_digit() || b"+-.".contains(c) => { let s = self.at; while self.b.get(self.at).is_some_and(|c| c.is_ascii_alphanumeric() || b"+-.".contains(c)) { self.at += 1; } let t = std::str::from_utf8(&self.b[s..self.at]).unwrap_or(""); t.trim_start_matches('+').parse().map(V::N).map_err(|_| self.wrong("not a number")) }
            Some(c) if c.is_ascii_alphabetic() => { let w = self.word(); Ok(match w.as_str() { "true" => V::B(true), "false" => V::B(false), "null" => V::Nil, _ => return Err(self.wrong("a word that is not known")) }) }
            _ => Err(self.wrong("not understood")),
        }
    }
    fn word(&mut self) -> String { let s = self.at; while self.b.get(self.at).is_some_and(|c| c.is_ascii_alphanumeric() || *c == b'_') { self.at += 1; } String::from_utf8_lossy(&self.b[s..self.at]).into_owned() }
}
pub fn read(b: &[u8]) -> Res<V> { Text { b, at: 0 }.value(0) }

/// A sum as Lua has it, without its "$=". know: what `$name` stands for. None: something in it is not known here
pub fn sum(t: &str, know: &dyn Fn(&str) -> V) -> Option<V> { let mut s = Sum { b: t.as_bytes(), at: 0, know, deep: 0 }; let v = s.either(0)?; s.gap(); (s.at == s.b.len()).then_some(v) }
struct Sum<'a> { b: &'a [u8], at: usize, know: &'a dyn Fn(&str) -> V, deep: usize }
/// From the weakest to the strongest
const SIGNS: [&[&str]; 6] = [&["or"], &["and"], &["==", "~=", "<=", ">=", "<", ">"], &[".."], &["+", "-"], &["*", "/", "%"]];
impl Sum<'_> {
    fn gap(&mut self) { while self.b.get(self.at).is_some_and(|c| c.is_ascii_whitespace()) { self.at += 1; } }
    fn sign(&mut self, l: &[&'static str]) -> Option<&'static str> {
        self.gap();
        let s = l.iter().find(|s| self.b[self.at..].starts_with(s.as_bytes()) && !(s.as_bytes()[0].is_ascii_alphabetic() && self.b.get(self.at + s.len()).is_some_and(|c| c.is_ascii_alphanumeric() || *c == b'_')))?;
        self.at += s.len();
        Some(s)
    }
    fn either(&mut self, level: usize) -> Option<V> {
        let Some(l) = SIGNS.get(level) else { return self.one() };
        self.deep += 1;
        if self.deep > 300 { return None; }
        let mut a = self.either(level + 1)?;
        while let Some(s) = self.sign(l) {
            let b = self.either(level + 1)?;
            let two = || Some((a.n()?, b.n()?));
            a = match s {
                "or" => if a.yes() { a } else { b }, "and" => if a.yes() { b } else { a },
                "==" => V::B(a == b), "~=" => V::B(a != b),
                ".." => { let t = |v: &V| v.s().map(String::from).or_else(|| v.n().map(|x| x.to_string())); V::S(t(&a)? + &t(&b)?) }
                _ => { let (x, y) = two()?; match s { "<" => V::B(x < y), ">" => V::B(x > y), "<=" => V::B(x <= y), ">=" => V::B(x >= y), "+" => V::N(x + y), "-" => V::N(x - y), "*" => V::N(x * y), "/" => V::N(x / y), _ => V::N(x.rem_euclid(y)) } }
            };
        }
        self.deep -= 1;
        Some(a)
    }
    fn one(&mut self) -> Option<V> {
        self.gap();
        self.deep += 1;
        if self.deep > 300 { return None; }
        let c = *self.b.get(self.at)?;
        let v = if c == b'-' { self.at += 1; V::N(-self.one()?.n()?) }
        else if self.sign(&["not"]).is_some() { V::B(!self.one()?.yes()) }
        else if c == b'(' { self.at += 1; let v = self.either(0)?; self.sign(&[")"])?; v }
        else if c == b'\'' || c == b'"' { let s = self.at + 1; let n = self.b[s..].iter().position(|x| *x == c)?; self.at = s + n + 1; V::S(String::from_utf8_lossy(&self.b[s..s + n]).into_owned()) }
        else if c.is_ascii_digit() || c == b'.' { let s = self.at; while self.b.get(self.at).is_some_and(|x| x.is_ascii_digit() || *x == b'.' || *x == b'e') { self.at += 1; } V::N(std::str::from_utf8(&self.b[s..self.at]).ok()?.parse().ok()?) }
        else {
            let s = self.at;
            while self.b.get(self.at).is_some_and(|x| x.is_ascii_alphanumeric() || b"_.$".contains(x)) { self.at += 1; }
            let w = std::str::from_utf8(&self.b[s..self.at]).ok()?;
            if w.is_empty() { return None; }
            if w.starts_with('$') { (self.know)(w) }
            else if self.sign(&["("]).is_some() {
                let mut l = vec![];
                while self.sign(&[")"]).is_none() { l.push(self.either(0)?); self.sign(&[","]); }
                self.call(w, &l)?
            } else { match w { "nil" => V::Nil, "true" => V::B(true), "false" => V::B(false), "pi" | "math.pi" => V::N(std::f64::consts::PI), _ => return None } }
        };
        self.deep -= 1;
        if self.sign(&["^"]).is_some() { return Some(V::N(v.n()?.powf(self.one()?.n()?))); }
        Some(v)
    }
    fn call(&self, w: &str, l: &[V]) -> Option<V> {
        if w == "case" { let i = match l.first()? { V::B(b) => 2 - *b as usize, v => v.n()? as usize }; return l.get(i.max(1)).or(l.last()).cloned(); }
        if w == "include" { return Some((self.know)(&format!("include {}", l.first()?.s()?))); }
        let x: Vec<f64> = l.iter().map(V::n).collect::<Option<_>>()?;
        let a = x.first().copied();
        Some(V::N(match w {
            "round" => (a? + 0.5).floor(), "floor" => a?.floor(), "ceil" => a?.ceil(), "abs" => a?.abs(), "sqrt" => a?.sqrt(), "square" => a? * a?, "sin" => a?.sin(), "cos" => a?.cos(), "tan" => a?.tan(), "rad" => a?.to_radians(), "deg" => a?.to_degrees(), "sign" => if a? == 0. { 0. } else { a?.signum() },
            "min" => x.iter().copied().reduce(f64::min)?, "max" => x.iter().copied().reduce(f64::max)?, "clamp" => a?.max(*x.get(1)?).min(*x.get(2)?),
            // the same car every time
            "random" => match x[..] { [] => 0.5, [n] => (n / 2.).ceil(), [a, b, ..] => ((a + b) / 2.).floor() },
            _ => return None,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn written_by_hand() {
        let v = read(b"\xEF\xBB\xBF{ // a car\n \"a\": [1 2,, -3.5e1,], /* no comma */ \"b\":{\"x\":1 \"y\":true, z:null}\n \"a\":\"q\\\"\\u0041\" }").unwrap();
        assert_eq!(v.get("a").s(), Some("q\"A"));
        assert_eq!(v.d()[0].1, V::L(vec![V::N(1.), V::N(2.), V::N(-35.)]));
        assert_eq!(v.get("b").get("y"), &V::B(true));
        for broken in ["{", "[1", "{\"a\" }", "\"x", "{1:2}", "[1.2.3]", "[wrong]", ""] { assert!(read(broken.as_bytes()).is_err(), "{broken}"); }
        assert!(read("[".repeat(100_000).as_bytes()).is_err());
    }
    #[test]
    fn sums() {
        let know = |k: &str| match k { "$a" => V::N(2.), "$c.on" => V::B(true), _ => V::Nil };
        let s = |t: &str| sum(t, &know);
        for (t, x) in [("1+$a*3", 7.), ("-($a - 5) / 2", 1.5), ("2^3", 8.), ("case($c.on, 4, 5)", 4.), ("case(3, 4, 5)", 5.), ("$nothing == nil and 1 or 2", 1.), ("round(1.5)+max(1, $a)", 4.), ("$a>1 and not (1 == 2) and 9 or 0", 9.), ("5-2-1", 2.)] { assert_eq!(s(t).and_then(|v| v.n()), Some(x), "{t}"); }
        assert_eq!(s(" $c.on ~= true and 'one' or 'two'"), Some(V::S("two".into())));
        for t in ["1+", "what(1)", "(1", "1 2", "$nothing + 1", ""] { assert_eq!(s(t), None, "{t}"); }
        assert_eq!(s(&"(".repeat(100_000)), None);
    }
}
