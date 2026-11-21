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
        0,
        0,
        0.0,
        0.0,
        &mut analysis,
    ) < 0
    {
        return None;
    }
    let mut bounds = Rect::default();
    let get_bounds: unsafe extern "system" fn(*mut c_void, i32, *mut Rect) -> i32 =
        std::mem::transmute(slot(analysis, 3));
    get_bounds(analysis, 1, &mut bounds);
    let width = (bounds.right - bounds.left).max(0) as usize;
    let height = (bounds.bottom - bounds.top).max(0) as usize;
    let channels = 3;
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
        1,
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
