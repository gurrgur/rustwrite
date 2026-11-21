//! Scanline coverage rasterizer.
//!
//! DirectWrite's exact rasterizer is not public. This produces analytic
//! coverage from the same outline with the same conventions: y grows down,
//! ClearType has three subpixel columns per pixel, and grayscale has one.
//! The filter and hinting differences are calibrated against the reference
//! implementation in `tests/oracle.rs`.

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

const SUBSAMPLES: usize = 16;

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

    let left = min_x.floor() as i32;
    let top = min_y.floor() as i32;
    let right = max_x.ceil() as i32;
    let bottom = max_y.ceil() as i32;
    let width = right - left;
    let height = bottom - top;
    if width <= 0 || height <= 0 || width > 16384 || height > 16384 {
        return Mask::default();
    }
    let channels = if clear_type { 3 } else { 1 };
    let mut acc = vec![0u32; width as usize * height as usize * channels];

    if aliased {
        for y in 0..height {
            let yy = top as f32 + y as f32 + 0.5;
            let spans = spans_at(outline, yy);
            for (x0, x1) in spans {
                let sx = ((x0 + x1) * 0.5).floor() as i32 - left;
                if sx >= 0 && sx < width {
                    let i = (y as usize * width as usize + sx as usize) * channels;
                    for c in 0..channels {
                        acc[i + c] = 255;
                    }
                }
            }
        }
    } else {
        // A span crossing a pixel contributes its exact horizontal overlap
        // with each of the three ClearType subpixel columns, vertically
        // averaged over SUBSAMPLES scanlines.
        let mut spans = Vec::new();
        for y in 0..height {
            for sub in 0..SUBSAMPLES {
                let yy = top as f32 + y as f32 + (sub as f32 + 0.5) / SUBSAMPLES as f32;
                spans_at_into(outline, yy, &mut spans);
                for &(x0, x1) in &spans {
                    if x1 <= x0 {
                        continue;
                    }
                    if channels == 3 {
                        let start = x0.floor() as i32;
                        let end = x1.ceil() as i32;
                        for px in start..end {
                            if px < left || px >= right {
                                continue;
                            }
                            let pxf = px as f32;
                            for col in 0..3 {
                                let cl = pxf + col as f32 / 3.0;
                                let cr = cl + 1.0 / 3.0;
                                let overlap = (x1.min(cr) - x0.max(cl)).max(0.0);
                                if overlap > 0.0 {
                                    let i = (y as usize * width as usize
                                        + (px - left) as usize)
                                        * 3
                                        + col;
                                    acc[i] += (overlap / (1.0 / 3.0) * 255.0
                                        / SUBSAMPLES as f32
                                        + 0.5) as u32;
                                }
                            }
                        }
                    } else {
                        let start = x0.floor() as i32;
                        let end = x1.ceil() as i32;
                        for px in start..end {
                            let pxf = px as f32;
                            let overlap = (x1.min(pxf + 1.0) - x0.max(pxf)).max(0.0);
                            if overlap > 0.0 {
                                let x = px - left;
                                if x >= 0 && x < width {
                                    let i = y as usize * width as usize + x as usize;
                                    acc[i] += (overlap * 255.0 / SUBSAMPLES as f32 + 0.5) as u32;
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    let mut data = vec![0u8; acc.len()];
    for (d, a) in data.iter_mut().zip(acc.iter()) {
        *d = (*a).min(255) as u8;
    }
    Mask {
        left,
        top,
        width,
        height,
        channels: channels as u8,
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
        } else if before != 0 && winding == 0 {
            if x > start {
                out.push((start, x));
            }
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
        assert!(m.data.iter().any(|&v| v > 0), "mask is empty: {:?}", m.data);
        assert_eq!(m.data[0], 255);
    }
}
