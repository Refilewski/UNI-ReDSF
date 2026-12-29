//! Reading numbers from bytes, and archives. Past the end there is a message, never a crash
use crate::Res;
use std::{collections::HashMap, io::Read as _};

#[derive(Clone)]
pub struct Read<'a> { pub b: &'a [u8], pub at: usize }
impl<'a> Read<'a> {
    pub fn new(b: &'a [u8]) -> Self { Read { b, at: 0 } }
    pub fn left(&self) -> usize { self.b.len().saturating_sub(self.at) }
    pub fn take(&mut self, n: usize) -> Res<&'a [u8]> { let end = self.at.checked_add(n).ok_or("a length without sense")?; let r = self.b.get(self.at..end).ok_or("the file ends too early")?; self.at = end; Ok(r) }
    pub fn u8(&mut self) -> Res<u8> { Ok(self.take(1)?[0]) }
    pub fn u16(&mut self) -> Res<u16> { Ok(u16::from_le_bytes(self.take(2)?.try_into().unwrap())) }
    pub fn u32(&mut self) -> Res<u32> { Ok(u32::from_le_bytes(self.take(4)?.try_into().unwrap())) }
    pub fn u64(&mut self) -> Res<u64> { Ok(u64::from_le_bytes(self.take(8)?.try_into().unwrap())) }
    pub fn i32(&mut self) -> Res<i32> { Ok(self.u32()? as i32) }
    pub fn f32(&mut self) -> Res<f32> { Ok(f32::from_bits(self.u32()?)) }
    pub fn floats<const N: usize>(&mut self) -> Res<[f32; N]> { let mut o = [0.; N]; for x in &mut o { *x = self.f32()?; } Ok(o) }
    /// How many things follow. Each takes at least `size` bytes, so a broken file cannot ask for all the memory
    pub fn count(&mut self, size: usize) -> Res<usize> { let n = self.u32()? as usize; if n.saturating_mul(size) > self.left() { return Err("a number of things without sense".into()); } Ok(n) }
    // the same with the highest byte first, as the Xbox 360 has it
    pub fn be32(&mut self) -> Res<u32> { Ok(self.u32()?.swap_bytes()) }
    pub fn be_floats<const N: usize>(&mut self) -> Res<[f32; N]> { let mut o = [0.; N]; for x in &mut o { *x = f32::from_bits(self.be32()?); } Ok(o) }
    pub fn be_count(&mut self, size: usize) -> Res<usize> { let n = self.be32()? as usize; if n.saturating_mul(size) > self.left() { return Err("a number of things without sense".into()); } Ok(n) }
    pub fn text(&mut self) -> Res<String> { let n = self.count(1)?; Ok(String::from_utf8_lossy(self.take(n)?).into_owned()) }
}

pub fn from_half(h: u16) -> f32 {
    let (s, e, m) = ((h >> 15) as u32, (h >> 10 & 31) as i32, (h & 1023) as f32);
    let v = match e { 0 => m * 2f32.powi(-24), 31 => f32::INFINITY, _ => (1. + m / 1024.) * 2f32.powi(e - 15) };
    if s == 1 { -v } else { v }
}

/// The files in a zip: name in small letters with "/" -> how it is packed, where, packed size, size, check sum
pub struct Zip<'a> { b: &'a [u8], pub files: HashMap<String, (u16, usize, usize, usize, u32)> }
impl<'a> Zip<'a> {
    pub fn open(b: &'a [u8]) -> Res<Zip<'a>> {
        let end = b.windows(4).rposition(|w| w == b"PK\x05\x06").ok_or("not a zip file")?;
        let mut r = Read { b, at: end + 10 };
        let n = r.u16()?;
        r.u32()?;
        let at = r.u32()? as usize;
        let mut r = Read { b, at };
        let mut files = HashMap::new();
        for _ in 0..n {
            if r.take(4)? != b"PK\x01\x02" { return Err("the list of the zip is damaged".into()); }
            r.take(6)?;
            let how = r.u16()?;
            r.take(4)?;
            let sum = r.u32()?;
            let (packed, size) = (r.u32()? as usize, r.u32()? as usize);
            let (name, more, note) = (r.u16()? as usize, r.u16()? as usize, r.u16()? as usize);
            r.take(8)?;
            let at = r.u32()? as usize;
            let name = String::from_utf8_lossy(r.take(name)?).to_lowercase().replace('\\', "/");
            r.take(more + note)?;
            files.insert(name, (how, at, packed, size, sum));
        }
        Ok(Zip { b, files })
    }
    pub fn get(&self, name: &str) -> Res<Vec<u8>> {
        let &(how, at, packed, size, sum) = self.files.get(name).ok_or_else(|| format!("{name} is not in the zip"))?;
        let mut r = Read { b: self.b, at };
        if r.take(4)? != b"PK\x03\x04" { return Err(format!("{name}: damaged")); }
        r.take(22)?;
        let skip = r.u16()? as usize + r.u16()? as usize;
        r.take(skip)?;
        let d = r.take(packed)?;
        unpacked(d, how, size, sum, name)
    }
}

fn unpacked(d: &[u8], how: u16, size: usize, sum: u32, name: &str) -> Res<Vec<u8>> {
    let d = match how {
        0 => d.to_vec(),
        8 => { let mut o = vec![]; flate2::read::DeflateDecoder::new(d).take(size as u64 + 1).read_to_end(&mut o).map_err(|e| format!("{name}: {e}"))?; o }
        21 => crate::lzx::unpack(d, size).map_err(|e| format!("{name}: {e}"))?,
        k => return Err(format!("{name}: packed in a way that is not read here ({k}). The newest Forzas lock their files; the importer does not open locks")),
    };
    if d.len() != size { return Err(format!("{name}: {} bytes instead of {size}", d.len())); }
    let mut c = flate2::Crc::new();
    c.update(&d);
    if c.sum() != sum { return Err(format!("{name}: damaged, its check sum is wrong")); }
    Ok(d)
}

/// A zip that is too large to hold at once: only its list is read, and then what is asked for. Also those over 4 GB
pub struct Big { f: std::cell::RefCell<std::fs::File>, pub files: HashMap<String, (u16, u64, u64, u64, u32)> }
impl Big {
    pub fn open(p: &std::path::Path) -> Res<Big> {
        let bad = |e: std::io::Error| format!("{}: {e}", p.display());
        let mut f = std::fs::File::open(p).map_err(bad)?;
        let len = f.metadata().map_err(bad)?.len();
        let tail = piece(&mut f, len.saturating_sub(70_000), len.min(70_000))?;
        let end = tail.windows(4).rposition(|w| w == b"PK\x05\x06").ok_or("not a zip file")?;
        let mut r = Read { b: &tail, at: end + 10 };
        let (mut n, mut size, mut at) = (r.u16()? as u64, r.u32()? as u64, r.u32()? as u64);
        if n == 0xFFFF || size == 0xFFFF_FFFF || at == 0xFFFF_FFFF {
            let i = end.checked_sub(20).filter(|&i| tail[i..].starts_with(b"PK\x06\x07")).ok_or("the list of the zip is damaged")?;
            let b = piece(&mut f, u64::from_le_bytes(tail[i + 8..i + 16].try_into().unwrap()), 56)?;
            let mut r = Read { b: &b, at: 32 };
            (n, size, at) = (r.u64()?, r.u64()?, r.u64()?);
        }
        if size > len || at > len { return Err("the list of the zip is damaged".into()); }
        let list = piece(&mut f, at, size)?;
        let mut r = Read::new(&list);
        let mut files = HashMap::new();
        for _ in 0..n {
            if r.take(4)? != b"PK\x01\x02" { return Err("the list of the zip is damaged".into()); }
            r.take(6)?;
            let how = r.u16()?;
            r.take(4)?;
            let sum = r.u32()?;
            let (mut packed, mut size) = (r.u32()? as u64, r.u32()? as u64);
            let (name, more, note) = (r.u16()? as usize, r.u16()? as usize, r.u16()? as usize);
            r.take(8)?;
            let mut at = r.u32()? as u64;
            let name = String::from_utf8_lossy(r.take(name)?).to_lowercase().replace('\\', "/");
            let mut x = Read::new(r.take(more)?);
            while x.left() >= 4 { let (id, n) = (x.u16()?, x.u16()? as usize); let mut v = Read::new(x.take(n)?); if id == 1 { for q in [&mut size, &mut packed, &mut at] { if *q == 0xFFFF_FFFF { *q = v.u64()?; } } } }
            r.take(note)?;
            files.insert(name, (how, at, packed, size, sum));
        }
        Ok(Big { f: f.into(), files })
    }
    fn place(&self, name: &str) -> Res<(u16, u64, u64, u64, u32)> {
        let &(how, at, packed, size, sum) = self.files.get(name).ok_or_else(|| format!("{name} is not in the zip"))?;
        let b = piece(&mut self.f.borrow_mut(), at, 30)?;
        if !b.starts_with(b"PK\x03\x04") { return Err(format!("{name}: damaged")); }
        Ok((how, at + 30 + u16::from_le_bytes([b[26], b[27]]) as u64 + u16::from_le_bytes([b[28], b[29]]) as u64, packed, size, sum))
    }
    pub fn get(&self, name: &str) -> Res<Vec<u8>> { let (how, at, packed, size, sum) = self.place(name)?; unpacked(&piece(&mut self.f.borrow_mut(), at, packed)?, how, size as usize, sum, name) }
    /// The first bytes of a file, without its check sum; everything when it is packed
    pub fn begin(&self, name: &str, n: u64) -> Res<Vec<u8>> { let (how, at, packed, ..) = self.place(name)?; if how != 0 { return self.get(name); } piece(&mut self.f.borrow_mut(), at, packed.min(n)) }
}
fn piece(f: &mut std::fs::File, at: u64, n: u64) -> Res<Vec<u8>> {
    use std::io::{Seek, SeekFrom};
    let end = f.metadata().map_err(|e| e.to_string())?.len();
    if at.checked_add(n).is_none_or(|e| e > end) { return Err("the file ends too early".into()); }
    f.seek(SeekFrom::Start(at)).map_err(|e| e.to_string())?;
    let mut o = vec![0; n as usize];
    f.read_exact(&mut o).map_err(|e| e.to_string())?;
    Ok(o)
}
