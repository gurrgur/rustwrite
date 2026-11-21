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
const CT_Y_SAMPLES: usize = 8;
const GRAY_SAMPLES: usize = 4;

pub fn rasterize(outline: &Outline, clear_type: bool, aliased: bool) -> Mask {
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
    if !min_x.is_finite() || max_x <= min_x || max_y <= min_y {
        return Mask::default();
    }

    let top = min_y.floor() as i32;
    let bottom = max_y.ceil() as i32;
    let height = bottom - top;
    if height <= 0 || height > 16384 {
        return Mask::default();
    }
    let (xs, ys) = if aliased {
        (1usize, 1usize)
    } else if clear_type {
        (CT_X_SAMPLES, CT_Y_SAMPLES)
    } else {
        (GRAY_SAMPLES, GRAY_SAMPLES)
    };

    // xbin: one count per 1/xs pixel column. The row is one line of samples.
    let mut xmin = i32::MAX;
    let mut xmax = i32::MIN;
    let mut rows: Vec<Vec<u32>> = Vec::with_capacity(height as usize);
    let mut spans = Vec::new();
    for y in 0..height {
        let mut counts: Vec<u32> = Vec::new();
        let mut row_min = i32::MAX;
        let mut row_max = i32::MIN;
        for sub in 0..ys {
            let yy = top as f32 + y as f32 + (sub as f32 + 0.5) / ys as f32;
            spans_at_into(outline, yy, &mut spans);
            for &(x0, x1) in &spans {
                if x1 <= x0 {
                    continue;
                }
                let j0 = ((x0 * xs as f32) - 0.5).ceil() as i32;
                let j1 = ((x1 * xs as f32) - 0.5).floor() as i32;
                for j in j0..=j1 {
                    if j < 0 {
                        continue;
                    }
                    if counts.len() <= j as usize {
                        counts.resize(j as usize + 1, 0);
                    }
                    counts[j as usize] += 1;
                    row_min = row_min.min(j);
                    row_max = row_max.max(j);
                }
            }
        }
        if row_min != i32::MAX {
            xmin = xmin.min(row_min);
            xmax = xmax.max(row_max);
        }
        rows.push(counts);
    }
    if xmin == i32::MAX {
        return Mask::default();
    }

    if aliased {
        let left = xmin;
        let width = xmax - xmin + 1;
        let mut data = vec![0u8; width as usize * height as usize];
        for (row, counts) in rows.iter().enumerate() {
            for j in xmin..=xmax {
                if counts.get(j as usize).copied().unwrap_or(0) > 0 {
                    data[row * width as usize + (j - xmin) as usize] = 255;
                }
            }
        }
        return Mask {
            left,
            top,
            width,
            height,
            channels: 1,
            data,
        };
    }

    if clear_type {
        // One 1/3-pixel column is two 1/6-pixel samples.
        let s_min = xmin / 2;
        let s_max = xmax / 2;
        let out_min = s_min - 1;
        let out_max = s_max + 1;
        let base = out_min - 1;
        let left = out_min.div_euclid(3);
        let right = out_max.div_euclid(3) + 1;
        let width = right - left;
        let mut s = vec![0f32; (out_max - base + 2) as usize];
        let mut data = vec![0u8; width as usize * height as usize * 3];
        for (row, counts) in rows.iter().enumerate() {
            s.fill(0.0);
            for b in base..=out_max + 1 {
                let a = if 2 * b >= 0 {
                    counts.get((2 * b) as usize).copied().unwrap_or(0) as f32
                } else {
                    0.0
                };
                let c = if 2 * b + 1 >= 0 {
                    counts.get((2 * b + 1) as usize).copied().unwrap_or(0) as f32
                } else {
                    0.0
                };
                s[(b - base) as usize] = (a + c) / (2.0 * ys as f32);
            }
            for b in out_min..=out_max {
                let i = (b - base) as usize;
                let y = (s[i - 1] + s[i] + s[i + 1]) / 3.0;
                let px = b.div_euclid(3) - left;
                let col = b.rem_euclid(3) as usize;
                if px >= 0 && px < width {
                    let di = (row * width as usize + px as usize) * 3 + col;
                    data[di] = (y * 255.0 + 0.5).clamp(0.0, 255.0) as u8;
                }
            }
        }
        return Mask {
            left,
            top,
            width,
            height,
            channels: 3,
            data,
        };
    }

    let left = xmin.div_euclid(GRAY_SAMPLES as i32);
    let right = xmax.div_euclid(GRAY_SAMPLES as i32) + 1;
    let width = right - left;
    let mut data = vec![0u8; width as usize * height as usize];
    let total = (xs * ys) as f32;
    let mut pixel_counts = vec![0u32; width as usize];
    for (row, counts) in rows.iter().enumerate() {
        pixel_counts.fill(0);
        for j in xmin..=xmax {
            if j < 0 {
                continue;
            }
            let c = counts.get(j as usize).copied().unwrap_or(0);
            if c == 0 {
                continue;
            }
            let x = j.div_euclid(GRAY_SAMPLES as i32) - left;
            if x >= 0 && x < width {
                pixel_counts[x as usize] += c;
            }
        }
        for (x, &c) in pixel_counts.iter().enumerate() {
            data[row * width as usize + x] = (c as f32 / total * 255.0 + 0.5) as u8;
        }
    }
    Mask {
        left,
        top,
        width,
        height,
        channels: 1,
        data,
    }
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
                xs.push((a.x + (b.x - a.x) * t, if b.y > a.y { 1 } else { -1 }));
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
