//! LZX as the archives of Forza on the Xbox 360 use it (zip, method 21): Microsoft's published format with a window of 128 KB, cut into chunks of 32 KB.
//! A chunk: `FF`, size, packed size (16 bits each, big-endian), or only the packed size when it unpacks to 32768 bytes. Written from the description of the format
use crate::Res;

const FRAME: usize = 32768;
const SLOTS: usize = 34; // of a window of 2^17
const MAIN: usize = 256 + SLOTS * 8;

/// Bits from 16-bit little-endian words, the highest first. Behind the end there are zeros
struct Bits<'a> { b: &'a [u8], at: usize }
impl Bits<'_> {
    fn word(&self, i: usize) -> u64 { let g = |k: usize| self.b.get(k).copied().unwrap_or(0) as u64; g(i * 2) | g(i * 2 + 1) << 8 }
    fn peek(&self, n: usize) -> usize { let i = self.at / 16; let v = self.word(i) << 32 | self.word(i + 1) << 16 | self.word(i + 2); (v >> (48 - self.at % 16 - n) & ((1 << n) - 1)) as usize }
    fn get(&mut self, n: usize) -> usize { let v = self.peek(n); self.at += n; v }
    fn over(&self) -> bool { self.at > self.b.len() * 8 + 32 }
}

/// A Huffman tree as a table: the next bits -> symbol and length
#[derive(Default)]
struct Tree { t: Vec<(u16, u8)>, most: usize }
impl Tree {
    fn new(lengths: &[u8]) -> Res<Tree> {
        let most = lengths.iter().copied().max().unwrap_or(0) as usize;
        let mut t = Vec::with_capacity(1 << most);
        for l in 1..=most { for (s, _) in lengths.iter().enumerate().filter(|x| *x.1 as usize == l) { t.resize(t.len() + (1 << (most - l)), (s as u16, l as u8)); if t.len() > 1 << most { return Err("LZX: a tree with too many leaves".into()); } } }
        if most > 0 { t.resize(1 << most, (0, 0)); }
        Ok(Tree { t, most })
    }
    fn get(&self, b: &mut Bits) -> Res<usize> { match self.t.get(b.peek(self.most)) { Some(&(s, l)) if l > 0 => { b.at += l as usize; Ok(s as usize) } _ => Err("LZX: a code that does not exist".into()) } }
}

/// The lengths of a tree are kept as differences to the tree before
fn lengths(b: &mut Bits, l: &mut [u8]) -> Res<()> {
    let small: Vec<u8> = (0..20).map(|_| b.get(4) as u8).collect();
    let t = Tree::new(&small)?;
    let less = |old: u8, z: usize| ((old as usize + 17 - z) % 17) as u8;
    let mut i = 0;
    while i < l.len() {
        let (n, v) = match t.get(b)? {
            17 => (4 + b.get(4), 0),
            18 => (20 + b.get(5), 0),
            19 => { let n = 4 + b.get(1); let z = t.get(b)?; if z > 16 { return Err("LZX: a damaged tree".into()); } (n, less(l[i], z)) }
            z => (1, less(l[i], z)),
        };
        l.get_mut(i..i + n).ok_or("LZX: a tree that is too long")?.fill(v);
        i += n;
    }
    Ok(())
}

/// How many further bits the distance of a slot has
fn more(slot: usize) -> usize { if slot < 4 { 0 } else { (slot / 2 - 1).min(17) } }

pub fn unpack(b: &[u8], size: usize) -> Res<Vec<u8>> {
    let mut base = [0usize; SLOTS];
    for s in 1..SLOTS { base[s] = base[s - 1] + (1 << more(s - 1)); }
    let mut out: Vec<u8> = Vec::with_capacity(size.min(b.len().saturating_mul(400)));
    let (mut main, mut long) = ([0u8; MAIN], [0u8; 249]);
    let (mut main_tree, mut long_tree, mut low_tree) = (Tree::default(), Tree::default(), Tree::default());
    let (mut last, mut kind, mut whole, mut left) = ([1usize; 3], 0, 0usize, 0usize);
    let mut calls = None; // size of the file for the translation of jumps of a program
    let (mut at, mut until) = (0, 0);
    while until < size {
        let short = b.get(at) == Some(&0xFF);
        let two = |i: usize| b.get(i..i + 2).map(|x| (x[0] as usize) << 8 | x[1] as usize).ok_or("LZX: the file ends too early");
        let (n, packed) = if short { let r = (two(at + 1)?, two(at + 3)?); at += 5; r } else { let r = (FRAME, two(at)?); at += 2; r };
        let data = b.get(at..at + packed).ok_or("LZX: the file ends too early")?;
        if n == 0 || n > FRAME || packed == 0 { return Err("LZX: a chunk of a wrong size".into()); }
        at += packed;
        until += n;
        let mut b = Bits { b: data, at: 0 };
        if calls.is_none() { calls = Some(if b.get(1) == 1 { b.get(16) << 16 | b.get(16) } else { 0 }); }
        while out.len() < until {
            if b.over() { return Err("LZX: a chunk ends too early".into()); }
            if left == 0 {
                if kind == 3 && whole % 2 == 1 { b.at += 8; }
                kind = b.get(3);
                whole = b.get(16) << 8 | b.get(8);
                left = whole;
                match kind {
                    1 | 2 => {
                        if kind == 2 { let l: Vec<u8> = (0..8).map(|_| b.get(3) as u8).collect(); low_tree = Tree::new(&l)?; }
                        lengths(&mut b, &mut main[..256])?;
                        lengths(&mut b, &mut main[256..])?;
                        main_tree = Tree::new(&main)?;
                        lengths(&mut b, &mut long)?;
                        long_tree = Tree::new(&long)?;
                    }
                    3 => { b.at = (b.at / 16 + 1) * 16; for l in &mut last { let i = b.at / 8; *l = u32::from_le_bytes(data.get(i..i + 4).ok_or("LZX: a chunk ends too early")?.try_into().unwrap()) as usize; b.at += 32; } }
                    _ => return Err("LZX: a block of an unknown kind".into()),
                }
                continue;
            }
            if kind == 3 { let n = left.min(until - out.len()); let i = b.at / 8; out.extend(data.get(i..i + n).ok_or("LZX: a chunk ends too early")?); b.at += n * 8; left -= n; continue; }
            let s = main_tree.get(&mut b)?;
            if s < 256 { out.push(s as u8); left -= 1; continue; }
            let (slot, mut n) = ((s - 256) / 8, (s - 256) % 8 + 2);
            if n == 9 { n += long_tree.get(&mut b)?; }
            let far = if slot < 3 { let f = last[slot]; last[slot] = last[0]; f } else {
                let m = more(slot);
                let extra = if kind == 2 && m >= 3 { let high = b.get(m - 3) << 3; high + low_tree.get(&mut b)? } else { b.get(m) };
                last = [0, last[0], last[1]];
                base[slot] + extra - 2
            };
            last[0] = far;
            if far == 0 || far > out.len() || n > left { return Err("LZX: a repeat of something that is not there".into()); }
            for _ in 0..n { out.push(out[out.len() - far]); }
            left -= n;
        }
    }
    if out.len() != size { return Err(format!("LZX: {} bytes instead of {size}", out.len())); }
    let whole = calls.unwrap_or(0) as i64;
    if whole > 0 {
        for (k, f) in out.chunks_mut(FRAME).enumerate().take(FRAME) {
            if f.len() <= 10 { break; }
            let mut i = 0;
            while i < f.len() - 10 {
                if f[i] != 0xE8 { i += 1; continue; }
                let (here, to) = ((k * FRAME + i) as i64, i32::from_le_bytes(f[i + 1..i + 5].try_into().unwrap()) as i64);
                if to >= -here && to < whole { f[i + 1..i + 5].copy_from_slice(&((if to >= 0 { to - here } else { to + whole }) as i32).to_le_bytes()); }
                i += 5;
            }
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sum(b: &[u8]) -> u32 { let mut c = flate2::Crc::new(); c.update(b); c.sum() }
    /// Our own bytes, packed by makecab of Windows (tests/lzx.py): text, repeats with noise and jumps of a program, only noise
    #[test]
    fn what_windows_packed_comes_out_again() {
        for (b, size, crc) in [(&include_bytes!("../tests/text.lzx")[..], TEXT.0, TEXT.1), (include_bytes!("../tests/mixed.lzx"), MIXED.0, MIXED.1), (include_bytes!("../tests/noise.lzx"), NOISE.0, NOISE.1)] {
            assert_eq!(sum(&unpack(b, size).unwrap()), crc);
            for n in (0..b.len() - 1).step_by(97) { assert!(unpack(&b[..n], size).is_err(), "{n}"); let mut c = b.to_vec(); c[n] ^= 0x55; let _ = unpack(&c, size); }
        }
    }
    include!("../tests/lzx.in");
}
