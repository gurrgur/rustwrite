//! SFNT access, metrics and outline extraction.

use std::sync::Arc;
use ttf_parser::{Face, GlyphId, OutlineBuilder, Rect};

pub const DWRITE_FONT_FILE_TYPE_TRUETYPE: i32 = 0;
pub const DWRITE_FONT_FILE_TYPE_CFF: i32 = 1;
pub const DWRITE_FONT_FILE_TYPE_UNKNOWN: i32 = 4;

pub const DWRITE_FONT_FACE_TYPE_CFF: i32 = 0;
pub const DWRITE_FONT_FACE_TYPE_TRUETYPE: i32 = 1;
pub const DWRITE_FONT_FACE_TYPE_TRUETYPE_COLLECTION: i32 = 2;

pub const DWRITE_FONT_SIMULATIONS_NONE: u32 = 0;
pub const DWRITE_FONT_SIMULATIONS_BOLD: u32 = 1;
pub const DWRITE_FONT_SIMULATIONS_OBLIQUE: u32 = 2;

#[derive(Clone)]
pub struct FontData {
    pub bytes: Arc<Vec<u8>>,
    pub index: u32,
    pub simulations: u32,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Metrics {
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

#[derive(Clone, Copy, Debug, Default)]
pub struct GlyphMetrics {
    pub advance_width: u32,
    pub left_side_bearing: i32,
    pub right_side_bearing: i32,
    pub top_side_bearing: i32,
    pub advance_height: u32,
    pub bottom_side_bearing: i32,
    pub vertical_origin_y: i32,
}

impl FontData {
    pub fn face(&self) -> Option<Face<'_>> {
        Face::parse(&self.bytes, self.index).ok()
    }

    pub fn file_type(&self) -> i32 {
        match Face::parse(&self.bytes, self.index) {
            Ok(face) => {
                if face.tables().cff.is_some() || face.tables().cff2.is_some() {
                    DWRITE_FONT_FILE_TYPE_CFF
                } else if face.tables().glyf.is_some() {
                    DWRITE_FONT_FILE_TYPE_TRUETYPE
                } else {
                    DWRITE_FONT_FILE_TYPE_UNKNOWN
                }
            }
            Err(_) => DWRITE_FONT_FILE_TYPE_UNKNOWN,
        }
    }

    pub fn face_type(&self) -> i32 {
        match self.file_type() {
            DWRITE_FONT_FILE_TYPE_CFF => DWRITE_FONT_FACE_TYPE_CFF,
            DWRITE_FONT_FILE_TYPE_UNKNOWN => 3, // vector
            _ => {
                if self.index == 0 && self.bytes.starts_with(b"ttcf") {
                    DWRITE_FONT_FACE_TYPE_TRUETYPE_COLLECTION
                } else {
                    DWRITE_FONT_FACE_TYPE_TRUETYPE
                }
            }
        }
    }

    pub fn face_count(bytes: &[u8]) -> u32 {
        if bytes.starts_with(b"ttcf") && bytes.len() >= 12 {
            u32::from_be_bytes([bytes[8], bytes[9], bytes[10], bytes[11]]).max(1)
        } else if bytes.len() >= 4 {
            1
        } else {
            0
        }
    }

    pub fn metrics(&self) -> Metrics {
        let Some(face) = self.face() else {
            return Metrics::default();
        };
        let upem = face.units_per_em();
        let underline = face.underline_metrics();
        let strikeout = face.strikeout_metrics();
        Metrics {
            design_units_per_em: upem,
            ascent: face.ascender().max(0) as u16,
            descent: (-face.descender()).max(0) as u16,
            line_gap: face.line_gap().max(0) as u16,
            cap_height: face
                .capital_height()
                .or_else(|| get_u16(&face, b"OS/2", 88).map(|v| v as i16))
                .map(|v| v.max(0) as u16)
                .unwrap_or(upem),
            x_height: face
                .x_height()
                .or_else(|| get_u16(&face, b"OS/2", 86).map(|v| v as i16))
                .map(|v| v.max(0) as u16)
                .unwrap_or(upem / 2),
            underline_position: underline
                .map(|m| m.position)
                .unwrap_or(-(upem as i16) / 10),
            underline_thickness: underline
                .map(|m| m.thickness.max(0) as u16)
                .unwrap_or(upem / 14),
            strikethrough_position: strikeout
                .map(|m| m.position)
                .unwrap_or(upem as i16 / 3),
            strikethrough_thickness: strikeout
                .map(|m| m.thickness.max(0) as u16)
                .unwrap_or(upem / 14),
        }
    }

    pub fn glyph_index(&self, ch: char) -> u16 {
        self.face()
            .and_then(|f| f.glyph_index(ch))
            .map(|g| g.0)
            .unwrap_or(0)
    }

    pub fn glyph_count(&self) -> u16 {
        self.face().map(|f| f.number_of_glyphs()).unwrap_or(0)
    }

    pub fn glyph_metrics(&self, glyph: u16) -> GlyphMetrics {
        let Some(face) = self.face() else {
            return GlyphMetrics::default();
        };
        let upem = face.units_per_em() as i32;
        let advance = face.glyph_hor_advance(GlyphId(glyph)).unwrap_or(0) as i32;
        let bbox = face
            .glyph_bounding_box(GlyphId(glyph))
            .unwrap_or(Rect { x_min: 0, y_min: 0, x_max: 0, y_max: 0 });
        let lsb = bbox.x_min as i32;
        let width = (bbox.x_max - bbox.x_min).max(0) as i32;
        // DWrite's default vertical origin for a horizontal font is the
        // ascender plus half the line gap.
        let vertical_origin = face.ascender() as i32 + face.line_gap() as i32 / 2;
        GlyphMetrics {
            advance_width: advance.max(0) as u32,
            left_side_bearing: lsb,
            right_side_bearing: advance - lsb - width,
            top_side_bearing: vertical_origin - bbox.y_max as i32,
            advance_height: upem.max(0) as u32,
            bottom_side_bearing: upem - (vertical_origin - bbox.y_min as i32),
            vertical_origin_y: vertical_origin,
        }
    }

    pub fn glyph_advance(&self, glyph: u16) -> u16 {
        self.face()
            .and_then(|f| f.glyph_hor_advance(GlyphId(glyph)))
            .unwrap_or(0)
    }

    pub fn glyph_bbox(&self, glyph: u16) -> Option<Rect> {
        self.face()?.glyph_bounding_box(GlyphId(glyph))
    }

    pub fn has_character(&self, ch: char) -> bool {
        self.face().and_then(|f| f.glyph_index(ch)).is_some()
    }

    pub fn has_glyph(&self, glyph: u16) -> bool {
        glyph < self.glyph_count()
    }

    pub fn table(&self, tag: &[u8; 4]) -> Option<&[u8]> {
        let face = self.face()?;
        face.raw_face()
            .table(ttf_parser::Tag::from_bytes(tag))
    }
}

impl FontData {
    /// The typographic or legacy family name, English where available.
    pub fn family_name(&self) -> Option<String> {
        let face = self.face()?;
        let names = face.names();
        let pick = |id: u16| {
            names
                .into_iter()
                .filter(|n| n.name_id == id && n.is_unicode())
                .find_map(|n| n.to_string())
        };
        pick(ttf_parser::name_id::TYPOGRAPHIC_FAMILY).or_else(|| pick(ttf_parser::name_id::FAMILY))
    }
}

#[allow(dead_code)]
/// Widens every stem by `strength` pixels horizontally, keeping left edges
/// in place: the outline is offset outward by half the strength along x
/// (mitred at vertices), then moved right by the other half.
pub fn embolden_x(outline: &mut Outline, strength: f32) {
    if strength == 0.0 {
        return;
    }
    let h = strength / 2.0;
    // The outward normal of a direction (dx, dy) is (-dy, dx) or its
    // opposite, depending on the outline's orientation (sign of its area).
    let area: f32 = outline
        .contours
        .iter()
        .map(|c| {
            (0..c.len())
                .map(|i| {
                    let (a, b) = (c[i], c[(i + 1) % c.len()]);
                    a.x * b.y - b.x * a.y
                })
                .sum::<f32>()
        })
        .sum();
    let sign = if area >= 0.0 { -1.0 } else { 1.0 };
    for c in &mut outline.contours {
        let n = c.len();
        if n < 3 {
            continue;
        }
        let orig = c.clone();
        for i in 0..n {
            let prev = orig[(i + n - 1) % n];
            let cur = orig[i];
            let next = orig[(i + 1) % n];
            let (ix, iy) = (cur.x - prev.x, cur.y - prev.y);
            let (ox, oy) = (next.x - cur.x, next.y - cur.y);
            let li = (ix * ix + iy * iy).sqrt();
            let lo = (ox * ox + oy * oy).sqrt();
            if li == 0.0 || lo == 0.0 {
                c[i].x = cur.x + h;
                continue;
            }
            let (ix, iy, ox, oy) = (ix / li, iy / li, ox / lo, oy / lo);
            let d = ix * ox + iy * oy;
            let mut shift = 0.0;
            if d > -0.9375 {
                // x part of the mitre (n_in + n_out) / (1 + d), n = (-dy, dx).
                let nx = -(iy + oy) * sign;
                let q = (ox * iy - oy * ix).abs();
                let l = li.min(lo);
                shift = if h * q <= l * (1.0 + d) { nx * h / (1.0 + d) } else { nx * l / q.max(1e-6) };
            }
            c[i].x = cur.x + h + shift;
        }
    }
}

/// Whether the reference draws this face one sample wider. Regular and
/// italic Courier New gain one horizontal sample on the right of every
/// run at every size (1/6 px in ClearType, 1/8 or 1/4 px in grayscale);
/// renaming the family removes it, and the bold styles do not get it.
pub fn widened_by_reference(data: &FontData) -> bool {
    if data.family_name().as_deref() != Some("Courier New") {
        return false;
    }
    let bold = data.face().is_some_and(|f| f.is_bold() || f.weight().to_number() >= 600);
    !bold
}

/// gasp behaviour bits.
pub const GASP_GRIDFIT: u16 = 0x1;
pub const GASP_DOGRAY: u16 = 0x2;
pub const GASP_SYMMETRIC_GRIDFIT: u16 = 0x4;
pub const GASP_SYMMETRIC_SMOOTHING: u16 = 0x8;

impl FontData {
    /// The gasp table's version and the behaviour of the range holding
    /// `ppem`, if the font has one.
    pub fn gasp(&self, ppem: u32) -> Option<(u16, u16)> {
        let t = self.table(b"gasp")?;
        let rd = |o: usize| t.get(o..o + 2).map(|b| u16::from_be_bytes([b[0], b[1]]));
        let version = rd(0)?;
        let count = rd(2)? as usize;
        for i in 0..count {
            let max = rd(4 + i * 4)? as u32;
            if ppem <= max {
                return Some((version, rd(6 + i * 4)?));
            }
        }
        None
    }
}

fn get_u16(face: &Face<'_>, table: &[u8; 4], offset: usize) -> Option<u16> {
    let data = face.raw_face().table(ttf_parser::Tag::from_bytes(table))?;
    let bytes = data.get(offset..offset + 2)?;
    Some(u16::from_be_bytes([bytes[0], bytes[1]]))
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Point {
    pub x: f32,
    pub y: f32,
}

#[derive(Default)]
pub struct Outline {
    pub contours: Vec<Vec<Point>>,
}

impl Outline {
    pub fn is_empty(&self) -> bool {
        self.contours.iter().all(|c| c.len() < 3)
    }
}

/// Collects an outline in device space. y grows down, the origin is at the
/// glyph's own origin on the baseline.
pub struct OutlineSink<'a> {
    pub scale: f32,
    /// When nonzero, `scale` as 16.16 fixed point, and points round to 26.6.
    pub fixed_scale: i64,
    pub origin_x: f32,
    pub origin_y: f32,
    /// Extra synthetic bold, in font units.
    pub bold: f32,
    pub contours: &'a mut Vec<Vec<Point>>,
    pub(crate) current: Vec<Point>,
    pub(crate) start: Point,
    pub(crate) closed: bool,
}

impl<'a> OutlineSink<'a> {
    fn map(&self, x: f32, y: f32) -> Point {
        let bold = if self.bold != 0.0 && x >= 0.0 { self.bold } else { 0.0 };
        if self.fixed_scale != 0 {
            return Point {
                x: self.origin_x + fixed_scale_coord(x - bold, self.fixed_scale),
                y: self.origin_y - fixed_scale_coord(y, self.fixed_scale),
            };
        }
        Point {
            x: self.origin_x + (x - bold) * self.scale,
            y: self.origin_y - y * self.scale,
        }
    }

    fn push(&mut self, p: Point) {
        if self.current.last().copied() != Some(p) {
            self.current.push(p);
        }
    }

    pub(crate) fn finish_contour(&mut self) {
        if self.current.len() >= 3 {
            let mut c = std::mem::take(&mut self.current);
            // A degenerate closing point is harmless but costs an edge.
            if c.first().copied() == c.last().copied() {
                c.pop();
            }
            if c.len() >= 3 {
                self.contours.push(c);
            }
        } else {
            self.current.clear();
        }
    }
}

impl OutlineBuilder for OutlineSink<'_> {
    fn move_to(&mut self, x: f32, y: f32) {
        self.finish_contour();
        self.closed = false;
        self.start = self.map(x, y);
        self.push(self.start);
    }

    fn line_to(&mut self, x: f32, y: f32) {
        self.push(self.map(x, y));
    }

    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        let p0 = *self.current.last().unwrap_or(&self.start);
        let p1 = self.map(x1, y1);
        let p2 = self.map(x, y);
        let steps = curve_steps(p0, p1, p2);
        for i in 1..=steps {
            let t = i as f32 / steps as f32;
            let mt = 1.0 - t;
            self.push(Point {
                x: mt * mt * p0.x + 2.0 * mt * t * p1.x + t * t * p2.x,
                y: mt * mt * p0.y + 2.0 * mt * t * p1.y + t * t * p2.y,
            });
        }
    }

    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        let p0 = *self.current.last().unwrap_or(&self.start);
        let p1 = self.map(x1, y1);
        let p2 = self.map(x2, y2);
        let p3 = self.map(x, y);
        let steps = cubic_steps(p0, p1, p2, p3);
        for i in 1..=steps {
            let t = i as f32 / steps as f32;
            let mt = 1.0 - t;
            self.push(Point {
                x: mt * mt * mt * p0.x
                    + 3.0 * mt * mt * t * p1.x
                    + 3.0 * mt * t * t * p2.x
                    + t * t * t * p3.x,
                y: mt * mt * mt * p0.y
                    + 3.0 * mt * mt * t * p1.y
                    + 3.0 * mt * t * t * p2.y
                    + t * t * t * p3.y,
            });
        }
    }

    fn close(&mut self) {
        if !self.closed {
            self.closed = true;
            if self.current.first().copied() != self.current.last().copied() {
                let start = self.current.first().copied().unwrap();
                self.push(start);
            }
            self.finish_contour();
        }
    }
}

/// The reference scaler holds pixels per design unit as 16.16 fixed point
/// and rounds scaled coordinates to 26.6. Its outlines therefore sit up to a
/// 64th of a pixel away from the exact scale, which decides which sample rows
/// an edge crosses.
pub fn fixed_scale(scale: f32) -> i64 {
    (scale as f64 * 65536.0).round() as i64
}

fn fixed_scale_coord(units: f32, fixed: i64) -> f32 {
    let v = units as f64 * fixed as f64 / 1024.0;
    (v.round() / 64.0) as f32
}

/// Flattening tolerance in pixels. The reference rasterizer behaves as if it
/// intersected the true curves with every sample row, so the chords have to
/// stay well inside one 26.6 unit.
const FLATTEN_TOLERANCE: f32 = 1.0 / 4096.0;

/// Segments for a quadratic through `a`, `b`, `c` so that no chord strays more
/// than the tolerance: the deviation of n uniform chords is |a - 2b + c| / 8n².
fn curve_steps(a: Point, b: Point, c: Point) -> usize {
    let dx = a.x - 2.0 * b.x + c.x;
    let dy = a.y - 2.0 * b.y + c.y;
    let dd = (dx * dx + dy * dy).sqrt();
    ((dd / (8.0 * FLATTEN_TOLERANCE)).sqrt().ceil() as usize).clamp(1, 1024)
}

/// The same bound for a cubic, from the larger of its two second differences.
fn cubic_steps(p0: Point, p1: Point, p2: Point, p3: Point) -> usize {
    let d1 = ((p0.x - 2.0 * p1.x + p2.x).powi(2) + (p0.y - 2.0 * p1.y + p2.y).powi(2)).sqrt();
    let d2 = ((p1.x - 2.0 * p2.x + p3.x).powi(2) + (p1.y - 2.0 * p2.y + p3.y).powi(2)).sqrt();
    let dd = 0.75 * d1.max(d2);
    ((dd / FLATTEN_TOLERANCE).sqrt().ceil() as usize).clamp(1, 1024)
}

/// Extract an outline in device space. The em scale is passed in device
/// pixels per font unit; the caller supplies the glyph origin.
pub fn glyph_outline(
    data: &FontData,
    glyph: u16,
    scale: f32,
    origin_x: f32,
    origin_y: f32,
) -> Outline {
    let mut contours = Vec::new();
    let Some(face) = data.face() else {
        return Outline { contours };
    };
    let bold = if data.simulations & DWRITE_FONT_SIMULATIONS_BOLD != 0 {
        (face.units_per_em() as f32 * scale) / 24.0
    } else {
        0.0
    };
    let mut sink = OutlineSink {
        scale,
        fixed_scale: fixed_scale(scale),
        origin_x,
        origin_y,
        bold,
        contours: &mut contours,
        current: Vec::new(),
        start: Point { x: 0.0, y: 0.0 },
        closed: false,
    };
    if face.outline_glyph(GlyphId(glyph), &mut sink).is_some() {
        sink.finish_contour();
    }
    Outline { contours }
}


#[cfg(rw_freetype)]
mod ft {
    use super::*;
    use std::ffi::c_void;

    pub type MoveFn = unsafe extern "C" fn(*mut c_void, f32, f32);
    pub type QuadFn = unsafe extern "C" fn(*mut c_void, f32, f32, f32, f32);
    pub type CubicFn = unsafe extern "C" fn(*mut c_void, f32, f32, f32, f32, f32, f32);

    #[repr(C)]
    pub struct Sink {
        pub ctx: *mut c_void,
        pub move_to: MoveFn,
        pub line_to: MoveFn,
        pub quad_to: QuadFn,
        pub cubic_to: CubicFn,
    }

    extern "C" {
        pub fn rw_ft_outline(
            data: *const u8,
            length: std::os::raw::c_ulong,
            face_index: u32,
            ppem: f32,
            glyph: u32,
            target: i32,
            sink: *mut Sink,
        ) -> i32;
    }
}

#[cfg(rw_freetype)]
unsafe extern "C" fn ft_move(ctx: *mut std::ffi::c_void, x: f32, y: f32) {
    use ttf_parser::OutlineBuilder;
    (*(ctx as *mut OutlineSink<'_>)).move_to(x, y);
}

#[cfg(rw_freetype)]
unsafe extern "C" fn ft_line(ctx: *mut std::ffi::c_void, x: f32, y: f32) {
    use ttf_parser::OutlineBuilder;
    (*(ctx as *mut OutlineSink<'_>)).line_to(x, y);
}

#[cfg(rw_freetype)]
unsafe extern "C" fn ft_quad(ctx: *mut std::ffi::c_void, x1: f32, y1: f32, x: f32, y: f32) {
    use ttf_parser::OutlineBuilder;
    (*(ctx as *mut OutlineSink<'_>)).quad_to(x1, y1, x, y);
}

#[cfg(rw_freetype)]
unsafe extern "C" fn ft_cubic(
    ctx: *mut std::ffi::c_void,
    x1: f32,
    y1: f32,
    x2: f32,
    y2: f32,
    x: f32,
    y: f32,
) {
    use ttf_parser::OutlineBuilder;
    (*(ctx as *mut OutlineSink<'_>)).curve_to(x1, y1, x2, y2, x, y);
}

/// An outline grid-fitted by the font's own TrueType instructions, then
/// translated to the device origin. Falls back to the unhinted outline when
/// the optional hinting backend is unavailable.
pub fn glyph_outline_hinted(
    data: &FontData,
    glyph: u16,
    scale: f32,
    origin_x: f32,
    origin_y: f32,
) -> Outline {
    #[cfg(rw_freetype)]
    {
        let Some(face) = data.face() else {
            return Outline::default();
        };
        let ppem = scale * face.units_per_em().max(1) as f32;
        let mut contours = Vec::new();
        let bold = if data.simulations & DWRITE_FONT_SIMULATIONS_BOLD != 0 {
            ppem / 24.0
        } else {
            0.0
        };
        let mut sink = OutlineSink {
            // FreeType already returns device-space pixels here.
            scale: 1.0,
            fixed_scale: 0,
            origin_x,
            origin_y,
            bold,
            contours: &mut contours,
            current: Vec::new(),
            start: Point { x: 0.0, y: 0.0 },
            closed: false,
        };
        let mut ftsink = ft::Sink {
            ctx: (&mut sink) as *mut OutlineSink<'_> as *mut std::ffi::c_void,
            move_to: ft_move,
            line_to: ft_line,
            quad_to: ft_quad,
            cubic_to: ft_cubic,
        };
        let rc = unsafe {
            ft::rw_ft_outline(
                data.bytes.as_ptr(),
                data.bytes.len() as std::os::raw::c_ulong,
                data.index,
                ppem,
                glyph as u32,
                0,
                &mut ftsink,
            )
        };
        if rc == 0 {
            sink.finish_contour();
            return Outline { contours };
        }
        let _ = face;
    }
    glyph_outline(data, glyph, scale, origin_x, origin_y)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn segoe_h_outline() {
        let path = "/usr/share/fonts/TTF/Segoe-UI-Variable-Static-Display.ttf";
        let Ok(bytes) = std::fs::read(path) else {
            return;
        };
        let data = FontData {
            bytes: std::sync::Arc::new(bytes),
            index: 0,
            simulations: 0,
        };
        let g = data.glyph_index('H');
        let outline = glyph_outline(&data, g, 16.0 / 2048.0, 0.0, 0.0);
        assert!(!outline.is_empty());
        let hinted = glyph_outline_hinted(&data, g, 16.0 / 2048.0, 0.0, 0.0);
        assert!(!hinted.is_empty());
        let mask = crate::raster::rasterize(&outline, false, false);
        assert_eq!((mask.left, mask.top, mask.width, mask.height), (1, -12, 9, 12));
        assert!(mask.data.iter().any(|&v| v > 0));
        let cm = crate::raster::rasterize(&outline, true, false);
        assert_eq!(cm.channels, 3);
        assert!(cm.data.iter().any(|&v| v > 0));
    }
}
