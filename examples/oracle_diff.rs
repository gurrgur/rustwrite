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

use std::ffi::{c_void, CString};

use dwritecore::PublicGuid as Guid;

const IID_FACTORY: Guid = Guid {
    data1: 0xb859ee5a,
    data2: 0xd838,
    data3: 0x4b5b,
    data4: [0xa2, 0xe8, 0x1a, 0xdc, 0x7d, 0x93, 0xdb, 0x48],
};

#[repr(C)]
#[derive(Clone, Copy)]
struct Run {
    face: *mut c_void,
    em: f32,
    count: u32,
    indices: *const u16,
    advances: *const f32,
    offsets: *const f32,
    sideways: i32,
    bidi: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
struct Rect {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

type Create = unsafe extern "C" fn(i32, *const Guid, *mut *mut c_void) -> i32;

unsafe fn slot(obj: *mut c_void, index: usize) -> usize {
    let vt = *(obj as *const *const usize);
    *vt.add(index)
}

struct Dump {
    bounds: Rect,
    channels: usize,
    pixels: Vec<u8>,
}

#[derive(Clone, Copy)]
struct Params {
    size: f32,
    mode: i32,
    aa: i32,
    grid: i32,
    x: f32,
    y: f32,
}

unsafe fn face_for(create: Create, font: &str) -> (*mut c_void, *mut c_void) {
    let mut factory: *mut c_void = std::ptr::null_mut();
    assert_eq!(create(0, &IID_FACTORY, &mut factory), 0);
    let path: Vec<u16> = font.encode_utf16().chain(Some(0)).collect();
    let mut file: *mut c_void = std::ptr::null_mut();
    let create_file: unsafe extern "system" fn(
        *mut c_void,
        *const u16,
        *const u64,
        *mut *mut c_void,
    ) -> i32 = std::mem::transmute(slot(factory, 7));
    assert!(create_file(factory, path.as_ptr(), std::ptr::null(), &mut file) >= 0);
    let mut supported = 0i32;
    let mut file_type = 0i32;
    let mut face_type = 0i32;
    let mut face_count = 0u32;
    let analyze: unsafe extern "system" fn(
        *mut c_void,
        *mut i32,
        *mut i32,
        *mut i32,
        *mut u32,
    ) -> i32 = std::mem::transmute(slot(file, 5));
    analyze(file, &mut supported, &mut file_type, &mut face_type, &mut face_count);
    let mut face: *mut c_void = std::ptr::null_mut();
    let create_face: unsafe extern "system" fn(
        *mut c_void,
        i32,
        u32,
        *const *mut c_void,
        u32,
        u32,
        *mut *mut c_void,
    ) -> i32 = std::mem::transmute(slot(factory, 9));
    assert!(create_face(factory, face_type, 1, &file, 0, 0, &mut face) >= 0);
    (factory, face)
}

unsafe fn glyph_index(face: *mut c_void, ch: char) -> u16 {
    let cp = ch as u32;
    let mut glyph = 0u16;
    let indices: unsafe extern "system" fn(*mut c_void, *const u32, u32, *mut u16) -> i32 =
        std::mem::transmute(slot(face, 11));
    indices(face, &cp, 1, &mut glyph);
    glyph
}

unsafe fn dump(factory: *mut c_void, face: *mut c_void, glyph: u16, p: Params) -> Option<Dump> {
    let advance = 0.0f32;
    let run = Run {
        face,
        em: p.size,
        count: 1,
        indices: &glyph,
        advances: &advance,
        offsets: std::ptr::null(),
        sideways: 0,
        bidi: 0,
    };
    let mut analysis: *mut c_void = std::ptr::null_mut();
    let create_analysis: unsafe extern "system" fn(
        *mut c_void,
        *const Run,
        *const c_void,
        i32,
        i32,
        i32,
        i32,
        f32,
        f32,
        *mut *mut c_void,
    ) -> i32 = std::mem::transmute(slot(factory, 30));
    let hr = create_analysis(
        factory,
        &run,
        std::ptr::null(),
        p.mode,
        0,
        p.grid,
        p.aa,
        p.x,
        p.y,
        &mut analysis,
    );
    if hr < 0 {
        return None;
    }
    let texture = if p.mode == 1 || p.aa == 1 { 0 } else { 1 };
    let channels = if texture == 1 { 3 } else { 1 };
    let mut bounds = Rect::default();
    let get_bounds: unsafe extern "system" fn(*mut c_void, i32, *mut Rect) -> i32 =
        std::mem::transmute(slot(analysis, 3));
    get_bounds(analysis, texture, &mut bounds);
    let width = (bounds.right - bounds.left).max(0) as usize;
    let height = (bounds.bottom - bounds.top).max(0) as usize;
    let mut pixels = vec![0u8; width * height * channels];
    let create_texture: unsafe extern "system" fn(*mut c_void, i32, *const Rect, *mut u8, u32) -> i32 =
        std::mem::transmute(slot(analysis, 4));
    if !pixels.is_empty()
        && create_texture(analysis, texture, &bounds, pixels.as_mut_ptr(), pixels.len() as u32) < 0
    {
        return None;
    }
    Some(Dump {
        bounds,
        channels,
        pixels,
    })
}

/// Places `d` on the union grid of both bounds.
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
