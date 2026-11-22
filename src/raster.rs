//! DirectWrite-compatible coverage rasterizer.
//!
//! The reference rasterizer samples ClearType at 1/6 pixel horizontally and
//! 1/8 pixel vertically, groups the horizontal samples into three subpixel
//! columns, and filters those columns with a 3-tap box. Grayscale samples at
//! 1/4 pixel in both directions and applies no filter. Those grids are what
//! make the output match the Office DWriteCore build; they were recovered by
//! rendering rectangles at controlled phases and comparing the coverage.
//!
//! Bounds come from the sample grid, not from the outline: the ClearType
//! filter reaches one subpixel column past the first and last covered column.

use crate::font::Outline;

#[derive(Clone, Debug, Default)]
pub struct Mask {
    pub left: i32,
    pub top: i32,
    pub width: i32,
    pub height: i32,
    /// 1 byte per pixel for grayscale, 3 for ClearType.
    pub channels: u8,
    pub data: Vec<u8>,
}

impl Mask {
    pub fn is_empty(&self) -> bool {
        self.width <= 0 || self.height <= 0
    }

    pub fn channel_data(&self, rect: [i32; 4], out: &mut [u8]) -> bool {
        let w = (rect[2] - rect[0]).max(0) as usize;
        let h = (rect[3] - rect[1]).max(0) as usize;
        let c = self.channels as usize;
        if out.len() < w * h * c {
            return false;
        }
        for y in 0..h {
            let sy = rect[1] + y as i32 - self.top;
            if sy < 0 || sy >= self.height {
                out[y * w * c..(y + 1) * w * c].fill(0);
                continue;
            }
            for x in 0..w {
                let sx = rect[0] + x as i32 - self.left;
                if sx < 0 || sx >= self.width {
                    out[(y * w + x) * c..(y * w + x + 1) * c].fill(0);
                    continue;
                }
                let si = (sy as usize * self.width as usize + sx as usize) * c;
                let di = (y * w + x) * c;
                out[di..di + c].copy_from_slice(&self.data[si..si + c]);
            }
        }
        true
    }
}

/// Number of horizontal samples per device pixel.
const CT_X_SAMPLES: usize = 6;
/// Symmetric ClearType takes five sample rows per pixel and weighs them
/// 4:9:10:9:4, which smooths vertical edges more than a box would. Recovered
/// from the top-row coverage of unhinted stems swept through every phase: the
/// row only takes the values 4, 13, 23 and 32 of 36, and switches near
/// 0.1, 0.3, 0.5, 0.7 and 0.9 of the pixel.
const CT_Y_WEIGHTS: &[u32] = &[4, 9, 10, 9, 4];
const GRAY_SAMPLES: usize = 4;

/// Sample grid and output format of one rasterization.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sampling {
    pub clear_type: bool,
    pub aliased: bool,
    /// Samples per pixel horizontally.
    pub xs: usize,
    /// Sample rows per pixel. 1 means no vertical antialiasing.
    pub ys: usize,
    /// Weight of each sample row; `None` weighs them equally.
    pub y_weights: Option<&'static [u32]>,
    /// Extend every run of covered samples one sample to the right.
    pub widen: bool,
}

impl Sampling {
    pub const fn aliased() -> Self {
        Self { clear_type: false, aliased: true, xs: 1, ys: 1, y_weights: None, widen: false }
    }
    pub const fn gray() -> Self {
        Self { clear_type: false, aliased: false, xs: GRAY_SAMPLES, ys: GRAY_SAMPLES, y_weights: None, widen: false }
    }
    pub const fn clear_type() -> Self {
        Self {
            clear_type: true,
            aliased: false,
            xs: CT_X_SAMPLES,
            ys: CT_Y_WEIGHTS.len(),
            y_weights: Some(CT_Y_WEIGHTS),
            widen: false,
        }
    }
    /// Asymmetric modes (NATURAL, GDI_*) do not antialias vertically.
    /// Grayscale then doubles its horizontal rate to eight samples.
    pub const fn horizontal_only(self) -> Self {
        let xs = if self.clear_type || self.aliased { self.xs } else { 2 * self.xs };
        Self { xs, ys: 1, y_weights: None, ..self }
    }

    pub const fn for_mode(aliased: bool, clear_type: bool, symmetric: bool) -> Self {
        let s = if aliased {
            return Self::aliased();
        } else if clear_type {
            Self::clear_type()
        } else {
            Self::gray()
        };
        if symmetric {
            s
        } else {
            s.horizontal_only()
        }
    }
}

pub fn rasterize(outline: &Outline, clear_type: bool, aliased: bool) -> Mask {
    let s = if aliased {
        Sampling::aliased()
    } else if clear_type {
        Sampling::clear_type()
    } else {
        Sampling::gray()
    };
    rasterize_with(outline, s)
}

pub fn rasterize_with(outline: &Outline, sampling: Sampling) -> Mask {
    let Sampling { clear_type, aliased, xs, ys, y_weights, widen } = sampling;
    let weight = |sub: usize| y_weights.map_or(1, |w| w[sub]);
    let weight_sum: u32 = (0..ys).map(weight).sum();
    if outline.contours.is_empty() {
        return Mask::default();
    }
    let mut min_x = f32::INFINITY;
    let mut min_y = f32::INFINITY;
    let mut max_x = f32::NEG_INFINITY;
    let mut max_y = f32::NEG_INFINITY;
    for c in &outline.contours {
        for p in c {
            min_x = min_x.min(p.x);
            min_y = min_y.min(p.y);
            max_x = max_x.max(p.x);
            max_y = max_y.max(p.y);
        }
    }
    if !min_x.is_finite() || !max_x.is_finite() || max_x <= min_x || max_y <= min_y {
        return Mask::default();
    }
    // One spare row above and below: dropout control may turn on a sample
    // outside the outline's extent.
    let top = min_y.floor() as i32 - 1;
    let bottom = max_y.ceil() as i32 + 1;
    let height = bottom - top;
    if height <= 0 || height > 16384 || (max_x - min_x) > 16384.0 {
        return Mask::default();
    }

    // Sample column j covers [j, j+1) / xs; `origin` is the first column
    // stored, so `counts[k]` belongs to column `origin + k`.
    let origin = (min_x * xs as f32).floor() as i32 - 1;
    let columns = ((max_x * xs as f32).ceil() as i32 - origin + 2) as usize;
    // One flag per sample: sub-row r (of height * ys), column k.
    let sub_rows = height as usize * ys;
    let mut bits = vec![false; sub_rows * columns];
    let mut spans = Vec::new();
    let mut extra = Vec::new();
    let mut vertex_ys: Vec<f32> = outline.contours.iter().flatten().map(|p| p.y).collect();
    vertex_ys.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    vertex_ys.dedup();
    let dropout = dropout_mode();
    for r in 0..sub_rows {
        let yy = top as f32 + (r as f32 + 0.5) / ys as f32;
        spans_at_closed(outline, yy, &vertex_ys, &mut spans, &mut extra);
        for &(x0, x1) in &spans {
            // A sample sits at the centre of its column.
            let j0 = ((x0 * xs as f32) - 0.5).ceil() as i32;
            let j1 = ((x1 * xs as f32) - 0.5).floor() as i32;
            if j1 < j0 {
                if dropout & DROPOUT_H != 0 {
                    // No sample inside: the one nearest the span's middle.
                    let j = ((x0 + x1) * 0.5 * xs as f32).floor() as i32;
                    let k = (j - origin) as usize;
                    if k < columns {
                        bits[r * columns + k] = true;
                    }
                }
                continue;
            }
            for j in j0..=j1 {
                bits[r * columns + (j - origin) as usize] = true;
            }
        }
    }
    if dropout & DROPOUT_V != 0 && ys == 1 {
        // Thin horizontal strokes that fall between sample rows.
        let mut vspans = Vec::new();
        for k in 0..columns {
            let x = (origin + k as i32) as f32 / xs as f32 + 0.5 / xs as f32;
            spans_vertical_into(outline, x, &mut vspans);
            for &(y0, y1, e0, e1) in &vspans {
                if is_stub(outline, x, 1.0 / xs as f32, e0, e1) {
                    continue;
                }
                let r0 = (((y0 - top as f32) * ys as f32) - 0.5).ceil() as i64;
                let r1 = (((y1 - top as f32) * ys as f32) - 0.5).floor() as i64;
                if r1 >= r0 {
                    continue;
                }
                // The sample row nearest the span's middle. (Isolated bars
                // in probe fonts take the row above instead; real strokes
                // follow the middle far better. Open question.)
                let r = (((y0 + y1) * 0.5 - top as f32) * ys as f32).floor() as i64;
                if r >= 0 && (r as usize) < sub_rows {
                    bits[r as usize * columns + k] = true;
                }
            }
        }
    }
    if widen {
        for r in 0..sub_rows {
            let row = &mut bits[r * columns..(r + 1) * columns];
            for k in (1..columns).rev() {
                row[k] |= row[k - 1];
            }
        }
    }
    let mut rows: Vec<Vec<u32>> = Vec::with_capacity(height as usize);
    let mut xmin = i32::MAX;
    let mut xmax = i32::MIN;
    let mut first_row = None;
    let mut last_row = 0;
    for y in 0..height as usize {
        let mut counts = vec![0u32; columns];
        let mut hit = false;
        for sub in 0..ys {
            let row = &bits[(y * ys + sub) * columns..(y * ys + sub + 1) * columns];
            for (k, &on) in row.iter().enumerate() {
                if on {
                    counts[k] += weight(sub);
                    hit = true;
                    let j = origin + k as i32;
                    xmin = xmin.min(j);
                    xmax = xmax.max(j);
                }
            }
        }
        if hit {
            first_row.get_or_insert(y as i32);
            last_row = y as i32;
        }
        rows.push(counts);
    }
    let Some(first_row) = first_row else {
        return Mask::default();
    };
    // Bounds hold rows that took a sample, not the outline's extent.
    let rows = &rows[first_row as usize..=last_row as usize];
    let top = top + first_row;
    let height = last_row - first_row + 1;
    let count = |row: &[u32], j: i32| -> u32 {
        let k = j - origin;
        if k < 0 || k as usize >= row.len() {
            0
        } else {
            row[k as usize]
        }
    };

    if aliased {
        let left = xmin;
        let width = xmax - xmin + 1;
        let mut data = vec![0u8; width as usize * height as usize];
        for (r, counts) in rows.iter().enumerate() {
            for j in xmin..=xmax {
                if count(counts, j) > 0 {
                    data[r * width as usize + (j - xmin) as usize] = 255;
                }
            }
        }
        return Mask { left, top, width, height, channels: 1, data };
    }

    if clear_type {
        // One 1/3-pixel subpixel is xs/3 sample columns; the filter is a
        // 3-tap box over subpixels, so it reaches one subpixel further out
        // on each side.
        let per = (xs / 3) as i32;
        let s_min = xmin.div_euclid(per);
        let s_max = xmax.div_euclid(per);
        let out_min = s_min - 1;
        let out_max = s_max + 1;
        let left = out_min.div_euclid(3);
        let right = out_max.div_euclid(3) + 1;
        let width = right - left;
        let norm = per as f32 * weight_sum as f32;
        let mut sub = vec![0f32; (out_max - out_min + 3) as usize];
        let mut data = vec![0u8; width as usize * height as usize * 3];
        for (r, counts) in rows.iter().enumerate() {
            for b in out_min - 1..=out_max + 1 {
                let mut total = 0;
                for k in 0..per {
                    total += count(counts, b * per + k);
                }
                sub[(b - out_min + 1) as usize] = total as f32 / norm;
            }
            for b in out_min..=out_max {
                let i = (b - out_min + 1) as usize;
                let v = (sub[i - 1] + sub[i] + sub[i + 1]) / 3.0;
                let px = b.div_euclid(3) - left;
                let col = b.rem_euclid(3) as usize;
                let di = (r * width as usize + px as usize) * 3 + col;
                data[di] = (v * 255.0 + 0.5).clamp(0.0, 255.0) as u8;
            }
        }
        return Mask { left, top, width, height, channels: 3, data };
    }

    let left = xmin.div_euclid(xs as i32);
    let right = xmax.div_euclid(xs as i32) + 1;
    let width = right - left;
    let mut data = vec![0u8; width as usize * height as usize];
    let total = (xs as u32 * weight_sum) as f32;
    let mut pixel_counts = vec![0u32; width as usize];
    for (r, counts) in rows.iter().enumerate() {
        pixel_counts.fill(0);
        for j in xmin..=xmax {
            let c = count(counts, j);
            if c != 0 {
                pixel_counts[(j.div_euclid(xs as i32) - left) as usize] += c;
            }
        }
        for (x, &c) in pixel_counts.iter().enumerate() {
            data[r * width as usize + x] = (c as f32 / total * 255.0 + 0.5) as u8;
        }
    }
    Mask { left, top, width, height, channels: 1, data }
}

const EDGE_BIAS: f32 = 1.0 / 16384.0;

const DROPOUT_H: u8 = 1;
const DROPOUT_V: u8 = 2;

/// Which dropout passes run. The reference keeps thin horizontal strokes
/// that fall between sample rows in the modes with one sample row per
/// pixel, leaving stroke tips (stubs) alone. `RW_DROPOUT=0|h|v|hv`
/// overrides, for experiments.
fn dropout_mode() -> u8 {
    match std::env::var("RW_DROPOUT").as_deref() {
        Ok("0") => 0,
        Ok("h") => DROPOUT_H,
        Ok("v") => DROPOUT_V,
        Ok("hv") => DROPOUT_H | DROPOUT_V,
        _ => DROPOUT_V,
    }
}

/// Covered intervals of the vertical line at `x`, in device y, with the
/// (contour, edge) that bounds each end.
fn spans_vertical_into(outline: &Outline, x: f32, out: &mut Vec<(f32, f32, (usize, usize), (usize, usize))>) {
    out.clear();
    let mut ys: Vec<(f32, i32, (usize, usize))> = Vec::new();
    for (ci, contour) in outline.contours.iter().enumerate() {
        let n = contour.len();
        if n < 3 {
            continue;
        }
        for i in 0..n {
            let a = contour[i];
            let b = contour[(i + 1) % n];
            if (a.x <= x && b.x > x) || (b.x <= x && a.x > x) {
                let t = (x - a.x) / (b.x - a.x);
                ys.push((a.y + (b.y - a.y) * t, if b.x > a.x { 1 } else { -1 }, (ci, i)));
            }
        }
    }
    ys.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
    let mut winding = 0;
    let mut start = (0.0f32, (0, 0));
    for (y, dir, e) in ys {
        let before = winding;
        winding += dir;
        if before == 0 && winding != 0 {
            start = (y, e);
        } else if before != 0 && winding == 0 && y > start.0 {
            out.push((start.0, y, start.1, e));
        }
    }
}

/// The vertex where the x-monotone run through edge `e` ends, walking
/// toward larger x (`right`) or smaller x.
fn run_end(outline: &Outline, e: (usize, usize), right: bool) -> (usize, usize) {
    let c = &outline.contours[e.0];
    let n = c.len();
    let (a, b) = (e.1, (e.1 + 1) % n);
    let forward = (c[b].x > c[a].x) == right;
    let mut v = if forward { b } else { a };
    for _ in 0..n {
        let w = if forward { (v + 1) % n } else { (v + n - 1) % n };
        let better = if right { c[w].x >= c[v].x } else { c[w].x <= c[v].x };
        if !better || w == v {
            break;
        }
        v = w;
    }
    (e.0, v)
}

/// A dropout at column `x` is a stub when its two edges meet at a stroke
/// tip less than one column away; those are left alone.
fn is_stub(outline: &Outline, x: f32, step: f32, e0: (usize, usize), e1: (usize, usize)) -> bool {
    if e0.0 != e1.0 {
        return false;
    }
    for right in [true, false] {
        let t0 = run_end(outline, e0, right);
        let t1 = run_end(outline, e1, right);
        if t0 == t1 {
            let tip = outline.contours[t0.0][t0.1].x;
            if (tip - x).abs() < step {
                return true;
            }
        }
    }
    false
}

/// Spans on row `y`, counting samples on a horizontal boundary as inside:
/// when a vertex lies exactly on the row, the spans just above and just
/// below are merged.
fn spans_at_closed(
    outline: &Outline,
    y: f32,
    vertex_ys: &[f32],
    out: &mut Vec<(f32, f32)>,
    extra: &mut Vec<(f32, f32)>,
) {
    if vertex_ys.binary_search_by(|v| v.partial_cmp(&y).unwrap_or(std::cmp::Ordering::Less)).is_err() {
        spans_at_into(outline, y, out);
        return;
    }
    spans_at_into(outline, y - EDGE_BIAS, out);
    spans_at_into(outline, y + EDGE_BIAS, extra);
    out.extend_from_slice(extra);
    out.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
    let mut merged: Vec<(f32, f32)> = Vec::with_capacity(out.len());
    for &(a, b) in out.iter() {
        match merged.last_mut() {
            Some(last) if a <= last.1 => last.1 = last.1.max(b),
            _ => merged.push((a, b)),
        }
    }
    *out = merged;
}

pub(crate) fn spans_at(outline: &Outline, y: f32) -> Vec<(f32, f32)> {
    let mut out = Vec::new();
    spans_at_into(outline, y, &mut out);
    out
}

fn spans_at_into(outline: &Outline, y: f32, out: &mut Vec<(f32, f32)>) {
    out.clear();
    let mut xs: Vec<(f32, i32)> = Vec::new();
    for contour in &outline.contours {
        let n = contour.len();
        if n < 3 {
            continue;
        }
        for i in 0..n {
            let a = contour[i];
            let b = contour[(i + 1) % n];
            if (a.y <= y && b.y > y) || (b.y <= y && a.y > y) {
                let t = (y - a.y) / (b.y - a.y);
                // A sample exactly on an edge belongs to the side the edge
                // faces: edges running down the device (up the font) count
                // it as left of them, edges running up as right of them.
                // For well-formed outlines that includes it either way;
                // it matters once hinting folds a contour over.
                let dir = if b.y > a.y { 1 } else { -1 };
                let x = a.x + (b.x - a.x) * t + dir as f32 * EDGE_BIAS;
                xs.push((x, dir));
            }
        }
    }
    if xs.len() < 2 {
        return;
    }
    xs.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
    let mut winding = 0;
    let mut start = 0.0f32;
    for (x, dir) in xs {
        let before = winding;
        winding += dir;
        if before == 0 && winding != 0 {
            start = x;
        } else if before != 0 && winding == 0 && x > start {
            out.push((start, x));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::font::{Outline, Point};

    #[test]
    fn embolden_moves_right_edges_only() {
        for flip in [false, true] {
            let mut pts = vec![
                Point { x: 1.0, y: 1.0 },
                Point { x: 1.0, y: 5.0 },
                Point { x: 3.0, y: 5.0 },
                Point { x: 3.0, y: 1.0 },
            ];
            if flip {
                pts.reverse();
            }
            let mut o = Outline { contours: vec![pts] };
            crate::font::embolden_x(&mut o, 0.5);
            let xs: Vec<f32> = o.contours[0].iter().map(|p| p.x).collect();
            let min = xs.iter().cloned().fold(f32::MAX, f32::min);
            let max = xs.iter().cloned().fold(f32::MIN, f32::max);
            assert!((min - 1.0).abs() < 1e-5 && (max - 3.5).abs() < 1e-5, "{xs:?}");
        }
    }

    #[test]
    fn square_covers_pixels() {
        let outline = Outline {
            contours: vec![vec![
                Point { x: 1.0, y: 1.0 },
                Point { x: 5.0, y: 1.0 },
                Point { x: 5.0, y: 5.0 },
                Point { x: 1.0, y: 5.0 },
            ]],
        };
        let m = rasterize(&outline, false, false);
        assert_eq!((m.left, m.top, m.width, m.height), (1, 1, 4, 4));
        assert_eq!(m.data[0], 255);
        let ct = rasterize(&outline, true, false);
        assert_eq!((ct.left, ct.top, ct.width, ct.height), (0, 1, 6, 4));
        for row in ct.data.chunks(ct.width as usize * 3) {
            assert_eq!(&row[..3], &[0, 0, 85]);
            assert_eq!(&row[3..6], &[170, 255, 255]);
            assert_eq!(&row[(ct.width as usize - 1) * 3..], &[85, 0, 0]);
        }
    }
}
