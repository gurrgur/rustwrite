//! IDWriteGlyphRunAnalysis: rasterizes a glyph run into an alpha texture.

use crate::com::*;
use crate::face::{
    face_from_ptr, DWriteMatrix, DWRITE_RENDERING_MODE_ALIASED,
    DWRITE_RENDERING_MODE_NATURAL_SYMMETRIC,
};
use crate::font::{glyph_outline_hinted, Point};
use crate::guid::*;
use crate::raster::{rasterize_with, Mask, Sampling};
use std::ffi::c_void;
use std::sync::Mutex;

pub const DWRITE_TEXTURE_ALIASED_1X1: i32 = 0;
pub const DWRITE_TEXTURE_CLEARTYPE_3X1: i32 = 1;
pub const DWRITE_TEXT_ANTIALIAS_MODE_CLEARTYPE: i32 = 0;
pub const DWRITE_TEXT_ANTIALIAS_MODE_GRAYSCALE: i32 = 1;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct GlyphRun {
    pub font_face: *mut c_void,
    pub font_em_size: f32,
    pub glyph_count: u32,
    pub glyph_indices: *const u16,
    pub glyph_advances: *const f32,
    pub glyph_offsets: *const f32,
    pub is_sideways: i32,
    pub bidi_level: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Rect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

static ANALYSIS_VT: std::sync::OnceLock<Vec<usize>> = std::sync::OnceLock::new();

fn analysis_vt() -> &'static [usize] {
    ANALYSIS_VT.get_or_init(|| {
        vtable::<6>(|s| {
            s[0] = analysis_qi as usize;
            s[1] = analysis_add_ref as usize;
            s[2] = analysis_release as usize;
            s[3] = analysis_get_bounds as usize;
            s[4] = analysis_create_texture as usize;
            s[5] = analysis_blend_params as usize;
        })
    })
}

#[repr(C)]
pub struct GlyphRunAnalysis {
    pub header: Header,
    pub face: *mut c_void,
    pub run: GlyphRun,
    pub em_size: f32,
    pub pixels_per_dip: f32,
    pub transform: Option<DWriteMatrix>,
    pub rendering_mode: i32,
    pub measuring_mode: i32,
    pub grid_fit_mode: i32,
    pub antialias_mode: i32,
    pub origin_x: f32,
    pub origin_y: f32,
    pub mask: Mutex<Option<Mask>>,
    pub glyph_advances: Vec<f32>,
    pub glyph_offsets: Vec<(f32, f32)>,
    pub glyphs: Vec<u16>,
}

impl Drop for GlyphRunAnalysis {
    fn drop(&mut self) {
        unsafe {
            let vt = *self.face.cast::<*const usize>();
            if !vt.is_null() {
                let release_fn: unsafe extern "system" fn(*mut c_void) -> u32 =
                    std::mem::transmute(*vt.add(2));
                release_fn(self.face);
            }
        }
    }
}

pub fn create(
    run: *const GlyphRun,
    em_size: f32,
    pixels_per_dip: f32,
    transform: *const DWriteMatrix,
    rendering_mode: i32,
    measuring_mode: i32,
    grid_fit_mode: i32,
    antialias_mode: i32,
    origin_x: f32,
    origin_y: f32,
) -> *mut c_void {
    if run.is_null() {
        return std::ptr::null_mut();
    }
    let r = unsafe { *run };
    if r.font_face.is_null() || r.glyph_count == 0 || r.glyph_indices.is_null() {
        return std::ptr::null_mut();
    }
    unsafe {
        let vt = *r.font_face.cast::<*const usize>();
        let add_ref_fn: unsafe extern "system" fn(*mut c_void) -> u32 =
            std::mem::transmute(*vt.add(1));
        add_ref_fn(r.font_face);
    }
    let mut glyphs = vec![0u16; r.glyph_count as usize];
    let mut advances = vec![0f32; r.glyph_count as usize];
    let mut offsets = vec![(0f32, 0f32); r.glyph_count as usize];
    unsafe {
        for i in 0..r.glyph_count as usize {
            glyphs[i] = *r.glyph_indices.add(i);
            if !r.glyph_advances.is_null() {
                advances[i] = *r.glyph_advances.add(i);
            }
            if !r.glyph_offsets.is_null() {
                let p = r.glyph_offsets.add(i * 2);
                offsets[i] = (*p, *p.add(1));
            }
        }
    }
    // Resolve DEFAULT modes the way the factory's recommendation would.
    let face = unsafe { face_from_ptr(r.font_face) };
    let em_px = crate::face::device_em(em_size * pixels_per_dip, 96.0, transform);
    let (rec_mode, rec_grid) = crate::face::recommend_mode(&face.data, em_px, 0, measuring_mode);
    let rendering_mode = if rendering_mode == crate::face::DWRITE_RENDERING_MODE_DEFAULT {
        rec_mode
    } else {
        rendering_mode
    };
    let grid_fit_mode = if grid_fit_mode != crate::face::DWRITE_GRID_FIT_MODE_DEFAULT {
        grid_fit_mode
    } else if matches!(
        rendering_mode,
        crate::face::DWRITE_RENDERING_MODE_GDI_CLASSIC | crate::face::DWRITE_RENDERING_MODE_GDI_NATURAL
    ) {
        crate::face::DWRITE_GRID_FIT_MODE_ENABLED
    } else {
        rec_grid
    };
    let analysis = GlyphRunAnalysis {
        header: Header::new(analysis_vt()),
        face: r.font_face,
        run: r,
        em_size,
        pixels_per_dip,
        transform: if transform.is_null() {
            None
        } else {
            Some(unsafe { *transform })
        },
        rendering_mode,
        measuring_mode,
        grid_fit_mode,
        antialias_mode,
        origin_x,
        origin_y,
        mask: Mutex::new(None),
        glyph_advances: advances,
        glyph_offsets: offsets,
        glyphs,
    };
    Box::into_raw(Box::new(analysis)).cast()
}

unsafe fn analysis_ptr(this: *mut c_void) -> *mut GlyphRunAnalysis {
    this.cast()
}

impl GlyphRunAnalysis {
    fn mask(&self) -> Mask {
        let mut slot = self.mask.lock().unwrap();
        if let Some(mask) = slot.as_ref() {
            return mask.clone();
        }
        let face = unsafe { face_from_ptr(self.face) };
        let metrics = face.data.metrics();
        let upem = metrics.design_units_per_em.max(1) as f32;
        let scale = self.em_size * self.pixels_per_dip / upem;
        let clear_type = self.antialias_mode != DWRITE_TEXT_ANTIALIAS_MODE_GRAYSCALE;
        let aliased = self.rendering_mode == DWRITE_RENDERING_MODE_ALIASED;
        let sampling = Sampling::for_mode(
            aliased,
            clear_type,
            self.rendering_mode == DWRITE_RENDERING_MODE_NATURAL_SYMMETRIC,
        );
        // The reference moves each glyph by whole samples: its origin snaps
        // to the sample grid, ties going right and down.
        let snap = |v: f32, n: usize| -> f32 {
            if self.transform.is_some() {
                v
            } else {
                (v * n as f32 + 0.5).floor() / n as f32
            }
        };
        let mut contours = Vec::new();
        let mut pen = 0.0f32;
        for i in 0..self.glyphs.len() {
            let (ox, oy) = self.glyph_offsets[i];
            let gx = snap(self.origin_x + pen + ox, sampling.xs);
            let gy = snap(self.origin_y - oy, sampling.ys);
            let hinted = self.grid_fit_mode != crate::face::DWRITE_GRID_FIT_MODE_DISABLED;
            let outline = if hinted {
                self.hinted_glyph(face, self.glyphs[i], scale, gx, gy)
            } else {
                crate::font::glyph_outline(&face.data, self.glyphs[i], scale, gx, gy)
            };
            contours.extend(outline.contours);
            pen += self.glyph_advances[i];
        }
        let mut outline = crate::font::Outline { contours };
        if let Some(m) = self.transform {
            // DWrite applies the transform after the em scale, around the run
            // origin. Our points already carry the origin, so translate to it
            // before the linear part and then back.
            for contour in &mut outline.contours {
                for p in contour {
                    let x = p.x - self.origin_x;
                    let y = p.y - self.origin_y;
                    p.x = self.origin_x + x * m.m11 + y * m.m21 + m.dx;
                    p.y = self.origin_y + x * m.m12 + y * m.m22 + m.dy;
                }
            }
        }
        let sampling = Sampling { widen: crate::font::widened_by_reference(&face.data), ..sampling };
        let mask = rasterize_with(&outline, sampling);
        *slot = Some(mask.clone());
        mask
    }
}

impl GlyphRunAnalysis {
    /// Grid-fitted glyph through our interpreter, falling back to the
    /// unhinted outline when the font cannot be hinted. `RW_HINT=ft` uses
    /// the FreeType backend instead, for comparison.
    fn hinted_glyph(&self, face: &crate::face::FontFace, glyph: u16, scale: f32, x: f32, y: f32) -> crate::font::Outline {
        if std::env::var("RW_HINT").as_deref() == Ok("ft") {
            return glyph_outline_hinted(&face.data, glyph, scale, x, y);
        }
        let data = &face.data;
        let upem = data.metrics().design_units_per_em.max(1);
        let head_flags = data.table(b"head").map_or(0, |h| u16::from_be_bytes([h[16], h[17]]));
        let em_px = scale * upem as f32;
        let size = crate::hint::size_for(em_px, upem, head_flags);
        let clear_type = self.antialias_mode != DWRITE_TEXT_ANTIALIAS_MODE_GRAYSCALE;
        let config = crate::hint::engine_for(self.rendering_mode, clear_type);
        let bold = if data.simulations & crate::font::DWRITE_FONT_SIMULATIONS_BOLD != 0 { em_px / 24.0 } else { 0.0 };
        crate::hint::hinted_outline(data, glyph, size, config, x, y, bold)
            .unwrap_or_else(|| crate::font::glyph_outline(data, glyph, scale, x, y))
    }
}

unsafe extern "system" fn analysis_qi(
    this: *mut c_void,
    iid: *const Guid,
    out: *mut *mut c_void,
) -> HRESULT {
    if iid_is(iid, &IID_IUNKNOWN) || iid_is(iid, &IID_IDWRITE_GLYPH_RUN_ANALYSIS) {
        add_ref(as_header(analysis_ptr(this)));
        set_out(out, this);
        S_OK
    } else {
        E_NOINTERFACE
    }
}

unsafe extern "system" fn analysis_add_ref(this: *mut c_void) -> u32 {
    add_ref(as_header(analysis_ptr(this)))
}

unsafe extern "system" fn analysis_release(this: *mut c_void) -> u32 {
    release(analysis_ptr(this), as_header(analysis_ptr(this)))
}

unsafe extern "system" fn analysis_get_bounds(
    this: *mut c_void,
    _texture_type: i32,
    bounds: *mut Rect,
) -> HRESULT {
    if bounds.is_null() {
        return E_INVALIDARG;
    }
    let mask = (*analysis_ptr(this)).mask();
    *bounds = Rect {
        left: mask.left,
        top: mask.top,
        right: mask.left + mask.width,
        bottom: mask.top + mask.height,
    };
    S_OK
}

unsafe extern "system" fn analysis_create_texture(
    this: *mut c_void,
    texture_type: i32,
    bounds: *const Rect,
    out: *mut u8,
    size: u32,
) -> HRESULT {
    if bounds.is_null() || out.is_null() {
        return E_INVALIDARG;
    }
    let analysis = &*analysis_ptr(this);
    let mask = analysis.mask();
    let r = *bounds;
    let channels = if texture_type == DWRITE_TEXTURE_CLEARTYPE_3X1 && mask.channels == 3 {
        3
    } else {
        1
    };
    let w = (r.right - r.left).max(0) as usize;
    let h = (r.bottom - r.top).max(0) as usize;
    if (size as usize) < w * h * channels {
        return E_INVALIDARG;
    }
    let out = core::slice::from_raw_parts_mut(out, w * h * channels);
    let mut tmp = vec![0u8; w * h * mask.channels as usize];
    if !mask.channel_data([r.left, r.top, r.right, r.bottom], &mut tmp) {
        return E_FAIL;
    }
    if channels == mask.channels as usize {
        out.copy_from_slice(&tmp);
    } else {
        // A 1x1 request against a 3x1 mask takes the green channel, matching
        // the DWrite rule used by FreeType interposers.
        for i in 0..w * h {
            out[i] = tmp[i * mask.channels as usize + if mask.channels == 3 { 1 } else { 0 }];
        }
    }
    S_OK
}

unsafe extern "system" fn analysis_blend_params(
    _this: *mut c_void,
    params: *mut c_void,
    gamma: *mut f32,
    contrast: *mut f32,
    level: *mut f32,
) -> HRESULT {
    if params.is_null() {
        return E_INVALIDARG;
    }
    let vt = *params.cast::<*const usize>();
    let get_gamma: unsafe extern "system" fn(*mut c_void) -> f32 = std::mem::transmute(*vt.add(3));
    let get_contrast: unsafe extern "system" fn(*mut c_void) -> f32 =
        std::mem::transmute(*vt.add(4));
    let get_level: unsafe extern "system" fn(*mut c_void) -> f32 =
        std::mem::transmute(*vt.add(5));
    if !gamma.is_null() {
        *gamma = get_gamma(params);
    }
    if !contrast.is_null() {
        *contrast = get_contrast(params);
    }
    if !level.is_null() {
        *level = get_level(params);
    }
    S_OK
}

// Keep Point referenced for the transform code's readability.
#[allow(dead_code)]
fn _point(_: Point) {}
