//! Shared COM plumbing for the oracle tools: open a face through any
//! libdwritecore-compatible factory and dump glyph run analysis masks.
#![allow(dead_code)]

use std::ffi::{c_void, CString};

use dwritecore::PublicGuid as Guid;

pub const IID_FACTORY: Guid = Guid {
    data1: 0xb859ee5a,
    data2: 0xd838,
    data3: 0x4b5b,
    data4: [0xa2, 0xe8, 0x1a, 0xdc, 0x7d, 0x93, 0xdb, 0x48],
};

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Run {
    pub face: *mut c_void,
    pub em: f32,
    pub count: u32,
    pub indices: *const u16,
    pub advances: *const f32,
    pub offsets: *const f32,
    pub sideways: i32,
    pub bidi: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct Rect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

pub type Create = unsafe extern "C" fn(i32, *const Guid, *mut *mut c_void) -> i32;

pub unsafe fn slot(obj: *mut c_void, index: usize) -> usize {
    let vt = *(obj as *const *const usize);
    *vt.add(index)
}

pub struct Dump {
    pub bounds: Rect,
    pub channels: usize,
    pub pixels: Vec<u8>,
}

#[derive(Clone, Copy)]
pub struct Params {
    pub size: f32,
    pub mode: i32,
    pub aa: i32,
    pub grid: i32,
    pub x: f32,
    pub y: f32,
}

pub unsafe fn face_for(create: Create, font: &str) -> (*mut c_void, *mut c_void) {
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

pub unsafe fn glyph_index(face: *mut c_void, ch: char) -> u16 {
    let cp = ch as u32;
    let mut glyph = 0u16;
    let indices: unsafe extern "system" fn(*mut c_void, *const u32, u32, *mut u16) -> i32 =
        std::mem::transmute(slot(face, 11));
    indices(face, &cp, 1, &mut glyph);
    glyph
}

pub unsafe fn dump(factory: *mut c_void, face: *mut c_void, glyph: u16, p: Params) -> Option<Dump> {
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

/// Loads the stock library's factory entry point.
pub unsafe fn oracle(path: &str) -> Create {
    let cpath = CString::new(path).unwrap();
    let handle = libc::dlopen(cpath.as_ptr(), libc::RTLD_NOW);
    assert!(!handle.is_null(), "dlopen oracle");
    std::mem::transmute(libc::dlsym(handle, c"DWriteCoreCreateFactory".as_ptr()))
}
