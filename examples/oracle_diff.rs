//! Compare glyph masks against the stock libdwritecore, glyph by glyph.
//!
//! ```sh
//! cargo run --release --example oracle_diff -- \
//!     --oracle /usr/lib/wintype/libdwritecore.so \
//!     --font /usr/share/fonts/TTF/segoeui.ttf --text Hamburg \
//!     --sizes 9,12,16 --mode 5 --aa 0 [--show] [--x 0.25]
//! ```
//!
//! `--mode` is a DWRITE_RENDERING_MODE1, `--aa` a DWRITE_TEXT_ANTIALIAS_MODE,
//! `--grid` a DWRITE_GRID_FIT_MODE. `--show` prints both masks side by side.

#[path = "harness/mod.rs"]
mod harness;
use harness::*;
use std::ffi::CString;
fn on_grid(d: &Dump, u: Rect) -> Vec<u8> {
    let w = (u.right - u.left) as usize;
    let h = (u.bottom - u.top) as usize;
    let c = d.channels;
    let dw = (d.bounds.right - d.bounds.left) as usize;
    let mut out = vec![0u8; w * h * c];
    for y in d.bounds.top..d.bounds.bottom {
        for x in d.bounds.left..d.bounds.right {
            for k in 0..c {
                let si = (((y - d.bounds.top) as usize) * dw + (x - d.bounds.left) as usize) * c + k;
                let di = (((y - u.top) as usize) * w + (x - u.left) as usize) * c + k;
                out[di] = d.pixels[si];
            }
        }
    }
    out
}

fn shade(v: u8) -> char {
    const RAMP: &[u8] = b" .:-=+*#%@";
    RAMP[(v as usize * (RAMP.len() - 1) + 127) / 255] as char
}

fn main() {
    let mut oracle = "/usr/lib/wintype/libdwritecore.so".to_string();
    let mut font = "/usr/share/fonts/TTF/Segoe-UI-Variable-Static-Display.ttf".to_string();
    let mut text = "Hamburgefonstiv".to_string();
    let mut sizes = vec![9.0f32, 12.0, 13.333, 16.0, 24.0];
    let mut p = Params {
        size: 0.0,
        mode: 5,
        aa: 0,
        grid: 0,
        x: 0.0,
        y: 0.0,
    };
    let mut show = false;
    let mut hex = false;
    let mut toprow = false;
    let mut glyph_ids: Option<Vec<u16>> = None;
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        let mut v = || args.next().expect("missing value");
        match a.as_str() {
            "--oracle" => oracle = v(),
            "--font" => font = v(),
            "--text" => text = v(),
            "--sizes" => sizes = v().split(',').map(|s| s.parse().unwrap()).collect(),
            "--mode" => p.mode = v().parse().unwrap(),
            "--aa" => p.aa = v().parse().unwrap(),
            "--grid" => p.grid = v().parse().unwrap(),
            "--x" => p.x = v().parse().unwrap(),
            "--y" => p.y = v().parse().unwrap(),
            "--glyphs" => {
                glyph_ids = Some(v().split(',').map(|s| s.parse().unwrap()).collect())
            }
            "--show" => show = true,
            "--hex" => hex = true,
            "--toprow" => toprow = true,
            _ => panic!("unknown argument {a}"),
        }
    }
    unsafe {
        let cpath = CString::new(oracle).unwrap();
        let handle = libc::dlopen(cpath.as_ptr(), libc::RTLD_NOW);
        assert!(!handle.is_null(), "dlopen oracle");
        let sym = libc::dlsym(handle, c"DWriteCoreCreateFactory".as_ptr());
        let theirs: Create = std::mem::transmute(sym);
        let (tf, tface) = face_for(theirs, &font);
        let (of, oface) = face_for(dwritecore::DWriteCoreCreateFactory, &font);
        let glyphs: Vec<(String, u16)> = match glyph_ids {
            Some(ids) => ids.into_iter().map(|g| (format!("#{g}"), g)).collect(),
            None => text
                .chars()
                .map(|c| (c.to_string(), glyph_index(tface, c)))
                .collect(),
        };
        let mut total = 0.0f64;
        let mut n = 0usize;
        let mut exact = 0usize;
        let mut bounds_off = 0usize;
        for &size in &sizes {
            let mut line = format!("{size:>7}:");
            for (name, g) in &glyphs {
                let p = Params { size, ..p };
                let a = dump(tf, tface, *g, p);
                let b = dump(of, oface, *g, p);
                let (Some(a), Some(b)) = (a, b) else {
                    line += &format!(" {name}=fail");
                    continue;
                };
                let u = Rect {
                    left: a.bounds.left.min(b.bounds.left),
                    top: a.bounds.top.min(b.bounds.top),
                    right: a.bounds.right.max(b.bounds.right),
                    bottom: a.bounds.bottom.max(b.bounds.bottom),
                };
                if a.channels != b.channels {
                    line += &format!(" {name}=chan");
                    continue;
                }
                let ga = on_grid(&a, u);
                let gb = on_grid(&b, u);
                let diff = if ga.is_empty() {
                    0.0
                } else {
                    ga.iter().zip(&gb).map(|(x, y)| x.abs_diff(*y) as f64).sum::<f64>()
                        / ga.len() as f64
                };
                total += diff;
                n += 1;
                if ga == gb {
                    exact += 1;
                }
                if toprow {
                    let w = (a.bounds.right - a.bounds.left) as usize * a.channels;
                    let ta = a.pixels[..w].iter().max().copied().unwrap_or(0);
                    let w2 = (b.bounds.right - b.bounds.left) as usize * b.channels;
                    let tb = b.pixels[..w2].iter().max().copied().unwrap_or(0);
                    println!("TOP {size} {} {} {ta} {tb}", a.bounds.top, b.bounds.top);
                }
                let flag = if a.bounds != b.bounds {
                    bounds_off += 1;
                    "!"
                } else {
                    ""
                };
                line += &format!(" {name}={diff:.1}{flag}");
                if show {
                    let w = (u.right - u.left) as usize;
                    let c = a.channels;
                    println!(
                        "--- {name} size {size} theirs {:?} ours {:?}",
                        a.bounds, b.bounds
                    );
                    for y in 0..(u.bottom - u.top) as usize {
                        let row = |g: &[u8]| -> String {
                            (0..w * c).map(|i| shade(g[y * w * c + i])).collect()
                        };
                        let d: String = (0..w * c)
                            .map(|i| {
                                let i = y * w * c + i;
                                let dv = ga[i] as i32 - gb[i] as i32;
                                if dv.abs() <= 2 {
                                    '.'
                                } else if dv > 0 {
                                    if dv > 40 { '+' } else { '\'' }
                                } else if dv < -40 {
                                    '-'
                                } else {
                                    ','
                                }
                            })
                            .collect();
                        if hex {
                            let r = |g: &[u8]| -> String {
                                (0..w * c).map(|i| format!("{:3}", g[y * w * c + i])).collect::<Vec<_>>().join("")
                            };
                            println!("T {}\nO {}", r(&ga), r(&gb));
                        } else {
                            println!("{} | {} | {}", row(&ga), row(&gb), d);
                        }
                    }
                }
            }
            println!("{line}");
        }
        println!(
            "mean {:.2} over {n} masks, {exact} exact, {bounds_off} with different bounds",
            total / n.max(1) as f64
        );
    }
}
