//! Recover hinted vertical edge positions to 1/64 px from rendered masks.
//!
//! Renders glyph 'A' in grayscale NATURAL mode (eight samples per pixel,
//! one sample row) at eight origin offsets k/64 and intersects what each
//! render says about where every run of covered samples starts and ends.
//!
//! ```sh
//! cargo run --release --example probe_edges -- font.ttf --size 12 --row -5 [--mode 4]
//! ```

#[path = "harness/mod.rs"]
mod harness;
use harness::*;

/// Runs of covered samples in one mask row, as sample-index intervals,
/// in device sample units (pixel * 8).
fn runs(d: &Dump, row: i32) -> Vec<(i32, i32)> {
    if row < d.bounds.top || row >= d.bounds.bottom {
        return vec![];
    }
    let w = (d.bounds.right - d.bounds.left) as usize;
    let r = (row - d.bounds.top) as usize;
    let counts: Vec<i32> = (0..w)
        .map(|x| ((d.pixels[r * w + x] as f32) * 8.0 / 255.0).round() as i32)
        .collect();
    let mut out = Vec::new();
    let mut x = 0;
    while x < w {
        if counts[x] == 0 {
            x += 1;
            continue;
        }
        let start_px = x;
        while x < w && counts[x] > 0 {
            x += 1;
        }
        let end_px = x - 1;
        let px0 = d.bounds.left + start_px as i32;
        let px1 = d.bounds.left + end_px as i32;
        if start_px == end_px && counts[start_px] < 8 {
            // A lone partial pixel: position inside it is unknown.
            continue;
        }
        // Partial edge pixels hold their samples toward the run's inside.
        let s0 = px0 * 8 + (8 - counts[start_px]);
        let s1 = px1 * 8 + counts[end_px] - 1;
        out.push((s0, s1));
    }
    out
}

/// Edge positions (left, right of each run) as intervals in 64ths of a
/// pixel, intersected over origin offsets.
fn edges(factory: *mut std::ffi::c_void, face: *mut std::ffi::c_void, glyph: u16, p: Params, row: i32) -> Option<Vec<((i32, i32), (i32, i32))>> {
    let mut acc: Option<Vec<((i32, i32), (i32, i32))>> = None;
    for k in 0..1 {
        let q = Params { x: k as f32 / 64.0, ..p };
        let d = unsafe { dump(factory, face, glyph, q)? };
        let rs = runs(&d, row);
        // Sample s (centre (s+0.5)/8 px) is covered when it lies inside the
        // edge pair: first covered s0 means L+o in ((s0-0.5)/8, (s0+0.5)/8].
        let cur: Vec<_> = rs
            .iter()
            .map(|&(s0, s1)| {
                let lo = (s0 * 8 - 4) - k;
                let hi = (s0 * 8 + 4) - k;
                let rlo = (s1 * 8 + 4) - k;
                let rhi = (s1 * 8 + 12) - k;
                ((lo, hi), (rlo, rhi))
            })
            .collect();
        acc = Some(match acc {
            None => cur,
            Some(prev) if prev.len() == cur.len() => prev
                .iter()
                .zip(&cur)
                .map(|(a, b)| (((a.0).0.max((b.0).0), (a.0).1.min((b.0).1)), ((a.1).0.max((b.1).0), (a.1).1.min((b.1).1))))
                .collect(),
            Some(_) => return None,
        });
    }
    acc
}

fn fmt(v: &[((i32, i32), (i32, i32))]) -> String {
    v.iter()
        .map(|((a, b), (c, d))| {
            let l = if a < b { format!("{:.3}", (*b as f32) / 64.0) } else { format!("?{a},{b}") };
            let r = if c < d { format!("{:.3}", (*d as f32) / 64.0) } else { format!("?{c},{d}") };
            format!("[{l} .. {r}]")
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn main() {
    let mut font = String::new();
    let mut size = 12.0f32;
    let mut row = -5;
    let mut mode = 4;
    let mut grid = 0;
    let mut ch = 'A';
    let mut oracle_path = "/usr/lib/wintype/libdwritecore.so".to_string();
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--size" => size = args.next().unwrap().parse().unwrap(),
            "--row" => row = args.next().unwrap().parse().unwrap(),
            "--mode" => mode = args.next().unwrap().parse().unwrap(),
            "--grid" => grid = args.next().unwrap().parse().unwrap(),
            "--char" => ch = args.next().unwrap().chars().next().unwrap(),
            "--oracle" => oracle_path = args.next().unwrap(),
            _ => font = a,
        }
    }
    unsafe {
        let theirs = oracle(&oracle_path);
        let (tf, tface) = face_for(theirs, &font);
        let (of, oface) = face_for(dwritecore::DWriteCoreCreateFactory, &font);
        let g = glyph_index(tface, ch);
        let p = Params { size, mode, aa: 1, grid, x: 0.0, y: 0.0 };
        let a = edges(tf, tface, g, p, row);
        let b = edges(of, oface, g, p, row);
        println!("theirs {}", a.as_deref().map_or("unstable".into(), fmt));
        println!("ours   {}", b.as_deref().map_or("unstable".into(), fmt));
    }
}
