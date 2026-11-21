//! IDWriteTextFormat and a compact IDWriteTextLayout.
//!
//! Layout uses Rustybuzz for shaping and a simple greedy line breaker. It
//! covers the common Latin/CJK path; bidi reordering and per-range
//! formatting are not implemented yet (the range overloads apply to the
//! whole layout).

use crate::collection::{face_for_entry, lookup_font, FontEntry};
use crate::com::*;
use crate::font::FontData;
use crate::guid::*;
use std::ffi::c_void;
use std::sync::OnceLock;

pub const DWRITE_TEXT_ALIGNMENT_LEADING: i32 = 0;
pub const DWRITE_TEXT_ALIGNMENT_TRAILING: i32 = 1;
pub const DWRITE_TEXT_ALIGNMENT_CENTER: i32 = 2;
pub const DWRITE_TEXT_ALIGNMENT_JUSTIFIED: i32 = 3;

pub const DWRITE_PARAGRAPH_ALIGNMENT_NEAR: i32 = 0;
pub const DWRITE_PARAGRAPH_ALIGNMENT_FAR: i32 = 1;
pub const DWRITE_PARAGRAPH_ALIGNMENT_CENTER: i32 = 2;

pub const DWRITE_WORD_WRAPPING_WRAP: i32 = 0;
pub const DWRITE_WORD_WRAPPING_NO_WRAP: i32 = 1;
pub const DWRITE_WORD_WRAPPING_EMERGENCY_BREAK: i32 = 2;
pub const DWRITE_WORD_WRAPPING_WHOLE_WORD: i32 = 3;
pub const DWRITE_WORD_WRAPPING_CHARACTER: i32 = 4;

pub const DWRITE_READING_DIRECTION_LEFT_TO_RIGHT: i32 = 0;
pub const DWRITE_READING_DIRECTION_RIGHT_TO_LEFT: i32 = 1;

pub const DWRITE_FLOW_DIRECTION_TOP_TO_BOTTOM: i32 = 0;

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct TextRange {
    pub start_position: u32,
    pub length: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct TextMetrics {
    pub left: f32,
    pub top: f32,
    pub width: f32,
    pub width_including_trailing_whitespace: f32,
    pub height: f32,
    pub layout_width: f32,
    pub layout_height: f32,
    pub max_bidi_reordering_depth: u32,
    pub line_count: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct LineMetrics {
    pub length: u32,
    pub trailing_whitespace_length: u32,
    pub newline_length: u32,
    pub height: f32,
    pub baseline: f32,
    pub is_trimmed: i32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct OverhangMetrics {
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct HitTestMetrics {
    pub text_position: u32,
    pub length: u32,
    pub left: f32,
    pub top: f32,
    pub width: f32,
    pub height: f32,
    pub bidi_level: u32,
    pub is_text: i32,
    pub is_trailing_hit: i32,
    pub is_inside: i32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Trimming {
    pub granularity: i32,
    pub position: u32,
}

impl Default for Trimming {
    fn default() -> Self {
        Self {
            granularity: 0,
            position: 0,
        }
    }
}

#[derive(Clone)]
pub struct FormatState {
    pub family: String,
    pub collection: *mut c_void,
    pub weight: i32,
    pub style: i32,
    pub stretch: i32,
    pub size: f32,
    pub locale: String,
    pub alignment: i32,
    pub paragraph_alignment: i32,
    pub wrapping: i32,
    pub reading_direction: i32,
    pub flow_direction: i32,
    pub tab_stop: f32,
    pub trimming: Trimming,
    pub trimming_sign: *mut c_void,
    pub line_spacing_method: i32,
    pub line_spacing: f32,
}

impl Default for FormatState {
    fn default() -> Self {
        Self {
            family: String::new(),
            collection: std::ptr::null_mut(),
            weight: 400,
            style: 0,
            stretch: 5,
            size: 12.0,
            locale: "en-us".into(),
            alignment: 0,
            paragraph_alignment: 0,
            wrapping: 0,
            reading_direction: 0,
            flow_direction: 0,
            tab_stop: 0.0,
            trimming: Trimming::default(),
            trimming_sign: std::ptr::null_mut(),
            line_spacing_method: 0,
            line_spacing: 0.0,
        }
    }
}

unsafe fn addref(p: *mut c_void) {
    if p.is_null() {
        return;
    }
    let vt = *p.cast::<*const usize>();
    let f: unsafe extern "system" fn(*mut c_void) -> u32 = std::mem::transmute(*vt.add(1));
    f(p);
}

unsafe fn release_com(p: *mut c_void) {
    if p.is_null() {
        return;
    }
    let vt = *p.cast::<*const usize>();
    let f: unsafe extern "system" fn(*mut c_void) -> u32 = std::mem::transmute(*vt.add(2));
    f(p);
}

#[repr(C)]
pub struct TextBase {
    pub header: Header,
    pub state: FormatState,
}

impl Drop for TextBase {
    fn drop(&mut self) {
        unsafe { release_com(self.state.collection) };
    }
}

pub fn create_format(
    family: &str,
    collection: *mut c_void,
    weight: i32,
    style: i32,
    stretch: i32,
    size: f32,
    locale: &str,
) -> *mut c_void {
    unsafe { addref(collection) };
    let base = TextBase {
        header: Header::new(format_vt()),
        state: FormatState {
            family: family.to_string(),
            collection,
            weight,
            style,
            stretch,
            size,
            locale: locale.to_string(),
            ..FormatState::default()
        },
    };
    Box::into_raw(Box::new(base)).cast()
}

static FORMAT_VT: OnceLock<Vec<usize>> = OnceLock::new();

fn format_vt() -> &'static [usize] {
    FORMAT_VT.get_or_init(|| {
        vtable::<28>(|s| {
            s[0] = format_qi as usize;
            s[1] = base_add_ref as usize;
            s[2] = base_release as usize;
            s[3] = set_alignment as usize;
            s[4] = set_paragraph_alignment as usize;
            s[5] = set_wrapping as usize;
            s[6] = set_reading_direction as usize;
            s[7] = set_flow_direction as usize;
            s[8] = set_tab_stop as usize;
            s[9] = set_trimming as usize;
            s[10] = set_line_spacing as usize;
            s[11] = get_alignment as usize;
            s[12] = get_paragraph_alignment as usize;
            s[13] = get_wrapping as usize;
            s[14] = get_reading_direction as usize;
            s[15] = get_flow_direction as usize;
            s[16] = get_tab_stop as usize;
            s[17] = get_trimming as usize;
            s[18] = get_line_spacing as usize;
            s[19] = get_collection as usize;
            s[20] = get_family_len as usize;
            s[21] = get_family as usize;
            s[22] = get_weight as usize;
            s[23] = get_style as usize;
            s[24] = get_stretch as usize;
            s[25] = get_size as usize;
            s[26] = get_locale_len as usize;
            s[27] = get_locale as usize;
        })
    })
}

unsafe fn base(this: *mut c_void) -> *mut TextBase {
    this.cast()
}

unsafe extern "system" fn format_qi(
    this: *mut c_void,
    iid: *const Guid,
    out: *mut *mut c_void,
) -> HRESULT {
    if iid_is(iid, &IID_IUNKNOWN)
        || iid_is(iid, &IID_IDWRITE_TEXT_FORMAT)
        || iid_is(iid, &IID_IDWRITE_TEXT_LAYOUT)
    {
        add_ref(as_header(base(this)));
        set_out(out, this);
        S_OK
    } else {
        E_NOINTERFACE
    }
}

unsafe extern "system" fn base_add_ref(this: *mut c_void) -> u32 {
    add_ref(as_header(base(this)))
}

unsafe extern "system" fn base_release(this: *mut c_void) -> u32 {
    release(base(this), as_header(base(this)))
}

unsafe extern "system" fn set_alignment(this: *mut c_void, v: i32) -> HRESULT {
    (*base(this)).state.alignment = v;
    S_OK
}
unsafe extern "system" fn set_paragraph_alignment(this: *mut c_void, v: i32) -> HRESULT {
    (*base(this)).state.paragraph_alignment = v;
    S_OK
}
unsafe extern "system" fn set_wrapping(this: *mut c_void, v: i32) -> HRESULT {
    (*base(this)).state.wrapping = v;
    S_OK
}
unsafe extern "system" fn set_reading_direction(this: *mut c_void, v: i32) -> HRESULT {
    (*base(this)).state.reading_direction = v;
    S_OK
}
unsafe extern "system" fn set_flow_direction(this: *mut c_void, v: i32) -> HRESULT {
    (*base(this)).state.flow_direction = v;
    S_OK
}
unsafe extern "system" fn set_tab_stop(this: *mut c_void, v: f32) -> HRESULT {
    (*base(this)).state.tab_stop = v;
    S_OK
}
unsafe extern "system" fn set_trimming(
    this: *mut c_void,
    trimming: *const Trimming,
    sign: *mut c_void,
) -> HRESULT {
    if !trimming.is_null() {
        (*base(this)).state.trimming = *trimming;
    }
    (*base(this)).state.trimming_sign = sign;
    S_OK
}
unsafe extern "system" fn set_line_spacing(
    this: *mut c_void,
    method: i32,
    spacing: f32,
) -> HRESULT {
    let s = &mut (*base(this)).state;
    s.line_spacing_method = method;
    s.line_spacing = spacing;
    S_OK
}

unsafe extern "system" fn get_alignment(this: *mut c_void) -> i32 {
    (*base(this)).state.alignment
}
unsafe extern "system" fn get_paragraph_alignment(this: *mut c_void) -> i32 {
    (*base(this)).state.paragraph_alignment
}
unsafe extern "system" fn get_wrapping(this: *mut c_void) -> i32 {
    (*base(this)).state.wrapping
}
unsafe extern "system" fn get_reading_direction(this: *mut c_void) -> i32 {
    (*base(this)).state.reading_direction
}
unsafe extern "system" fn get_flow_direction(this: *mut c_void) -> i32 {
    (*base(this)).state.flow_direction
}
unsafe extern "system" fn get_tab_stop(this: *mut c_void) -> f32 {
    (*base(this)).state.tab_stop
}
unsafe extern "system" fn get_trimming(
    this: *mut c_void,
    trimming: *mut Trimming,
    sign: *mut *mut c_void,
) -> HRESULT {
    let s = &(*base(this)).state;
    if !trimming.is_null() {
        *trimming = s.trimming;
    }
    if !sign.is_null() {
        *sign = s.trimming_sign;
    }
    S_OK
}
unsafe extern "system" fn get_line_spacing(
    this: *mut c_void,
    method: *mut i32,
    spacing: *mut f32,
) -> HRESULT {
    let s = &(*base(this)).state;
    if !method.is_null() {
        *method = s.line_spacing_method;
    }
    if !spacing.is_null() {
        *spacing = s.line_spacing;
    }
    S_OK
}
unsafe extern "system" fn get_collection(
    this: *mut c_void,
    out: *mut *mut c_void,
) -> HRESULT {
    let s = &(*base(this)).state;
    if s.collection.is_null() {
        set_out(out, crate::collection::create_collection());
    } else {
        addref(s.collection);
        set_out(out, s.collection);
    }
    S_OK
}
unsafe extern "system" fn get_family_len(this: *mut c_void) -> u32 {
    (*base(this)).state.family.encode_utf16().count() as u32
}
unsafe extern "system" fn get_family(
    this: *mut c_void,
    buffer: *mut u16,
    size: u32,
) -> HRESULT {
    let family = &(*base(this)).state.family;
    let mut units: Vec<u16> = family.encode_utf16().collect();
    if buffer.is_null() || units.len() as u32 + 1 > size {
        return E_INVALIDARG;
    }
    units.push(0);
    core::ptr::copy_nonoverlapping(units.as_ptr(), buffer, units.len());
    S_OK
}
unsafe extern "system" fn get_weight(this: *mut c_void) -> i32 {
    (*base(this)).state.weight
}
unsafe extern "system" fn get_style(this: *mut c_void) -> i32 {
    (*base(this)).state.style
}
unsafe extern "system" fn get_stretch(this: *mut c_void) -> i32 {
    (*base(this)).state.stretch
}
unsafe extern "system" fn get_size(this: *mut c_void) -> f32 {
    (*base(this)).state.size
}
unsafe extern "system" fn get_locale_len(this: *mut c_void) -> u32 {
    (*base(this)).state.locale.encode_utf16().count() as u32
}
unsafe extern "system" fn get_locale(
    this: *mut c_void,
    buffer: *mut u16,
    size: u32,
) -> HRESULT {
    let locale = &(*base(this)).state.locale;
    let mut units: Vec<u16> = locale.encode_utf16().collect();
    if buffer.is_null() || units.len() as u32 + 1 > size {
        return E_INVALIDARG;
    }
    units.push(0);
    core::ptr::copy_nonoverlapping(units.as_ptr(), buffer, units.len());
    S_OK
}

// ---------------------------------------------------------------------------
// Layout
// ---------------------------------------------------------------------------

#[derive(Clone)]
struct Glyph {
    id: u16,
    advance: f32,
    offset_x: f32,
    offset_y: f32,
    cluster: u32,
    space: bool,
}

struct Line {
    start: u32,
    end: u32,
    width: f32,
    trailing: u32,
    newline: u32,
    glyph_start: usize,
    glyph_end: usize,
    height: f32,
    baseline: f32,
    y: f32,
}

static LAYOUT_VT: OnceLock<Vec<usize>> = OnceLock::new();

fn layout_vt() -> &'static [usize] {
    LAYOUT_VT.get_or_init(|| {
        vtable::<67>(|s| {
            format_vt(); // ensure the shared format table exists
            s[0] = format_qi as usize;
            s[1] = base_add_ref as usize;
            s[2] = base_release as usize;
            s[3] = set_alignment as usize;
            s[4] = set_paragraph_alignment as usize;
            s[5] = set_wrapping as usize;
            s[6] = set_reading_direction as usize;
            s[7] = set_flow_direction as usize;
            s[8] = set_tab_stop as usize;
            s[9] = set_trimming as usize;
            s[10] = set_line_spacing as usize;
            s[11] = get_alignment as usize;
            s[12] = get_paragraph_alignment as usize;
            s[13] = get_wrapping as usize;
            s[14] = get_reading_direction as usize;
            s[15] = get_flow_direction as usize;
            s[16] = get_tab_stop as usize;
            s[17] = get_trimming as usize;
            s[18] = get_line_spacing as usize;
            s[19] = get_collection as usize;
            s[20] = get_family_len as usize;
            s[21] = get_family as usize;
            s[22] = get_weight as usize;
            s[23] = get_style as usize;
            s[24] = get_stretch as usize;
            s[25] = get_size as usize;
            s[26] = get_locale_len as usize;
            s[27] = get_locale as usize;
            s[28] = layout_set_max_width as usize;
            s[29] = layout_set_max_height as usize;
            s[30] = layout_set_collection as usize;
            s[31] = layout_set_family as usize;
            s[32] = layout_set_weight as usize;
            s[33] = layout_set_style as usize;
            s[34] = layout_set_stretch as usize;
            s[35] = layout_set_size as usize;
            s[36] = layout_set_underline as usize;
            s[37] = layout_set_strikethrough as usize;
            s[38] = layout_set_effect as usize;
            s[39] = layout_stub_range as usize;
            s[40] = layout_stub_range as usize;
            s[41] = layout_set_locale as usize;
            s[42] = layout_get_max_width as usize;
            s[43] = layout_get_max_height as usize;
            s[44] = get_collection as usize;
            s[45] = get_family_len as usize;
            s[46] = get_family as usize;
            s[47] = get_weight as usize;
            s[48] = get_style as usize;
            s[49] = get_stretch as usize;
            s[50] = get_size as usize;
            s[51] = layout_get_underline as usize;
            s[52] = layout_get_strikethrough as usize;
            s[53] = layout_get_effect as usize;
            s[54] = layout_stub_out as usize;
            s[55] = layout_stub_out as usize;
            s[56] = get_locale_len as usize;
            s[57] = get_locale as usize;
            s[58] = layout_draw as usize;
            s[59] = layout_get_line_metrics as usize;
            s[60] = layout_get_metrics as usize;
            s[61] = layout_get_overhang as usize;
            s[62] = layout_stub_metrics as usize;
            s[63] = layout_min_width as usize;
            s[64] = layout_hit_point as usize;
            s[65] = layout_hit_position as usize;
            s[66] = layout_hit_range as usize;
        })
    })
}

#[repr(C)]
pub struct TextLayout {
    pub base: TextBase,
    pub text: Vec<u16>,
    pub max_width: f32,
    pub max_height: f32,
    pub underline: bool,
    pub strikethrough: bool,
    pub effect: *mut c_void,
    pub glyphs: Vec<Glyph>,
    pub lines: Vec<Line>,
    pub line_height: f32,
    pub baseline: f32,
    pub face: *mut c_void,
    pub font: FontData,
    pub upem: f32,
}

impl Drop for TextLayout {
    fn drop(&mut self) {
        unsafe { release_com(self.face) };
    }
}

pub fn create_layout(
    text: &[u16],
    state: FormatState,
    max_width: f32,
    max_height: f32,
) -> *mut c_void {
    let mut layout = TextLayout {
        base: TextBase {
            header: Header::new(layout_vt()),
            state,
        },
        text: text.to_vec(),
        max_width,
        max_height,
        underline: false,
        strikethrough: false,
        effect: std::ptr::null_mut(),
        glyphs: Vec::new(),
        lines: Vec::new(),
        line_height: 0.0,
        baseline: 0.0,
        face: std::ptr::null_mut(),
        font: FontData {
            bytes: std::sync::Arc::new(Vec::new()),
            index: 0,
            simulations: 0,
        },
        upem: 1.0,
    };
    unsafe { addref(layout.base.state.collection) };
    recompute(&mut layout);
    Box::into_raw(Box::new(layout)).cast()
}

unsafe fn layout(this: *mut c_void) -> *mut TextLayout {
    this.cast()
}

fn recompute(layout: &mut TextLayout) {
    let text = String::from_utf16_lossy(&layout.text);
    let ch = text.chars().next();
    let family = layout.base.state.family.clone();
    let entry = lookup_font(
        &family,
        layout.base.state.weight,
        layout.base.state.stretch,
        layout.base.state.style,
        ch,
    )
    .or_else(|| lookup_font("sans-serif", 400, 5, 0, ch));
    let Some(entry) = entry else {
        layout.lines.clear();
        return;
    };
    layout.font = entry.data().unwrap_or(FontData {
        bytes: std::sync::Arc::new(Vec::new()),
        index: 0,
        simulations: 0,
    });
    layout.upem = layout.font.metrics().design_units_per_em.max(1) as f32;
    layout.face = face_for_entry(&entry);
    let m = layout.font.metrics();
    layout.line_height = (m.ascent + m.descent + m.line_gap) as f32 / layout.upem
        * layout.base.state.size;
    layout.baseline = m.ascent as f32 / layout.upem * layout.base.state.size;
    shape_layout(layout, &entry, &text);
}

fn shape_layout(layout: &mut TextLayout, entry: &FontEntry, text: &str) {
    layout.glyphs.clear();
    layout.lines.clear();
    let bytes = layout.font.bytes.clone();
    let Some(face) = rustybuzz::Face::from_slice(&bytes, entry.index) else {
        return;
    };
    let scale = layout.base.state.size / layout.upem;
    let mut line_start = 0u32;
    let mut glyph_start = 0usize;
    let mut byte = 0u32;
    let mut para_start = 0usize;
    while para_start <= text.len() {
        let para_end = text[para_start..]
            .find('\n')
            .map(|i| para_start + i)
            .unwrap_or(text.len());
        let paragraph = &text[para_start..para_end];
        if !paragraph.is_empty() {
            let mut buffer = rustybuzz::UnicodeBuffer::new();
            buffer.push_str(paragraph);
            if layout.base.state.reading_direction == DWRITE_READING_DIRECTION_RIGHT_TO_LEFT {
                buffer.set_direction(rustybuzz::Direction::RightToLeft);
            }
            let shaped = rustybuzz::shape(&face, &[], buffer);
            let infos = shaped.glyph_infos();
            let positions = shaped.glyph_positions();
            let mut line_glyphs = Vec::new();
            let mut line_width = 0.0f32;
            let mut last_space: Option<(usize, f32)> = None;
            for (i, (info, pos)) in infos.iter().zip(positions.iter()).enumerate() {
                let advance = pos.x_advance as f32 * scale;
                let cluster = byte as u32 + info.cluster as u32;
                let ch = paragraph[info.cluster as usize..]
                    .chars()
                    .next()
                    .unwrap_or(' ');
                line_glyphs.push(Glyph {
                    id: info.glyph_id as u16,
                    advance,
                    offset_x: pos.x_offset as f32 * scale,
                    offset_y: -pos.y_offset as f32 * scale,
                    cluster,
                    space: ch.is_whitespace(),
                });
                if ch.is_whitespace() {
                    last_space = Some((line_glyphs.len(), line_width));
                }
                let next_width = line_width + advance;
                let wrapped = layout.base.state.wrapping != DWRITE_WORD_WRAPPING_NO_WRAP
                    && layout.max_width > 0.0
                    && next_width > layout.max_width
                    && !line_glyphs.is_empty();
                if wrapped {
                    let (split, width) = if layout.base.state.wrapping
                        == DWRITE_WORD_WRAPPING_CHARACTER
                    {
                        (line_glyphs.len() - 1, line_width)
                    } else {
                        last_space
                            .map(|(n, w)| (n.saturating_sub(1), w))
                            .unwrap_or((line_glyphs.len() - 1, line_width))
                    };
                    if split > 0 {
                        let overflow: Vec<Glyph> = line_glyphs.split_off(split);
                        emit_line(
                            layout,
                            &line_glyphs,
                            line_start,
                            cluster,
                            0,
                            width,
                            line_start as usize,
                        );
                        line_glyphs = overflow;
                        line_start = line_glyphs
                            .first()
                            .map(|g| g.cluster)
                            .unwrap_or(cluster);
                        line_width = line_glyphs.iter().map(|g| g.advance).sum();
                        last_space = None;
                        let _ = i;
                    }
                }
                line_width = line_glyphs.iter().map(|g| g.advance).sum();
            }
            if !line_glyphs.is_empty() {
                let end = byte + paragraph.encode_utf16().count() as u32;
                emit_line(
                    layout,
                    &line_glyphs,
                    line_start,
                    end,
                    if para_end < text.len() { 1 } else { 0 },
                    line_width,
                    glyph_start,
                );
            }
            glyph_start = layout.glyphs.len();
        }
        byte += paragraph.encode_utf16().count() as u32;
        if para_end >= text.len() {
            break;
        }
        byte += 1;
        line_start = byte;
        para_start = para_end + 1;
    }
    if layout.lines.is_empty() && !text.is_empty() {
        // Retain at least one line for an all-whitespace paragraph.
        layout.lines.push(Line {
            start: 0,
            end: text.encode_utf16().count() as u32,
            width: 0.0,
            trailing: 0,
            newline: 0,
            glyph_start: 0,
            glyph_end: 0,
            height: layout.line_height,
            baseline: layout.baseline,
            y: 0.0,
        });
    }
    let mut y = 0.0;
    for line in &mut layout.lines {
        line.height = layout.line_height;
        line.baseline = layout.baseline;
        line.y = y;
        y += line.height;
    }
    layout.max_width = if layout.max_width > 0.0 {
        layout.max_width
    } else {
        layout.lines.iter().map(|l| l.width).fold(0.0, f32::max)
    };
    layout.max_height = if layout.max_height > 0.0 {
        layout.max_height
    } else {
        y
    };
}

fn emit_line(
    layout: &mut TextLayout,
    glyphs: &[Glyph],
    start: u32,
    end: u32,
    newline: u32,
    width: f32,
    _glyph_start: usize,
) {
    let glyph_start = layout.glyphs.len();
    let trailing = if newline > 0 {
        newline
    } else {
        glyphs
            .iter()
            .rev()
            .take_while(|g| g.space)
            .map(|g| 1)
            .sum()
    };
    layout.glyphs.extend_from_slice(glyphs);
    layout.lines.push(Line {
        start,
        end,
        width: width - glyphs.iter().rev().take(trailing as usize).map(|g| g.advance).sum::<f32>(),
        trailing,
        newline,
        glyph_start,
        glyph_end: layout.glyphs.len(),
        height: layout.line_height,
        baseline: layout.baseline,
        y: 0.0,
    });
}

// Layout slots 28..41 -------------------------------------------------------

fn layout_state(this: *mut c_void) -> &'static mut FormatState {
    unsafe { &mut (*base(this)).state }
}

unsafe fn update(this: *mut c_void) {
    recompute(&mut *layout(this));
}

unsafe extern "system" fn layout_set_max_width(this: *mut c_void, v: f32) -> HRESULT {
    (*layout(this)).max_width = v;
    update(this);
    S_OK
}
unsafe extern "system" fn layout_set_max_height(this: *mut c_void, v: f32) -> HRESULT {
    (*layout(this)).max_height = v;
    update(this);
    S_OK
}
unsafe extern "system" fn layout_set_collection(
    this: *mut c_void,
    collection: *mut c_void,
    _range: TextRange,
) -> HRESULT {
    addref(collection);
    release_com(layout_state(this).collection);
    layout_state(this).collection = collection;
    update(this);
    S_OK
}
unsafe extern "system" fn layout_set_family(
    this: *mut c_void,
    family: *const u16,
    _range: TextRange,
) -> HRESULT {
    if let Some(s) = wide_str(family) {
        layout_state(this).family = s;
        update(this);
    }
    S_OK
}
unsafe extern "system" fn layout_set_weight(
    this: *mut c_void,
    v: i32,
    _range: TextRange,
) -> HRESULT {
    layout_state(this).weight = v;
    update(this);
    S_OK
}
unsafe extern "system" fn layout_set_style(
    this: *mut c_void,
    v: i32,
    _range: TextRange,
) -> HRESULT {
    layout_state(this).style = v;
    update(this);
    S_OK
}
unsafe extern "system" fn layout_set_stretch(
    this: *mut c_void,
    v: i32,
    _range: TextRange,
) -> HRESULT {
    layout_state(this).stretch = v;
    update(this);
    S_OK
}
unsafe extern "system" fn layout_set_size(
    this: *mut c_void,
    v: f32,
    _range: TextRange,
) -> HRESULT {
    layout_state(this).size = v;
    update(this);
    S_OK
}
unsafe extern "system" fn layout_set_underline(
    this: *mut c_void,
    v: i32,
    _range: TextRange,
) -> HRESULT {
    (*layout(this)).underline = v != 0;
    S_OK
}
unsafe extern "system" fn layout_set_strikethrough(
    this: *mut c_void,
    v: i32,
    _range: TextRange,
) -> HRESULT {
    (*layout(this)).strikethrough = v != 0;
    S_OK
}
unsafe extern "system" fn layout_set_effect(
    this: *mut c_void,
    effect: *mut c_void,
    _range: TextRange,
) -> HRESULT {
    (*layout(this)).effect = effect;
    S_OK
}
unsafe extern "system" fn layout_stub_range(
    _this: *mut c_void,
    _v: *mut c_void,
    _range: TextRange,
) -> HRESULT {
    E_NOTIMPL
}
unsafe extern "system" fn layout_set_locale(
    this: *mut c_void,
    locale: *const u16,
    _range: TextRange,
) -> HRESULT {
    if let Some(s) = wide_str(locale) {
        layout_state(this).locale = s;
    }
    S_OK
}

// Layout slots 42.. ---------------------------------------------------------

unsafe extern "system" fn layout_get_max_width(this: *mut c_void) -> f32 {
    (*layout(this)).max_width
}
unsafe extern "system" fn layout_get_max_height(this: *mut c_void) -> f32 {
    (*layout(this)).max_height
}
unsafe extern "system" fn layout_get_underline(this: *mut c_void, _pos: u32, out: *mut i32, _r: *mut TextRange) -> HRESULT {
    if !out.is_null() { *out = (*layout(this)).underline as i32; }
    S_OK
}
unsafe extern "system" fn layout_get_strikethrough(this: *mut c_void, _pos: u32, out: *mut i32, _r: *mut TextRange) -> HRESULT {
    if !out.is_null() { *out = (*layout(this)).strikethrough as i32; }
    S_OK
}
unsafe extern "system" fn layout_get_effect(this: *mut c_void, _pos: u32, out: *mut *mut c_void, _r: *mut TextRange) -> HRESULT {
    if !out.is_null() { *out = (*layout(this)).effect; }
    S_OK
}
unsafe extern "system" fn layout_stub_out(_this: *mut c_void, _pos: u32, out: *mut *mut c_void, _r: *mut TextRange) -> HRESULT {
    if !out.is_null() { *out = std::ptr::null_mut(); }
    S_OK
}

#[repr(C)]
struct GlyphRun {
    font_face: *mut c_void,
    font_em_size: f32,
    glyph_count: u32,
    glyph_indices: *const u16,
    glyph_advances: *const f32,
    glyph_offsets: *const f32,
    is_sideways: i32,
    bidi_level: u32,
}

#[repr(C)]
struct GlyphRunDescription {
    locale_name: *const u16,
    string: *const u16,
    string_length: u32,
    cluster_map: *const u16,
    text_position: u32,
}

type DrawGlyphRun = unsafe extern "system" fn(
    *mut c_void,
    *mut c_void,
    f32,
    f32,
    i32,
    *const GlyphRun,
    *const GlyphRunDescription,
    *mut c_void,
) -> HRESULT;

unsafe extern "system" fn layout_draw(
    this: *mut c_void,
    context: *mut c_void,
    renderer: *mut c_void,
    origin_x: f32,
    origin_y: f32,
) -> HRESULT {
    let l = &*layout(this);
    if renderer.is_null() {
        return E_INVALIDARG;
    }
    let vt = *renderer.cast::<*const usize>();
    if vt.is_null() {
        return E_INVALIDARG;
    }
    let draw: DrawGlyphRun = std::mem::transmute(*vt.add(6));
    let locale: Vec<u16> = l.base.state.locale.encode_utf16().chain([0]).collect();
    for line in &l.lines {
        let glyphs = &l.glyphs[line.glyph_start..line.glyph_end];
        if glyphs.is_empty() {
            continue;
        }
        let ids: Vec<u16> = glyphs.iter().map(|g| g.id).collect();
        let advances: Vec<f32> = glyphs.iter().map(|g| g.advance).collect();
        let offsets: Vec<f32> = glyphs
            .iter()
            .flat_map(|g| [g.offset_x, -g.offset_y])
            .collect();
        let mut clusters: Vec<u16> = glyphs
            .iter()
            .map(|g| g.cluster.saturating_sub(line.start).min(u16::MAX as u32) as u16)
            .collect();
        clusters.push(0);
        let run = GlyphRun {
            font_face: l.face,
            font_em_size: l.base.state.size,
            glyph_count: glyphs.len() as u32,
            glyph_indices: ids.as_ptr(),
            glyph_advances: advances.as_ptr(),
            glyph_offsets: offsets.as_ptr(),
            is_sideways: 0,
            bidi_level: l.base.state.reading_direction as u32,
        };
        let desc = GlyphRunDescription {
            locale_name: locale.as_ptr(),
            string: l.text.as_ptr(),
            string_length: l.text.len() as u32,
            cluster_map: clusters.as_ptr(),
            text_position: line.start,
        };
        let x = origin_x + match l.base.state.alignment {
            DWRITE_TEXT_ALIGNMENT_CENTER => (l.max_width - line.width) * 0.5,
            DWRITE_TEXT_ALIGNMENT_TRAILING => l.max_width - line.width,
            _ => 0.0,
        };
        let hr = draw(
            renderer,
            context,
            x,
            origin_y + line.y + line.baseline,
            0,
            &run,
            &desc,
            l.effect,
        );
        if hr < 0 {
            return hr;
        }
    }
    S_OK
}

unsafe extern "system" fn layout_get_line_metrics(
    this: *mut c_void,
    metrics: *mut LineMetrics,
    count: u32,
    actual: *mut u32,
) -> HRESULT {
    let l = &*layout(this);
    if !actual.is_null() {
        *actual = l.lines.len() as u32;
    }
    if !metrics.is_null() {
        for (i, line) in l.lines.iter().take(count as usize).enumerate() {
            *metrics.add(i) = LineMetrics {
                length: line.end.saturating_sub(line.start),
                trailing_whitespace_length: line.trailing,
                newline_length: line.newline,
                height: line.height,
                baseline: line.baseline,
                is_trimmed: 0,
            };
        }
    }
    S_OK
}

unsafe extern "system" fn layout_get_metrics(this: *mut c_void, out: *mut TextMetrics) -> HRESULT {
    if out.is_null() {
        return E_INVALIDARG;
    }
    let l = &*layout(this);
    let width = l.lines.iter().map(|x| x.width).fold(0.0, f32::max);
    let height = l.lines.iter().map(|x| x.height).sum::<f32>();
    *out = TextMetrics {
        left: 0.0,
        top: 0.0,
        width,
        width_including_trailing_whitespace: l.lines.iter().map(|x| x.width).fold(0.0, f32::max),
        height: height.max(l.line_height),
        layout_width: l.max_width,
        layout_height: l.max_height,
        max_bidi_reordering_depth: 1,
        line_count: l.lines.len().max(1) as u32,
    };
    S_OK
}

unsafe extern "system" fn layout_get_overhang(this: *mut c_void, out: *mut OverhangMetrics) -> HRESULT {
    if out.is_null() {
        return E_INVALIDARG;
    }
    *out = OverhangMetrics { left: 0.0, top: 0.0, right: 0.0, bottom: 0.0 };
    S_OK
}

unsafe extern "system" fn layout_stub_metrics(_this: *mut c_void, _m: *mut c_void, _n: u32, count: *mut u32) -> HRESULT {
    if !count.is_null() { *count = 0; }
    S_OK
}

unsafe extern "system" fn layout_min_width(this: *mut c_void, out: *mut f32) -> HRESULT {
    if out.is_null() { return E_INVALIDARG; }
    let l = &*layout(this);
    *out = l.lines.iter().map(|x| x.width).fold(0.0, f32::max);
    S_OK
}

fn line_at(l: &TextLayout, y: f32) -> Option<usize> {
    l.lines.iter().position(|line| y < line.y + line.height).or_else(|| {
        if l.lines.is_empty() { None } else { Some(l.lines.len() - 1) }
    })
}

fn hit_widths(l: &TextLayout, line: usize) -> (f32, f32) {
    let line = &l.lines[line];
    (line.width, line.height)
}

unsafe extern "system" fn layout_hit_point(
    this: *mut c_void,
    x: f32,
    y: f32,
    trailing: *mut i32,
    inside: *mut i32,
    out: *mut HitTestMetrics,
) -> HRESULT {
    let l = &*layout(this);
    let Some(li) = line_at(l, y) else { return E_FAIL };
    let line = &l.lines[li];
    let (w, h) = hit_widths(l, li);
    let mut acc = 0.0;
    let mut pos = line.start;
    let mut trailing_hit = 0;
    for g in &l.glyphs[line.glyph_start..line.glyph_end] {
        if x < acc + g.advance * 0.5 {
            trailing_hit = 0;
            break;
        }
        pos = g.cluster + 1;
        trailing_hit = 1;
        acc += g.advance;
    }
    if !trailing.is_null() { *trailing = trailing_hit; }
    if !inside.is_null() { *inside = (x >= 0.0 && x < w) as i32; }
    if !out.is_null() {
        *out = HitTestMetrics {
            text_position: pos.min(line.end),
            length: 1,
            left: 0.0,
            top: line.y,
            width: g_width(l, line),
            height: h,
            bidi_level: l.base.state.reading_direction as u32,
            is_text: 1,
            is_trailing_hit: trailing_hit,
            is_inside: (x >= 0.0 && x < w) as i32,
        };
    }
    S_OK
}

fn g_width(_l: &TextLayout, line: &Line) -> f32 {
    line.width
}

unsafe extern "system" fn layout_hit_position(
    this: *mut c_void,
    position: u32,
    trailing: i32,
    x: *mut f32,
    y: *mut f32,
    out: *mut HitTestMetrics,
) -> HRESULT {
    let l = &*layout(this);
    let Some((li, line)) = l.lines.iter().enumerate().find(|(_, line)| position <= line.end) else {
        return E_FAIL;
    };
    let mut acc = 0.0;
    for g in &l.glyphs[line.glyph_start..line.glyph_end] {
        if g.cluster >= position {
            break;
        }
        acc += g.advance;
    }
    if !x.is_null() { *x = acc; }
    if !y.is_null() { *y = line.y + line.baseline; }
    if !out.is_null() {
        *out = HitTestMetrics {
            text_position: position.min(line.end),
            length: 1,
            left: acc,
            top: line.y,
            width: 1.0,
            height: line.height,
            bidi_level: l.base.state.reading_direction as u32,
            is_text: 1,
            is_trailing_hit: trailing,
            is_inside: 1,
        };
    }
    S_OK
}

unsafe extern "system" fn layout_hit_range(
    this: *mut c_void,
    _position: u32,
    _length: u32,
    _x: f32,
    _y: f32,
    metrics: *mut HitTestMetrics,
    max: u32,
    actual: *mut u32,
) -> HRESULT {
    if !actual.is_null() { *actual = 0; }
    if !metrics.is_null() && max > 0 {
        let l = &*layout(this);
        *metrics = HitTestMetrics {
            text_position: 0,
            length: l.text.len() as u32,
            left: 0.0,
            top: 0.0,
            width: l.max_width,
            height: l.max_height,
            bidi_level: l.base.state.reading_direction as u32,
            is_text: 1,
            is_trailing_hit: 0,
            is_inside: 1,
        };
        if !actual.is_null() { *actual = 1; }
    }
    S_OK
}
