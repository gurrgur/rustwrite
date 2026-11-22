//! Compare GetRecommendedRenderingMode answers against the stock library.
//!
//! ```sh
//! cargo run --release --example oracle_modes -- [--oracle lib.so] font.ttf...
//! ```

use std::ffi::{c_void, CString};

use dwritecore::PublicGuid as Guid;

const IID_FACTORY: Guid = Guid {
    data1: 0xb859ee5a,
    data2: 0xd838,
    data3: 0x4b5b,
    data4: [0xa2, 0xe8, 0x1a, 0xdc, 0x7d, 0x93, 0xdb, 0x48],
};
// IDWriteFontFace3
const IID_FACE3: Guid = Guid {
    data1: 0xd37d7598,
    data2: 0x09be,
    data3: 0x4222,
    data4: [0xa2, 0x36, 0x20, 0x81, 0x34, 0x1c, 0xc1, 0xf2],
};


type Create = unsafe extern "C" fn(i32, *const Guid, *mut *mut c_void) -> i32;

unsafe fn slot(obj: *mut c_void, index: usize) -> usize {
    let vt = *(obj as *const *const usize);
    *vt.add(index)
}

unsafe fn face_for(create: Create, font: &str) -> Option<(*mut c_void, *mut c_void)> {
    let mut params: *mut c_void = std::ptr::null_mut();
    let mut factory: *mut c_void = std::ptr::null_mut();
    if create(0, &IID_FACTORY, &mut factory) != 0 {
        return None;
    }
    let path: Vec<u16> = font.encode_utf16().chain(Some(0)).collect();
    let mut file: *mut c_void = std::ptr::null_mut();
    let create_file: unsafe extern "system" fn(*mut c_void, *const u16, *const u64, *mut *mut c_void) -> i32 =
        std::mem::transmute(slot(factory, 7));
    if create_file(factory, path.as_ptr(), std::ptr::null(), &mut file) < 0 {
        return None;
    }
    let (mut a, mut b, mut c, mut d) = (0i32, 0i32, 0i32, 0u32);
    let analyze: unsafe extern "system" fn(*mut c_void, *mut i32, *mut i32, *mut i32, *mut u32) -> i32 =
        std::mem::transmute(slot(file, 5));
    analyze(file, &mut a, &mut b, &mut c, &mut d);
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
    if create_face(factory, c, 1, &file, 0, 0, &mut face) < 0 {
        return None;
    }
    if std::env::var_os("PARAMS").is_some() {
        let mut p: *mut c_void = std::ptr::null_mut();
        let cp: unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> i32 = std::mem::transmute(slot(factory, 10));
        cp(factory, &mut p);
        params = p;
    }
    let mut face3: *mut c_void = std::ptr::null_mut();
    let qi: unsafe extern "system" fn(*mut c_void, *const Guid, *mut *mut c_void) -> i32 =
        std::mem::transmute(slot(face, 0));
    if qi(face, &IID_FACE3, &mut face3) < 0 {
        return None;
    }
    Some((params, face3))
}

/// (mode0, mode1, mode2+grid, mode3+grid) for one size.
unsafe fn modes(params: *mut c_void, face: *mut c_void, size: f32, measuring: i32) -> [i32; 6] {
    let mut out = [-1i32; 6];
    let f0: unsafe extern "system" fn(*mut c_void, f32, f32, i32, *mut c_void, *mut i32) -> i32 =
        std::mem::transmute(slot(face, 15));
    let hr0 = f0(face, size, 1.0, measuring, params, &mut out[0]);
    if std::env::var_os("HR").is_some() {
        println!("slot15 hr {hr0:#x}");
    }
    let f1: unsafe extern "system" fn(*mut c_void, f32, f32, f32, *const c_void, i32, i32, i32, *mut i32) -> i32 =
        std::mem::transmute(slot(face, 27));
    let ot: i32 = std::env::var("OT").ok().map_or(0, |v| v.parse().unwrap());
    f1(face, size, 96.0, 96.0, std::ptr::null(), 0, ot, measuring, &mut out[1]);
    let f2: unsafe extern "system" fn(
        *mut c_void,
        f32,
        f32,
        f32,
        *const c_void,
        i32,
        i32,
        i32,
        *mut c_void,
        *mut i32,
        *mut i32,
    ) -> i32 = std::mem::transmute(slot(face, 34));
    f2(face, size, 96.0, 96.0, std::ptr::null(), 0, 0, measuring, std::ptr::null_mut(), &mut out[2], &mut out[3]);
    let f3: unsafe extern "system" fn(
        *mut c_void,
        f32,
        f32,
        f32,
        *const c_void,
        i32,
        i32,
        i32,
        *mut c_void,
        *mut i32,
        *mut i32,
    ) -> i32 = std::mem::transmute(slot(face, 44));
    f3(face, size, 96.0, 96.0, std::ptr::null(), 0, 0, measuring, std::ptr::null_mut(), &mut out[4], &mut out[5]);
    out
}

fn main() {
    let mut oracle = "/usr/lib/wintype/libdwritecore.so".to_string();
    let mut fonts = Vec::new();
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        if a == "--oracle" {
            oracle = args.next().unwrap();
        } else {
            fonts.push(a);
        }
    }
    unsafe {
        let cpath = CString::new(oracle).unwrap();
        let handle = libc::dlopen(cpath.as_ptr(), libc::RTLD_NOW);
        assert!(!handle.is_null());
        let theirs: Create = std::mem::transmute(libc::dlsym(handle, c"DWriteCoreCreateFactory".as_ptr()));
        let custom: Option<Vec<f32>> = std::env::var("SIZES").ok().map(|v| v.split(',').map(|x| x.parse().unwrap()).collect());
        let default_sizes = [4.0f32, 6.0, 7.0, 8.0, 9.0, 10.0, 11.0, 12.0, 13.0, 14.0, 15.0, 16.0, 17.0, 18.0, 20.0, 24.0, 32.0, 48.0, 50.0, 51.0, 64.0, 100.0, 200.0, 255.0, 256.0, 300.0];
        let sizes: Vec<f32> = custom.unwrap_or(default_sizes.to_vec());
        let mut mismatches = 0;
        for font in &fonts {
            let (Some((pa, a)), Some((pb, b))) = (face_for(theirs, font), face_for(dwritecore::DWriteCoreCreateFactory, font)) else {
                println!("{font}: could not open");
                continue;
            };
            println!("{font}");
            for measuring in 0..3 {
                for &s in &sizes {
                    let ta = modes(pa, a, s, measuring);
                    let tb = modes(pb, b, s, measuring);
                    let mark = if ta != tb {
                        mismatches += 1;
                        "  <-- ours"
                    } else {
                        ""
                    };
                    if !mark.is_empty() || std::env::var_os("ALL").is_some() {
                        println!("  meas {measuring} size {s:>5}: {ta:?}{mark} {}", if mark.is_empty() { String::new() } else { format!("{tb:?}") });
                    }
                }
            }
        }
        println!("{mismatches} mismatches");
    }
}
