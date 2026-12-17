//! The parts of FreeType's public ABI the interposer touches. These record
//! layouts have been stable across FreeType 2 releases.

use std::ffi::{c_char, c_int, c_long, c_uint, c_ulong, c_void};

pub type FT_Error = c_int;
pub type FT_Pos = c_long;
pub type FT_Fixed = c_long;
pub type FT_Library = *mut c_void;
pub type FT_Face = *mut FT_FaceRec;
pub type FT_GlyphSlot = *mut FT_GlyphSlotRec;
pub type c_ulong_t = c_ulong;

pub const FT_ERR_UNIMPLEMENTED: FT_Error = 0x07;

pub const FT_LOAD_NO_SCALE: i32 = 1 << 0;
pub const FT_LOAD_RENDER: i32 = 1 << 2;
pub const FT_LOAD_VERTICAL_LAYOUT: i32 = 1 << 4;
pub const FT_LOAD_MONOCHROME: i32 = 1 << 12;

pub const FT_RENDER_MODE_NORMAL: c_int = 0;
pub const FT_RENDER_MODE_LIGHT: c_int = 1;
pub const FT_RENDER_MODE_MONO: i32 = 2;
pub const FT_RENDER_MODE_LCD: c_int = 3;

pub const FT_PIXEL_MODE_GRAY: u8 = 2;
pub const FT_PIXEL_MODE_LCD: u8 = 5;

/// 'outl'
pub const FT_GLYPH_FORMAT_OUTLINE: c_uint = 0x6F75_746C;

pub const FT_OPEN_MEMORY: c_uint = 0x1;
pub const FT_OPEN_PATHNAME: c_uint = 0x4;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct FT_Vector {
    pub x: FT_Pos,
    pub y: FT_Pos,
}

#[repr(C)]
pub struct FT_Matrix {
    pub xx: FT_Fixed,
    pub xy: FT_Fixed,
    pub yx: FT_Fixed,
    pub yy: FT_Fixed,
}

#[repr(C)]
pub struct FT_Generic {
    pub data: *mut c_void,
    pub finalizer: *mut c_void,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct FT_BBox {
    pub x_min: FT_Pos,
    pub y_min: FT_Pos,
    pub x_max: FT_Pos,
    pub y_max: FT_Pos,
}

impl FT_BBox {
    pub fn include(&mut self, other: Self) {
        self.x_min = self.x_min.min(other.x_min);
        self.y_min = self.y_min.min(other.y_min);
        self.x_max = self.x_max.max(other.x_max);
        self.y_max = self.y_max.max(other.y_max);
    }
}

#[repr(C)]
pub struct FT_Bitmap {
    pub rows: c_uint,
    pub width: c_uint,
    pub pitch: c_int,
    pub buffer: *mut u8,
    pub num_grays: u16,
    pub pixel_mode: u8,
    pub palette_mode: u8,
    pub palette: *mut c_void,
}

#[repr(C)]
pub struct FT_Outline {
    pub n_contours: i16,
    pub n_points: i16,
    pub points: *mut FT_Vector,
    pub tags: *mut c_char,
    pub contours: *mut i16,
    pub flags: c_int,
}

#[repr(C)]
pub struct FT_Glyph_Metrics {
    pub width: FT_Pos,
    pub height: FT_Pos,
    pub hori_bearing_x: FT_Pos,
    pub hori_bearing_y: FT_Pos,
    pub hori_advance: FT_Pos,
    pub vert_bearing_x: FT_Pos,
    pub vert_bearing_y: FT_Pos,
    pub vert_advance: FT_Pos,
}

#[repr(C)]
pub struct FT_GlyphSlotRec {
    pub library: FT_Library,
    pub face: FT_Face,
    pub next: FT_GlyphSlot,
    pub glyph_index: c_uint,
    pub generic: FT_Generic,
    pub metrics: FT_Glyph_Metrics,
    pub linear_hori_advance: FT_Fixed,
    pub linear_vert_advance: FT_Fixed,
    pub advance: FT_Vector,
    pub format: c_uint,
    pub bitmap: FT_Bitmap,
    pub bitmap_left: c_int,
    pub bitmap_top: c_int,
    pub outline: FT_Outline,
    // Remaining fields are not touched.
}

#[repr(C)]
pub struct FT_Size_Metrics {
    pub x_ppem: u16,
    pub y_ppem: u16,
    pub x_scale: FT_Fixed,
    pub y_scale: FT_Fixed,
    pub ascender: FT_Pos,
    pub descender: FT_Pos,
    pub height: FT_Pos,
    pub max_advance: FT_Pos,
}

#[repr(C)]
pub struct FT_SizeRec {
    pub face: FT_Face,
    pub generic: FT_Generic,
    pub metrics: FT_Size_Metrics,
    pub internal: *mut c_void,
}

#[repr(C)]
pub struct FT_FaceRec {
    pub num_faces: c_long,
    pub face_index: c_long,
    pub face_flags: c_long,
    pub style_flags: c_long,
    pub num_glyphs: c_long,
    pub family_name: *mut c_char,
    pub style_name: *mut c_char,
    pub num_fixed_sizes: c_int,
    pub available_sizes: *mut c_void,
    pub num_charmaps: c_int,
    pub charmaps: *mut c_void,
    pub generic: FT_Generic,
    pub bbox: FT_BBox,
    pub units_per_EM: u16,
    pub ascender: i16,
    pub descender: i16,
    pub height: i16,
    pub max_advance_width: i16,
    pub max_advance_height: i16,
    pub underline_position: i16,
    pub underline_thickness: i16,
    pub glyph: FT_GlyphSlot,
    pub size: *mut FT_SizeRec,
    pub charmap: *mut c_void,
    // Remaining fields are not touched.
}

/// FT_LibraryRec starts with its memory manager.
#[repr(C)]
pub struct FT_MemoryRec {
    pub user: *mut c_void,
    pub alloc: unsafe extern "C" fn(*mut FT_MemoryRec, c_long) -> *mut c_void,
    pub free: unsafe extern "C" fn(*mut FT_MemoryRec, *mut c_void),
    pub realloc: unsafe extern "C" fn(*mut FT_MemoryRec, c_long, c_long, *mut c_void) -> *mut c_void,
}

#[repr(C)]
pub struct FT_Open_Args {
    pub flags: c_uint,
    pub memory_base: *const u8,
    pub memory_size: c_long,
    pub pathname: *mut c_char,
    pub stream: *mut c_void,
    pub driver: *mut c_void,
    pub num_params: c_int,
    pub params: *mut c_void,
}
