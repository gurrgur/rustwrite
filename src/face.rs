//! IDWriteFontFace and friends.

use crate::com::*;
use crate::font::*;
use crate::guid::*;
use std::ffi::c_void;
use std::sync::Arc;

pub const DWRITE_MEASURING_MODE_NATURAL: i32 = 0;
pub const DWRITE_MEASURING_MODE_GDI_CLASSIC: i32 = 1;
pub const DWRITE_MEASURING_MODE_GDI_NATURAL: i32 = 2;

pub const DWRITE_RENDERING_MODE_DEFAULT: i32 = 0;
pub const DWRITE_RENDERING_MODE_ALIASED: i32 = 1;
pub const DWRITE_RENDERING_MODE_GDI_CLASSIC: i32 = 2;
pub const DWRITE_RENDERING_MODE_GDI_NATURAL: i32 = 3;
pub const DWRITE_RENDERING_MODE_NATURAL: i32 = 4;
pub const DWRITE_RENDERING_MODE_NATURAL_SYMMETRIC: i32 = 5;
pub const DWRITE_RENDERING_MODE_OUTLINE: i32 = 6;

pub const DWRITE_GRID_FIT_MODE_DEFAULT: i32 = 0;
pub const DWRITE_GRID_FIT_MODE_DISABLED: i32 = 1;
pub const DWRITE_GRID_FIT_MODE_ENABLED: i32 = 2;

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct DWriteFontMetrics {
    pub design_units_per_em: u16,
    pub ascent: u16,
    pub descent: u16,
    pub line_gap: u16,
    pub cap_height: u16,
    pub x_height: u16,
    pub underline_position: i16,
    pub underline_thickness: u16,
    pub strikethrough_position: i16,
    pub strikethrough_thickness: u16,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct DWriteGlyphMetrics {
    pub left_side_bearing: i32,
    pub advance_width: u32,
    pub right_side_bearing: i32,
    pub top_side_bearing: i32,
    pub advance_height: u32,
    pub bottom_side_bearing: i32,
    pub vertical_origin_y: i32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct DWriteMatrix {
    pub m11: f32,
    pub m12: f32,
    pub m21: f32,
    pub m22: f32,
    pub dx: f32,
    pub dy: f32,
}

pub const FACE_VTABLE_LEN: usize = 58;
pub static FACE_VT: std::sync::OnceLock<Vec<usize>> = std::sync::OnceLock::new();

pub fn face_vt() -> &'static [usize] {
    FACE_VT.get_or_init(|| {
        vtable::<58>(|s| {
            s[0] = face_qi as usize;
            s[1] = face_add_ref as usize;
            s[2] = face_release as usize;
            s[3] = face_get_type as usize;
            s[4] = face_get_files as usize;
            s[5] = face_get_index as usize;
            s[6] = face_get_simulations as usize;
            s[7] = face_is_symbol_font as usize;
            s[8] = face_get_metrics as usize;
            s[9] = face_get_glyph_count as usize;
            s[10] = face_get_design_glyph_metrics as usize;
            s[11] = face_get_glyph_indices as usize;
            s[12] = face_try_get_font_table as usize;
            s[13] = face_release_font_table as usize;
            s[14] = face_get_glyph_run_outline as usize;
            s[15] = face_get_recommended_rendering_mode as usize;
            s[16] = face_get_gdi_compatible_metrics as usize;
            s[17] = face_get_gdi_compatible_glyph_metrics as usize;
            s[18] = face_get_metrics1 as usize;
            s[19] = face_get_gdi_compatible_metrics as usize;
            s[20] = face_get_caret_metrics as usize;
            s[21] = face_get_unicode_ranges as usize;
            s[22] = face_is_monospaced as usize;
            s[23] = face_get_design_glyph_advances as usize;
            s[24] = face_get_gdi_compatible_glyph_advances as usize;
            s[25] = face_get_kerning as usize;
            s[26] = face_has_kerning as usize;
            s[27] = face_get_recommended_rendering_mode1 as usize;
            s[28] = face_get_vertical_glyph_variants as usize;
            s[29] = face_has_vertical_variants as usize;
            s[30] = face_is_color_font as usize;
            s[31] = face_get_color_palette_count as usize;
            s[32] = face_get_palette_entry_count as usize;
            s[33] = face_get_palette_entries as usize;
            s[34] = face_get_recommended_rendering_mode2 as usize;
            s[35] = face_get_font_face_reference as usize;
            s[36] = face_get_panose as usize;
            s[37] = face_get_weight as usize;
            s[38] = face_get_stretch as usize;
            s[39] = face_get_style as usize;
            s[40] = face_get_family_names as usize;
            s[41] = face_get_face_names as usize;
            s[42] = face_get_informational_strings as usize;
            s[43] = face_has_character as usize;
            s[44] = face_get_recommended_rendering_mode2 as usize;
            s[45] = face_is_character_local as usize;
            s[46] = face_is_glyph_local as usize;
            s[47] = face_are_characters_local as usize;
            s[48] = face_are_glyphs_local as usize;
            s[49] = face_get_glyph_image_formats as usize;
            s[50] = face_get_glyph_image_formats as usize;
            s[51] = face_get_glyph_image_data as usize;
            s[52] = face_release_glyph_image_data as usize;
            s[53] = face_get_axis_value_count as usize;
            s[54] = face_get_axis_values as usize;
            s[55] = face_has_variations as usize;
            s[56] = face_get_font_resource as usize;
            s[57] = face_equals as usize;
        })
    })
}

#[repr(C)]
pub struct FontFace {
    pub header: Header,
    pub data: FontData,
    pub files: Vec<*mut c_void>,
    pub axis_values: Vec<(u32, f32)>,
}

impl Drop for FontFace {
    fn drop(&mut self) {
        for file in &self.files {
            unsafe {
                let vt = *(*file).cast::<*const usize>();
                if !vt.is_null() {
                    let release_fn: unsafe extern "system" fn(*mut c_void) -> u32 =
                        std::mem::transmute(*vt.add(2));
                    release_fn(*file);
                }
            }
        }
    }
}

pub fn create_face(data: FontData, files: Vec<*mut c_void>) -> *mut c_void {
    Box::into_raw(Box::new(FontFace {
        header: Header::new(face_vt()),
        data,
        files,
        axis_values: Vec::new(),
    }))
    .cast()
}

pub unsafe fn face_ptr(this: *mut c_void) -> *mut FontFace {
    this.cast()
}

pub unsafe fn face_from_ptr(this: *mut c_void) -> &'static FontFace {
    &*face_ptr(this)
}

fn metrics_to_dwrite(m: &Metrics) -> DWriteFontMetrics {
    DWriteFontMetrics {
        design_units_per_em: m.design_units_per_em,
        ascent: m.ascent,
        descent: m.descent,
        line_gap: m.line_gap,
        cap_height: m.cap_height,
        x_height: m.x_height,
        underline_position: m.underline_position,
        underline_thickness: m.underline_thickness,
        strikethrough_position: m.strikethrough_position,
        strikethrough_thickness: m.strikethrough_thickness,
    }
}

unsafe extern "system" fn face_qi(
    this: *mut c_void,
    iid: *const Guid,
    out: *mut *mut c_void,
) -> HRESULT {
    let ids = [
        IID_IUNKNOWN,
        IID_IDWRITE_FONT_FACE,
        IID_IDWRITE_FONT_FACE1,
        IID_IDWRITE_FONT_FACE2,
        IID_IDWRITE_FONT_FACE3,
        IID_IDWRITE_FONT_FACE4,
        IID_IDWRITE_FONT_FACE5,
    ];
    if ids.iter().any(|g| iid_is(iid, g)) {
        add_ref(as_header(face_ptr(this)));
        set_out(out, this);
        S_OK
    } else {
        E_NOINTERFACE
    }
}

unsafe extern "system" fn face_add_ref(this: *mut c_void) -> u32 {
    add_ref(as_header(face_ptr(this)))
}

unsafe extern "system" fn face_release(this: *mut c_void) -> u32 {
    release(face_ptr(this), as_header(face_ptr(this)))
}

unsafe extern "system" fn face_get_type(this: *mut c_void) -> i32 {
    (*face_ptr(this)).data.face_type()
}

unsafe extern "system" fn face_get_files(
    this: *mut c_void,
    count: *mut u32,
    files: *mut *mut c_void,
) -> HRESULT {
    let face = &*face_ptr(this);
    if !count.is_null() {
        *count = face.files.len() as u32;
    }
    if !files.is_null() {
        for (i, file) in face.files.iter().enumerate() {
            let vt = *(*file).cast::<*const usize>();
            let add: unsafe extern "system" fn(*mut c_void) -> u32 =
                std::mem::transmute(*vt.add(1));
            add(*file);
            *files.add(i) = *file;
        }
    }
    S_OK
}

unsafe extern "system" fn face_get_index(this: *mut c_void) -> u32 {
    (*face_ptr(this)).data.index
}

unsafe extern "system" fn face_get_simulations(this: *mut c_void) -> u32 {
    (*face_ptr(this)).data.simulations
}

unsafe extern "system" fn face_is_symbol_font(this: *mut c_void) -> i32 {
    let face = &*face_ptr(this);
    let _ = face;
    0
}

unsafe extern "system" fn face_get_metrics(this: *mut c_void, out: *mut DWriteFontMetrics) {
    if !out.is_null() {
        *out = metrics_to_dwrite(&(*face_ptr(this)).data.metrics());
    }
}

unsafe extern "system" fn face_get_metrics1(this: *mut c_void, out: *mut DWriteFontMetrics) {
    face_get_metrics(this, out);
}

unsafe extern "system" fn face_get_glyph_count(this: *mut c_void) -> u16 {
    (*face_ptr(this)).data.glyph_count()
}

unsafe extern "system" fn face_get_design_glyph_metrics(
    this: *mut c_void,
    glyphs: *const u16,
    count: u32,
    out: *mut DWriteGlyphMetrics,
    _sideways: i32,
) -> HRESULT {
    if glyphs.is_null() || out.is_null() {
        return E_INVALIDARG;
    }
    let face = &*face_ptr(this);
    for i in 0..count as usize {
        let m = face.data.glyph_metrics(*glyphs.add(i));
        *out.add(i) = DWriteGlyphMetrics {
            left_side_bearing: m.left_side_bearing,
            advance_width: m.advance_width,
            right_side_bearing: m.right_side_bearing,
            top_side_bearing: m.top_side_bearing,
            advance_height: m.advance_height,
            bottom_side_bearing: m.bottom_side_bearing,
            vertical_origin_y: m.vertical_origin_y,
        };
    }
    S_OK
}

unsafe extern "system" fn face_get_glyph_indices(
    this: *mut c_void,
    codepoints: *const u32,
    count: u32,
    out: *mut u16,
) -> HRESULT {
    if codepoints.is_null() || out.is_null() {
        return E_INVALIDARG;
    }
    let face = &*face_ptr(this);
    for i in 0..count as usize {
        let cp = *codepoints.add(i);
        *out.add(i) = char::from_u32(cp)
            .map(|c| face.data.glyph_index(c))
            .unwrap_or(0);
    }
    S_OK
}

unsafe extern "system" fn face_try_get_font_table(
    this: *mut c_void,
    tag: u32,
    table: *mut *const c_void,
    size: *mut u32,
    context: *mut *mut c_void,
    exists: *mut i32,
) -> HRESULT {
    let face = &*face_ptr(this);
    let bytes = tag.to_be_bytes();
    let found = face.data.table(&bytes);
    if !exists.is_null() {
        *exists = found.is_some() as i32;
    }
    if let Some(data) = found {
        if !table.is_null() {
            *table = data.as_ptr().cast();
        }
        if !size.is_null() {
            *size = data.len() as u32;
        }
        if !context.is_null() {
            *context = std::ptr::null_mut();
        }
    } else {
        if !table.is_null() {
            *table = std::ptr::null();
        }
        if !size.is_null() {
            *size = 0;
        }
    }
    S_OK
}

unsafe extern "system" fn face_release_font_table(
    _this: *mut c_void,
    _context: *mut c_void,
) {
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Point2F {
    pub x: f32,
    pub y: f32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct BezierSegment {
    pub point1: Point2F,
    pub point2: Point2F,
    pub point3: Point2F,
}

unsafe extern "system" fn face_get_glyph_run_outline(
    this: *mut c_void,
    em_size: f32,
    glyphs: *const u16,
    advances: *const f32,
    offsets: *const c_void, // DWRITE_GLYPH_OFFSET
    count: u32,
    _sideways: i32,
    _is_right_to_left: i32,
    sink: *mut c_void,
) -> HRESULT {
    if sink.is_null() || glyphs.is_null() || count == 0 {
        return E_INVALIDARG;
    }
    let face = &*face_ptr(this);
    let upem = face.data.metrics().design_units_per_em.max(1) as f32;
    let scale = em_size / upem;
    let vt = *(sink.cast::<*const usize>());
    let set_fill: unsafe extern "system" fn(*mut c_void, i32) =
        std::mem::transmute(*vt.add(3));
    let set_flags: unsafe extern "system" fn(*mut c_void, i32) =
        std::mem::transmute(*vt.add(4));
    let begin: unsafe extern "system" fn(*mut c_void, Point2F, i32) =
        std::mem::transmute(*vt.add(5));
    let add_lines: unsafe extern "system" fn(*mut c_void, *const Point2F, u32) =
        std::mem::transmute(*vt.add(6));
    let add_beziers: unsafe extern "system" fn(*mut c_void, *const BezierSegment, u32) =
        std::mem::transmute(*vt.add(7));
    let end: unsafe extern "system" fn(*mut c_void, i32) = std::mem::transmute(*vt.add(8));
    set_fill(sink, 1);
    set_flags(sink, 0);
    let mut pen = 0.0f32;
    for i in 0..count as usize {
        let advance = if advances.is_null() { 0.0 } else { *advances.add(i) };
        let (off_x, off_y) = if offsets.is_null() {
            (0.0f32, 0.0f32)
        } else {
            let p = offsets.cast::<f32>().add(i * 2);
            (*p, *p.add(1))
        };
        let outline = glyph_outline(
            &face.data,
            *glyphs.add(i),
            scale,
            pen + off_x,
            -off_y,
        );
        for contour in outline.contours {
            begin(
                sink,
                Point2F {
                    x: contour[0].x,
                    y: contour[0].y,
                },
                0,
            );
            let pts: Vec<Point2F> = contour[1..]
                .iter()
                .map(|p| Point2F { x: p.x, y: p.y })
                .collect();
            if !pts.is_empty() {
                add_lines(sink, pts.as_ptr(), pts.len() as u32);
            }
            end(sink, 1);
        }
        pen += advance;
    }
    let close: unsafe extern "system" fn(*mut c_void) -> HRESULT =
        std::mem::transmute(*vt.add(9));
    close(sink);
    S_OK
}

const DWRITE_OUTLINE_THRESHOLD_ALIASED: i32 = 1;

/// Rendering and grid-fit mode the reference picks for a run, as observed
/// across fonts and sizes:
///
/// - From 100 pixels per em up, glyphs are drawn as outlines.
/// - GDI measuring modes always map to their GDI rendering mode and fit to
///   the grid.
/// - Natural measuring reads the gasp range at the rounded ppem. A version 1
///   table decides with its symmetric bits; older tables (and fonts without
///   one) always grid-fit and smooth symmetrically from 21 ppem.
pub fn recommend_mode(
    data: &crate::font::FontData,
    em_px: f32,
    outline_threshold: i32,
    measuring: i32,
) -> (i32, i32) {
    let ppem = (em_px + 0.5).floor().max(0.0) as u32;
    let gasp = data.gasp(ppem);
    let grid = match gasp {
        Some((v, flags)) if v >= 1 => {
            if flags & crate::font::GASP_SYMMETRIC_GRIDFIT != 0 {
                DWRITE_GRID_FIT_MODE_ENABLED
            } else {
                DWRITE_GRID_FIT_MODE_DISABLED
            }
        }
        _ => DWRITE_GRID_FIT_MODE_ENABLED,
    };
    let outline_at = if outline_threshold == DWRITE_OUTLINE_THRESHOLD_ALIASED {
        350.0
    } else {
        100.0
    };
    if em_px >= outline_at {
        return (DWRITE_RENDERING_MODE_OUTLINE, grid);
    }
    match measuring {
        DWRITE_MEASURING_MODE_GDI_CLASSIC => {
            return (DWRITE_RENDERING_MODE_GDI_CLASSIC, DWRITE_GRID_FIT_MODE_ENABLED)
        }
        DWRITE_MEASURING_MODE_GDI_NATURAL => {
            return (DWRITE_RENDERING_MODE_GDI_NATURAL, DWRITE_GRID_FIT_MODE_ENABLED)
        }
        _ => {}
    }
    let symmetric = match gasp {
        Some((v, flags)) if v >= 1 => flags & crate::font::GASP_SYMMETRIC_SMOOTHING != 0,
        _ => ppem > 20,
    };
    let mode = if symmetric {
        DWRITE_RENDERING_MODE_NATURAL_SYMMETRIC
    } else {
        DWRITE_RENDERING_MODE_NATURAL
    };
    (mode, grid)
}

/// Pixels per em after DPI and the transform's uniform scale.
pub fn device_em(em_size: f32, dpi_y: f32, transform: *const DWriteMatrix) -> f32 {
    let mut em = em_size * dpi_y / 96.0;
    if !transform.is_null() {
        let m = unsafe { *transform };
        em *= (m.m11 * m.m22 - m.m12 * m.m21).abs().sqrt();
    }
    em
}

/// A rendering mode forced by the rendering params, if any.
unsafe fn params_mode(params: *mut c_void) -> Option<i32> {
    if params.is_null() {
        return None;
    }
    let vt = *params.cast::<*const usize>();
    let get: unsafe extern "system" fn(*mut c_void) -> i32 = std::mem::transmute(*vt.add(7));
    match get(params) {
        DWRITE_RENDERING_MODE_DEFAULT => None,
        m => Some(m),
    }
}

/// IDWriteFontFace::GetRecommendedRenderingMode. Unlike the later versions it
/// insists on rendering params.
unsafe extern "system" fn face_get_recommended_rendering_mode(
    this: *mut c_void,
    em_size: f32,
    pixels_per_dip: f32,
    measuring_mode: i32,
    params: *mut c_void,
    mode: *mut i32,
) -> HRESULT {
    if mode.is_null() {
        return E_INVALIDARG;
    }
    if params.is_null() {
        *mode = DWRITE_RENDERING_MODE_DEFAULT;
        return E_INVALIDARG;
    }
    let face = &*face_ptr(this);
    *mode = params_mode(params).unwrap_or_else(|| {
        recommend_mode(&face.data, em_size * pixels_per_dip, 0, measuring_mode).0
    });
    S_OK
}

/// IDWriteFontFace1::GetRecommendedRenderingMode.
unsafe extern "system" fn face_get_recommended_rendering_mode1(
    this: *mut c_void,
    em_size: f32,
    _dpi_x: f32,
    dpi_y: f32,
    transform: *const DWriteMatrix,
    _is_sideways: i32,
    outline_threshold: i32,
    measuring_mode: i32,
    mode: *mut i32,
) -> HRESULT {
    if mode.is_null() {
        return E_INVALIDARG;
    }
    let face = &*face_ptr(this);
    let em = device_em(em_size, dpi_y, transform);
    *mode = recommend_mode(&face.data, em, outline_threshold, measuring_mode).0;
    S_OK
}

/// IDWriteFontFace2 and IDWriteFontFace3::GetRecommendedRenderingMode. The
/// two differ only in the rendering-mode enum, whose shared values agree.
unsafe extern "system" fn face_get_recommended_rendering_mode2(
    this: *mut c_void,
    em_size: f32,
    _dpi_x: f32,
    dpi_y: f32,
    transform: *const DWriteMatrix,
    _is_sideways: i32,
    outline_threshold: i32,
    measuring_mode: i32,
    params: *mut c_void,
    mode: *mut i32,
    grid_fit: *mut i32,
) -> HRESULT {
    if mode.is_null() || grid_fit.is_null() {
        return E_INVALIDARG;
    }
    let face = &*face_ptr(this);
    let em = device_em(em_size, dpi_y, transform);
    let (m, g) = recommend_mode(&face.data, em, outline_threshold, measuring_mode);
    *mode = params_mode(params).unwrap_or(m);
    *grid_fit = g;
    S_OK
}

unsafe extern "system" fn face_get_gdi_compatible_metrics(
    this: *mut c_void,
    em_size: f32,
    pixels_per_dip: f32,
    _transform: *const DWriteMatrix,
    out: *mut DWriteFontMetrics,
) -> HRESULT {
    if out.is_null() {
        return E_INVALIDARG;
    }
    let face = &*face_ptr(this);
    let mut m = face.data.metrics();
    if em_size > 0.0 && pixels_per_dip > 0.0 {
        let ppem = em_size * pixels_per_dip;
        let scale = ppem / m.design_units_per_em.max(1) as f32;
        m.ascent = (m.ascent as f32 * scale).round() as u16;
        m.descent = (m.descent as f32 * scale).round() as u16;
        m.line_gap = (m.line_gap as f32 * scale).round() as u16;
        m.design_units_per_em = ppem.round().max(1.0) as u16;
    }
    *out = metrics_to_dwrite(&m);
    S_OK
}

unsafe extern "system" fn face_get_gdi_compatible_glyph_metrics(
    this: *mut c_void,
    _em_size: f32,
    _pixels_per_dip: f32,
    _transform: *const DWriteMatrix,
    _use_gdi_natural: i32,
    glyphs: *const u16,
    count: u32,
    out: *mut DWriteGlyphMetrics,
    sideways: i32,
) -> HRESULT {
    face_get_design_glyph_metrics(this, glyphs, count, out, sideways)
}

unsafe extern "system" fn face_get_caret_metrics(
    this: *mut c_void,
    out: *mut c_void,
) -> HRESULT {
    if out.is_null() {
        return E_INVALIDARG;
    }
    // DWRITE_CARET_METRICS { slopeRise, slopeRun, offset }
    let p = out.cast::<i16>();
    let m = (*face_ptr(this)).data.metrics();
    *p = 1;
    *p.add(1) = 0;
    *p.add(2) = m.underline_position;
    S_OK
}

unsafe extern "system" fn face_get_unicode_ranges(
    _this: *mut c_void,
    _max: u32,
    _ranges: *mut c_void,
    count: *mut u32,
) -> HRESULT {
    if !count.is_null() {
        *count = 0;
    }
    S_OK
}

unsafe extern "system" fn face_is_monospaced(this: *mut c_void) -> i32 {
    let face = &*face_ptr(this);
    let Some(f) = face.data.face() else { return 0 };
    let first = f.glyph_hor_advance(ttf_parser::GlyphId(1)).unwrap_or(0);
    for g in 2..f.number_of_glyphs() {
        if f.glyph_hor_advance(ttf_parser::GlyphId(g)).unwrap_or(0) != first {
            return 0;
        }
    }
    (first != 0) as i32
}

unsafe extern "system" fn face_get_design_glyph_advances(
    this: *mut c_void,
    em_size: f32,
    _pixels_per_dip: f32,
    _transform: *const DWriteMatrix,
    use_gdi_natural: i32,
    _sideways: i32,
    glyphs: *const u16,
    count: u32,
    out: *mut i32,
) -> HRESULT {
    if glyphs.is_null() || out.is_null() {
        return E_INVALIDARG;
    }
    let face = &*face_ptr(this);
    let upem = face.data.metrics().design_units_per_em.max(1) as f32;
    for i in 0..count as usize {
        let adv = face.data.glyph_advance(*glyphs.add(i)) as f32 * em_size / upem;
        *out.add(i) = if use_gdi_natural != 0 {
            adv.round() as i32
        } else {
            adv as i32
        };
    }
    S_OK
}

unsafe extern "system" fn face_get_gdi_compatible_glyph_advances(
    this: *mut c_void,
    em_size: f32,
    pixels_per_dip: f32,
    transform: *const DWriteMatrix,
    use_gdi_natural: i32,
    sideways: i32,
    glyphs: *const u16,
    count: u32,
    out: *mut i32,
) -> HRESULT {
    face_get_design_glyph_advances(
        this,
        em_size,
        pixels_per_dip,
        transform,
        use_gdi_natural,
        sideways,
        glyphs,
        count,
        out,
    )
}

unsafe extern "system" fn face_get_kerning(
    this: *mut c_void,
    _glyphs: *const u16,
    count: u32,
    _adjustments: *mut i32,
) -> HRESULT {
    let _ = this;
    let _ = count;
    E_NOTIMPL
}

unsafe extern "system" fn face_has_kerning(_this: *mut c_void) -> i32 {
    0
}

unsafe extern "system" fn face_get_vertical_glyph_variants(
    this: *mut c_void,
    count: u32,
    glyphs: *const u16,
    out: *mut u16,
) -> HRESULT {
    if glyphs.is_null() || out.is_null() {
        return E_INVALIDARG;
    }
    core::ptr::copy_nonoverlapping(glyphs, out, count as usize);
    S_OK
}

unsafe extern "system" fn face_has_vertical_variants(_this: *mut c_void) -> i32 {
    0
}

unsafe extern "system" fn face_is_color_font(_this: *mut c_void) -> i32 {
    0
}

unsafe extern "system" fn face_get_color_palette_count(_this: *mut c_void) -> u32 {
    0
}

unsafe extern "system" fn face_get_palette_entry_count(
    _this: *mut c_void,
    _palette: u32,
) -> u32 {
    0
}

unsafe extern "system" fn face_get_palette_entries(
    _this: *mut c_void,
    _palette: u32,
    _start: u32,
    _count: u32,
    _entries: *mut u32,
) -> HRESULT {
    E_NOTIMPL
}

unsafe extern "system" fn face_get_font_face_reference(
    _this: *mut c_void,
    out: *mut *mut c_void,
) -> HRESULT {
    if !out.is_null() {
        *out = std::ptr::null_mut();
    }
    E_NOTIMPL
}

unsafe extern "system" fn face_get_panose(_this: *mut c_void, out: *mut c_void) {
    if !out.is_null() {
        core::ptr::write_bytes(out.cast::<u8>(), 0, 10);
    }
}

unsafe extern "system" fn face_get_weight(this: *mut c_void) -> i32 {
    let face = &*face_ptr(this);
    face.data
        .face()
        .map(|f| f.weight().to_number() as i32)
        .unwrap_or(400)
}

unsafe extern "system" fn face_get_stretch(this: *mut c_void) -> i32 {
    let face = &*face_ptr(this);
    face.data
        .face()
        .map(|f| f.width().to_number() as i32)
        .unwrap_or(5)
}

unsafe extern "system" fn face_get_style(this: *mut c_void) -> i32 {
    let face = &*face_ptr(this);
    face.data
        .face()
        .map(|f| f.style() as i32)
        .unwrap_or(0)
}

unsafe extern "system" fn face_get_family_names(
    _this: *mut c_void,
    out: *mut *mut c_void,
) -> HRESULT {
    if !out.is_null() {
        *out = std::ptr::null_mut();
    }
    E_NOTIMPL
}

unsafe extern "system" fn face_get_face_names(
    _this: *mut c_void,
    out: *mut *mut c_void,
) -> HRESULT {
    if !out.is_null() {
        *out = std::ptr::null_mut();
    }
    E_NOTIMPL
}

unsafe extern "system" fn face_get_informational_strings(
    _this: *mut c_void,
    _id: i32,
    out: *mut *mut c_void,
    exists: *mut i32,
) -> HRESULT {
    if !out.is_null() {
        *out = std::ptr::null_mut();
    }
    if !exists.is_null() {
        *exists = 0;
    }
    return S_OK;
}

unsafe extern "system" fn face_has_character(this: *mut c_void, ch: u32) -> i32 {
    char::from_u32(ch)
        .map(|c| (*face_ptr(this)).data.has_character(c) as i32)
        .unwrap_or(0)
}

unsafe extern "system" fn face_is_character_local(
    this: *mut c_void,
    ch: u32,
) -> i32 {
    face_has_character(this, ch)
}

unsafe extern "system" fn face_is_glyph_local(this: *mut c_void, glyph: u16) -> i32 {
    (*face_ptr(this)).data.has_glyph(glyph) as i32
}

unsafe extern "system" fn face_are_characters_local(
    this: *mut c_void,
    chars: *const u32,
    count: u32,
) -> i32 {
    if chars.is_null() {
        return 0;
    }
    for i in 0..count as usize {
        if face_has_character(this, *chars.add(i)) == 0 {
            return 0;
        }
    }
    1
}

unsafe extern "system" fn face_are_glyphs_local(
    this: *mut c_void,
    glyphs: *const u16,
    count: u32,
) -> i32 {
    if glyphs.is_null() {
        return 0;
    }
    for i in 0..count as usize {
        if face_is_glyph_local(this, *glyphs.add(i)) == 0 {
            return 0;
        }
    }
    1
}

unsafe extern "system" fn face_get_glyph_image_formats(
    _this: *mut c_void,
    glyph: u16,
    _ppem: f32,
    _max: u32,
    _formats: *mut u8,
    count: *mut u32,
) -> HRESULT {
    let _ = glyph;
    if !count.is_null() {
        *count = 0;
    }
    S_OK
}

unsafe extern "system" fn face_get_glyph_image_data(
    _this: *mut c_void,
    _glyph: u16,
    _ppem: f32,
    _format: i32,
    _context: *mut c_void,
    _bitmap: *mut c_void,
) -> HRESULT {
    E_NOTIMPL
}

unsafe extern "system" fn face_release_glyph_image_data(
    _this: *mut c_void,
    _context: *mut c_void,
) {
}

unsafe extern "system" fn face_get_axis_value_count(this: *mut c_void) -> u32 {
    (*face_ptr(this)).axis_values.len() as u32
}

unsafe extern "system" fn face_get_axis_values(
    this: *mut c_void,
    values: *mut c_void,
) -> HRESULT {
    let face = &*face_ptr(this);
    if !values.is_null() {
        let p = values.cast::<(u32, f32)>();
        for (i, v) in face.axis_values.iter().enumerate() {
            *p.add(i) = *v;
        }
    }
    S_OK
}

unsafe extern "system" fn face_has_variations(this: *mut c_void) -> i32 {
    let face = &*face_ptr(this);
    face.data
        .face()
        .map(|f| f.is_variable())
        .unwrap_or(false) as i32
}

unsafe extern "system" fn face_get_font_resource(
    _this: *mut c_void,
    out: *mut *mut c_void,
) -> HRESULT {
    if !out.is_null() {
        *out = std::ptr::null_mut();
    }
    E_NOTIMPL
}

unsafe extern "system" fn face_equals(this: *mut c_void, other: *mut c_void) -> i32 {
    if other.is_null() {
        return 0;
    }
    let a = &*face_ptr(this);
    let b = &*other.cast::<FontFace>();
    (Arc::ptr_eq(&a.data.bytes, &b.data.bytes)
        && a.data.index == b.data.index
        && a.data.simulations == b.data.simulations) as i32
}
