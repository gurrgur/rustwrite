//! Render text lines through the stock library and ours, stacked for visual
//! comparison: reference, ours, and the difference amplified 4x.
//!
//! ```sh
//! cargo run --release --example render_text -- out.ppm --size 13.333 \
//!     --mode 0 --aa 0 --text "The quick brown fox" font1.ttf font2.ttf ...
//! ```
//! ClearType masks are shown as black text on white with no gamma, one
//! subpixel per channel (RGB stripe); grayscale likewise.

#[path = "harness/mod.rs"]
mod harness;
use harness::*;
use std::ffi::c_void;

struct Canvas {
    w: usize,
    h: usize,
    rgb: Vec<u8>,
}

impl Canvas {
    fn new(w: usize, h: usize) -> Self {
        Self { w, h, rgb: vec![255; w * h * 3] }
    }
}

unsafe fn advances(face: *mut c_void, glyphs: &[u16], size: f32) -> Vec<f32> {
    #[repr(C)]
    #[derive(Default, Clone, Copy)]
    struct FontMetrics {
        upem: u16,
        rest: [u16; 9],
    }
    let mut fm = FontMetrics::default();
    let get_metrics: unsafe extern "system" fn(*mut c_void, *mut FontMetrics) = std::mem::transmute(slot(face, 8));
    get_metrics(face, &mut fm);
    let mut gm = vec![[0i32; 7]; glyphs.len()];
    let get_gm: unsafe extern "system" fn(*mut c_void, *const u16, u32, *mut [i32; 7], i32) -> i32 =
        std::mem::transmute(slot(face, 10));
    get_gm(face, glyphs.as_ptr(), glyphs.len() as u32, gm.as_mut_ptr(), 0);
    gm.iter().map(|m| m[1] as f32 * size / fm.upem.max(1) as f32).collect()
}

/// Rasterizes a whole run; returns (bounds, channels, pixels).
unsafe fn run_mask(factory: *mut c_void, face: *mut c_void, glyphs: &[u16], adv: &[f32], size: f32, mode: i32, aa: i32, x: f32, y: f32) -> Option<(Rect, usize, Vec<u8>)> {
    let run = Run {
        face,
        em: size,
        count: glyphs.len() as u32,
        indices: glyphs.as_ptr(),
        advances: adv.as_ptr(),
        offsets: std::ptr::null(),
        sideways: 0,
        bidi: 0,
    };
    let mut analysis: *mut c_void = std::ptr::null_mut();
    let create: unsafe extern "system" fn(*mut c_void, *const Run, *const c_void, i32, i32, i32, i32, f32, f32, *mut *mut c_void) -> i32 =
        std::mem::transmute(slot(factory, 30));
    if create(factory, &run, std::ptr::null(), mode, 0, 0, aa, x, y, &mut analysis) < 0 {
        return None;
    }
    let texture = if aa == 1 || mode == 1 { 0 } else { 1 };
    let channels = if texture == 1 { 3 } else { 1 };
    let mut b = Rect::default();
    let bounds: unsafe extern "system" fn(*mut c_void, i32, *mut Rect) -> i32 = std::mem::transmute(slot(analysis, 3));
    bounds(analysis, texture, &mut b);
    let w = (b.right - b.left).max(0) as usize;
    let h = (b.bottom - b.top).max(0) as usize;
    let mut px = vec![0u8; w * h * channels];
    if !px.is_empty() {
        let tex: unsafe extern "system" fn(*mut c_void, i32, *const Rect, *mut u8, u32) -> i32 = std::mem::transmute(slot(analysis, 4));
        tex(analysis, texture, &b, px.as_mut_ptr(), px.len() as u32);
    }
    Some((b, channels, px))
}

fn blit(c: &mut Canvas, m: &(Rect, usize, Vec<u8>), ox: i32, oy: i32) {
    let (b, ch, px) = m;
    let w = (b.right - b.left) as usize;
    for yy in b.top..b.bottom {
        for xx in b.left..b.right {
            let (cx, cy) = (xx + ox, yy + oy);
            if cx < 0 || cy < 0 || cx as usize >= c.w || cy as usize >= c.h {
                continue;
            }
            let si = (((yy - b.top) as usize) * w + (xx - b.left) as usize) * ch;
            let di = (cy as usize * c.w + cx as usize) * 3;
            for k in 0..3 {
                let v = px[si + if *ch == 3 { k } else { 0 }];
                c.rgb[di + k] = c.rgb[di + k].min(255 - v);
            }
        }
    }
}

fn main() {
    let mut out = String::new();
    let mut size = 13.333f32;
    let mut mode = 0;
    let mut aa = 0;
    let mut text = "The quick brown fox jumps over the lazy dog. 0123456789".to_string();
    let mut fonts = Vec::new();
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--size" => size = args.next().unwrap().parse().unwrap(),
            "--mode" => mode = args.next().unwrap().parse().unwrap(),
            "--aa" => aa = args.next().unwrap().parse().unwrap(),
            "--text" => text = args.next().unwrap(),
            _ if out.is_empty() => out = a,
            _ => fonts.push(a),
        }
    }
    let line_h = (size * 1.6).ceil() as i32;
    let block = line_h * 3 + 6;
    let width = (text.chars().count() as f32 * size * 0.62) as usize + 20;
    let mut canvas = Canvas::new(width, (block as usize) * fonts.len() + 4);
    unsafe {
        let theirs = oracle("/usr/lib/wintype/libdwritecore.so");
        for (fi, font) in fonts.iter().enumerate() {
            let (tf, tface) = face_for(theirs, font);
            let (of, oface) = face_for(dwritecore::DWriteCoreCreateFactory, font);
            let glyphs: Vec<u16> = text.chars().map(|c| glyph_index(tface, c)).collect();
            let adv = advances(tface, &glyphs, size);
            let base = fi as i32 * block;
            let baseline = (size * 1.2) as i32;
            let a = run_mask(tf, tface, &glyphs, &adv, size, mode, aa, 10.0, 0.0);
            let b = run_mask(of, oface, &glyphs, &adv, size, mode, aa, 10.0, 0.0);
            if let Some(a) = &a {
                blit(&mut canvas, a, 0, base + baseline);
            }
            if let Some(b) = &b {
                blit(&mut canvas, b, 0, base + line_h + baseline);
            }
            // Difference row: |theirs - ours| x4, drawn dark on white.
            if let (Some(a), Some(b)) = (&a, &b) {
                let mut ca = Canvas::new(canvas.w, line_h as usize * 2);
                let mut cb = Canvas::new(canvas.w, line_h as usize * 2);
                blit(&mut ca, a, 0, baseline);
                blit(&mut cb, b, 0, baseline);
                for y in 0..line_h as usize {
                    for x in 0..canvas.w {
                        let dy = base as usize + 2 * line_h as usize + y;
                        if dy >= canvas.h {
                            continue;
                        }
                        for k in 0..3 {
                            let i = (y * canvas.w + x) * 3 + k;
                            let d = (ca.rgb[i] as i32 - cb.rgb[i] as i32).unsigned_abs() * 4;
                            canvas.rgb[(dy * canvas.w + x) * 3 + k] = 255 - d.min(255) as u8;
                        }
                    }
                }
            }
        }
    }
    let mut ppm = format!("P6\n{} {}\n255\n", canvas.w, canvas.h).into_bytes();
    ppm.extend_from_slice(&canvas.rgb);
    std::fs::write(&out, ppm).unwrap();
}
