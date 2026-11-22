//! Fixed-point helpers. All round half away from zero unless named
//! otherwise.

/// a * b / 65536, for 16.16 scales.
pub fn mul_fix(a: i64, b: i64) -> i64 {
    let s = (a < 0) != (b < 0);
    let v = ((a.unsigned_abs() as u128 * b.unsigned_abs() as u128 + 0x8000) >> 16) as i64;
    if s {
        -v
    } else {
        v
    }
}

/// a * b / c, rounded.
pub fn mul_div(a: i64, b: i64, c: i64) -> i64 {
    let s = ((a < 0) != (b < 0)) != (c < 0);
    let (a, b, c) = (a.unsigned_abs() as u128, b.unsigned_abs() as u128, c.unsigned_abs() as u128);
    let v = if c > 0 { ((a * b + c / 2) / c) as i64 } else { 0x7FFF_FFFF };
    if s {
        -v
    } else {
        v
    }
}

/// a * b / c, truncated.
pub fn mul_div_no_round(a: i64, b: i64, c: i64) -> i64 {
    let s = ((a < 0) != (b < 0)) != (c < 0);
    let (a, b, c) = (a.unsigned_abs() as u128, b.unsigned_abs() as u128, c.unsigned_abs() as u128);
    let v = if c > 0 { (a * b / c) as i64 } else { 0x7FFF_FFFF };
    if s {
        -v
    } else {
        v
    }
}

/// a * 65536 / b, rounded.
pub fn div_fix(a: i64, b: i64) -> i64 {
    let s = (a < 0) != (b < 0);
    let (a, b) = (a.unsigned_abs() as u128, b.unsigned_abs() as u128);
    let v = if b > 0 { (((a << 16) + b / 2) / b) as i64 } else { 0x7FFF_FFFF };
    if s {
        -v
    } else {
        v
    }
}

/// a * b / 16384, for 2.14 factors.
pub fn mul_fix14(a: i64, b: i64) -> i64 {
    let s = (a < 0) != (b < 0);
    let v = ((a.unsigned_abs() as u128 * b.unsigned_abs() as u128 + 0x2000) >> 14) as i64;
    if s {
        -v
    } else {
        v
    }
}

/// (ax*bx + ay*by) / 16384 with the bias projections use: ties go up for
/// positive and down for negative products.
pub fn dot14(ax: i64, ay: i64, bx: i64, by: i64) -> i64 {
    let m = ax as i128 * bx as i128 + ay as i128 * by as i128;
    let s = if m < 0 { -1 } else { 0 };
    ((m + 0x2000 + s) >> 14) as i64
}

/// Unit vector in 2.14 along (x, y).
pub fn normalize(x: i64, y: i64) -> (i64, i64) {
    if x == 0 && y == 0 {
        return (0x4000, 0);
    }
    let (fx, fy) = (x as f64, y as f64);
    let len = (fx * fx + fy * fy).sqrt();
    ((fx * 16384.0 / len).round() as i64, (fy * 16384.0 / len).round() as i64)
}
