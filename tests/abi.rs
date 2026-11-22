//! End-to-end checks through the exported COM ABI, plus an optional pixel
//! oracle against the stock Office libdwritecore.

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

#[derive(Clone, Copy)]
struct Library {
    create: Create,
}

impl Library {
    fn new(create: Create) -> Self {
        Self { create }
    }

    unsafe fn factory(&self) -> *mut c_void {
        let mut unknown: *mut c_void = std::ptr::null_mut();
        let hr = (self.create)(0, &IID_FACTORY, &mut unknown);
        assert_eq!(hr, 0, "factory creation failed");
        unknown
    }
}

unsafe fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

struct Dump {
    bounds: Rect,
    channels: usize,
    pixels: Vec<u8>,
}

unsafe fn dump_glyph(
    library: &Library,
    font: &str,
    ch: char,
    size: f32,
    mode: i32,
) -> Option<Dump> {
    dump_glyph_with(library, font, ch, size, mode, 0, 0, (0.0, 0.0))
}

unsafe fn dump_glyph_with(
    library: &Library,
    font: &str,
    ch: char,
    size: f32,
    mode: i32,
    grid: i32,
    antialias: i32,
    origin: (f32, f32),
) -> Option<Dump> {
    let factory = library.factory();
    let path = wide(font);
    let mut file: *mut c_void = std::ptr::null_mut();
    let create_file: unsafe extern "system" fn(
        *mut c_void,
        *const u16,
        *const u64,
        *mut *mut c_void,
    ) -> i32 = std::mem::transmute(slot(factory, 7));
    if create_file(factory, path.as_ptr(), std::ptr::null(), &mut file) < 0 {
        return None;
    }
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
    analyze(
        file,
        &mut supported,
        &mut file_type,
        &mut face_type,
        &mut face_count,
    );
    if supported == 0 {
        return None;
    }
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
    if create_face(factory, face_type, 1, &file, 0, 0, &mut face) < 0 {
        return None;
    }
    let cp = ch as u32;
    let mut glyph = 0u16;
    let indices: unsafe extern "system" fn(*mut c_void, *const u32, u32, *mut u16) -> i32 =
        std::mem::transmute(slot(face, 11));
    if indices(face, &cp, 1, &mut glyph) < 0 {
        return None;
    }
    let advance = 0.0f32;
    let run = Run {
        face,
        em: size,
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
    if create_analysis(
        factory,
        &run,
        std::ptr::null(),
        mode,
        0,
        grid,
        antialias,
        origin.0,
        origin.1,
        &mut analysis,
    ) < 0
    {
        return None;
    }
    // Grayscale and aliased masks come back as 1x1 textures.
    let texture = if antialias == 1 || mode == 1 { 0 } else { 1 };
    let channels = if texture == 1 { 3 } else { 1 };
    let mut bounds = Rect::default();
    let get_bounds: unsafe extern "system" fn(*mut c_void, i32, *mut Rect) -> i32 =
        std::mem::transmute(slot(analysis, 3));
    get_bounds(analysis, texture, &mut bounds);
    let width = (bounds.right - bounds.left).max(0) as usize;
    let height = (bounds.bottom - bounds.top).max(0) as usize;
    let mut pixels = vec![0u8; width * height * channels];
    let create_texture: unsafe extern "system" fn(
        *mut c_void,
        i32,
        *const Rect,
        *mut u8,
        u32,
    ) -> i32 = std::mem::transmute(slot(analysis, 4));
    if create_texture(
        analysis,
        texture,
        &bounds,
        pixels.as_mut_ptr(),
        pixels.len() as u32,
    ) < 0
    {
        return None;
    }
    Some(Dump {
        bounds,
        channels,
        pixels,
    })
}

#[test]
fn pipeline_through_abi() {
    let lib = Library::new(dwritecore::DWriteCoreCreateFactory);
    let font = std::env::var("RUSTWRITE_FONT")
        .unwrap_or_else(|_| "/usr/share/fonts/TTF/Segoe-UI-Variable-Static-Display.ttf".into());
    if !std::path::Path::new(&font).exists() {
        eprintln!("no test font; skipping");
        return;
    }
    let dump = unsafe { dump_glyph(&lib, &font, 'H', 16.0, 5) };
    let dump = dump.expect("glyph run analysis");
    assert!(dump.bounds.right > dump.bounds.left);
    assert!(dump.bounds.bottom > dump.bounds.top);
    assert_eq!(dump.channels, 3);
    assert!(dump.pixels.iter().any(|&v| v > 0));
}

/// One oracle comparison: rendering mode, grid-fit mode, antialias mode, and
/// the largest mean absolute difference per channel byte we accept. The
/// limits sit just above what the implementation reaches, so they catch
/// regressions; tighten them as parity improves.
struct Case {
    font: &'static str,
    mode: i32,
    grid: i32,
    antialias: i32,
    /// Baseline origin; the reference snaps it to the sample grid.
    origin: (f32, f32),
    limit: f32,
}

const CASES: &[Case] = &[
    // Natural symmetric ClearType and grayscale, hinted per gasp.
    Case { font: "Segoe-UI-Variable-Static-Text.ttf", mode: 5, grid: 0, antialias: 0, origin: (0.0, 0.0), limit: 0.1 },
    Case { font: "Segoe-UI-Variable-Static-Text.ttf", mode: 5, grid: 0, antialias: 1, origin: (0.0, 0.0), limit: 0.4 },
    Case { font: "Segoe-UI-Variable-Static-Display.ttf", mode: 5, grid: 0, antialias: 0, origin: (0.0, 0.0), limit: 0.1 },
    // Natural (no vertical antialiasing).
    Case { font: "Segoe-UI-Variable-Static-Text.ttf", mode: 4, grid: 0, antialias: 0, origin: (0.0, 0.0), limit: 0.8 },
    Case { font: "Segoe-UI-Variable-Static-Text.ttf", mode: 4, grid: 0, antialias: 1, origin: (0.0, 0.0), limit: 1.0 },
    // Fractional origins.
    Case { font: "Segoe-UI-Variable-Static-Text.ttf", mode: 5, grid: 0, antialias: 0, origin: (0.55, 0.27), limit: 0.1 },
    Case { font: "Segoe-UI-Variable-Static-Text.ttf", mode: 4, grid: 0, antialias: 1, origin: (0.3, 0.61), limit: 1.0 },
    // Legacy hinting (ClearType backward compatibility).
    Case { font: "Arial.TTF", mode: 5, grid: 0, antialias: 0, origin: (0.0, 0.0), limit: 2.0 },
    Case { font: "Arial.TTF", mode: 4, grid: 0, antialias: 1, origin: (0.0, 0.0), limit: 2.9 },
    Case { font: "Times.TTF", mode: 5, grid: 0, antialias: 0, origin: (0.0, 0.0), limit: 5.5 },
    Case { font: "Verdana.TTF", mode: 5, grid: 0, antialias: 0, origin: (0.0, 0.0), limit: 2.5 },
    Case { font: "Georgia.TTF", mode: 5, grid: 0, antialias: 0, origin: (0.0, 0.0), limit: 2.5 },
    Case { font: "cour.ttf", mode: 5, grid: 0, antialias: 0, origin: (0.0, 0.0), limit: 10.5 },
    // Unhinted outlines isolate the scaler and the sample grids.
    Case { font: "Segoe-UI-Variable-Static-Text.ttf", mode: 5, grid: 1, antialias: 0, origin: (0.0, 0.0), limit: 0.2 },
    Case { font: "Segoe-UI-Variable-Static-Text.ttf", mode: 5, grid: 1, antialias: 1, origin: (0.0, 0.0), limit: 0.25 },
    Case { font: "Segoe-UI-Variable-Static-Text.ttf", mode: 4, grid: 1, antialias: 0, origin: (0.0, 0.0), limit: 1.6 },
    Case { font: "Segoe-UI-Variable-Static-Text.ttf", mode: 4, grid: 1, antialias: 1, origin: (0.0, 0.0), limit: 1.6 },
    Case { font: "Arial.TTF", mode: 5, grid: 1, antialias: 0, origin: (0.0, 0.0), limit: 0.4 },
];

#[test]
#[ignore = "needs RUSTWRITE_ORACLE=/path/to/stock/libdwritecore.so"]
fn pixel_oracle_table() {
    let Ok(path) = std::env::var("RUSTWRITE_ORACLE") else {
        return;
    };
    let dir = std::env::var("RUSTWRITE_FONT_DIR").unwrap_or_else(|_| "/usr/share/fonts/TTF".into());
    let cpath = CString::new(path).unwrap();
    let symbol_name = CString::new("DWriteCoreCreateFactory").unwrap();
    let mut failures = Vec::new();
    unsafe {
        let handle = libc::dlopen(cpath.as_ptr(), libc::RTLD_NOW);
        assert!(!handle.is_null(), "could not dlopen oracle");
        let symbol = libc::dlsym(handle, symbol_name.as_ptr());
        assert!(!symbol.is_null(), "oracle has no DWriteCoreCreateFactory");
        let oracle = Library::new(std::mem::transmute::<*mut c_void, Create>(symbol));
        let ours = Library::new(dwritecore::DWriteCoreCreateFactory);
        for case in CASES {
            let font = format!("{dir}/{}", case.font);
            if !std::path::Path::new(&font).exists() {
                eprintln!("{}: missing, skipped", case.font);
                continue;
            }
            let (mut total, mut n) = (0.0f32, 0);
            for ch in "Hamburgefonstiv".chars() {
                for size in [9.0f32, 12.0, 13.333, 16.0, 24.0] {
                    let args = (case.mode, case.grid, case.antialias);
                    let Some(a) = dump_glyph_with(&oracle, &font, ch, size, args.0, args.1, args.2, case.origin) else {
                        continue;
                    };
                    let b = dump_glyph_with(&ours, &font, ch, size, args.0, args.1, args.2, case.origin)
                        .unwrap_or_else(|| panic!("our analysis failed for {ch} {size}"));
                    total += masked_diff(&a, &b);
                    n += 1;
                }
            }
            let mean = total / n.max(1) as f32;
            eprintln!(
                "{:<40} mode {} grid {} aa {}: mean {mean:.2} (limit {})",
                case.font, case.mode, case.grid, case.antialias, case.limit
            );
            if mean > case.limit {
                failures.push(format!("{} mode {} grid {} aa {}: {mean:.2}", case.font, case.mode, case.grid, case.antialias));
            }
        }
    }
    assert!(failures.is_empty(), "over the limit: {failures:?}");
}

/// Mean absolute difference over the union of both masks' bounds.
fn masked_diff(a: &Dump, b: &Dump) -> f32 {
    let u = Rect {
        left: a.bounds.left.min(b.bounds.left),
        top: a.bounds.top.min(b.bounds.top),
        right: a.bounds.right.max(b.bounds.right),
        bottom: a.bounds.bottom.max(b.bounds.bottom),
    };
    let c = a.channels;
    let w = (u.right - u.left) as usize;
    let h = (u.bottom - u.top) as usize;
    if w == 0 || h == 0 {
        return 0.0;
    }
    let at = |d: &Dump, x: i32, y: i32, k: usize| -> u8 {
        if x < d.bounds.left || x >= d.bounds.right || y < d.bounds.top || y >= d.bounds.bottom {
            return 0;
        }
        let dw = (d.bounds.right - d.bounds.left) as usize;
        d.pixels[((y - d.bounds.top) as usize * dw + (x - d.bounds.left) as usize) * c + k]
    };
    let mut sum = 0u64;
    for y in u.top..u.bottom {
        for x in u.left..u.right {
            for k in 0..c {
                sum += at(a, x, y, k).abs_diff(at(b, x, y, k)) as u64;
            }
        }
    }
    sum as f32 / (w * h * c) as f32
}

#[test]
#[ignore = "needs RUSTWRITE_ORACLE=/path/to/stock/libdwritecore.so"]
fn pixel_oracle() {
    let Ok(path) = std::env::var("RUSTWRITE_ORACLE") else {
        return;
    };
    let cpath = CString::new(path).unwrap();
    let symbol_name = CString::new("DWriteCoreCreateFactory").unwrap();
    unsafe {
        let handle = libc::dlopen(cpath.as_ptr(), libc::RTLD_NOW);
        assert!(!handle.is_null(), "could not dlopen oracle");
        let symbol = libc::dlsym(handle, symbol_name.as_ptr());
        assert!(!symbol.is_null(), "oracle has no DWriteCoreCreateFactory");
        let create: Create = std::mem::transmute(symbol);
        let oracle = Library::new(create);
        let ours = Library::new(dwritecore::DWriteCoreCreateFactory);
        let font = std::env::var("RUSTWRITE_FONT")
            .unwrap_or_else(|_| "/usr/share/fonts/TTF/Segoe-UI-Variable-Static-Display.ttf".into());
        if !std::path::Path::new(&font).exists() {
            return;
        }
        let mut worst = 0.0f32;
        for ch in "Hamburgefonstiv".chars() {
            for size in [9.0f32, 12.0, 13.333, 16.0, 24.0] {
                let Some(a) = dump_glyph(&oracle, &font, ch, size, 5) else {
                    continue;
                };
                let Some(b) = dump_glyph(&ours, &font, ch, size, 5) else {
                    panic!("our analysis failed for {ch} {size}");
                };
                assert_eq!(a.bounds, b.bounds, "bounds differ for {ch} {size}");
                assert_eq!(a.pixels.len(), b.pixels.len());
                let diff: f32 = a
                    .pixels
                    .iter()
                    .zip(&b.pixels)
                    .map(|(x, y)| (x.abs_diff(*y)) as f32)
                    .sum::<f32>()
                    / a.pixels.len() as f32;
                worst = worst.max(diff);
                assert!(diff < 20.0, "{ch} {size}: mean pixel diff {diff}");
            }
        }
        eprintln!("worst mean pixel diff {worst:.2}");
    }
}
