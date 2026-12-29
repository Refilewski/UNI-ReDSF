//! Points, and matrices row by row: a point stands before its matrix
pub type P = [f32; 3];
pub type Turn = [f32; 16];
pub const STILL: Turn = [1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1.];
pub fn then(a: &Turn, b: &Turn) -> Turn { std::array::from_fn(|i| (0..4).map(|k| a[i / 4 * 4 + k] * b[k * 4 + i % 4]).sum()) }
pub fn point(m: &Turn, p: P) -> P { std::array::from_fn(|k| p[0] * m[k] + p[1] * m[4 + k] + p[2] * m[8 + k] + m[12 + k]) }
pub fn way(m: &Turn, p: P) -> P { unit(std::array::from_fn(|k| p[0] * m[k] + p[1] * m[4 + k] + p[2] * m[8 + k])) }
pub fn unit(v: P) -> P { let l = along(v, v).sqrt(); if l > 1e-9 { v.map(|x| x / l) } else { [0., 1., 0.] } }
pub fn plus(a: P, b: P, k: f32) -> P { std::array::from_fn(|i| a[i] + b[i] * k) }
pub fn across(a: P, b: P) -> P { [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]] }
pub fn along(a: P, b: P) -> f32 { a[0] * b[0] + a[1] * b[1] + a[2] * b[2] }
/// Of a triangle: its direction, as long as twice its area
pub fn face(a: P, b: P, c: P) -> P { across(plus(b, a, -1.), plus(c, a, -1.)) }
pub fn linear(x: f32) -> f32 { let x = x.clamp(0., 1.); if x <= 0.04045 { x / 12.92 } else { ((x + 0.055) / 1.055).powf(2.4) } }
pub fn screen(x: f32) -> f32 { let x = x.clamp(0., 1.); if x <= 0.0031308 { x * 12.92 } else { 1.055 * x.powf(1. / 2.4) - 0.055 } }
