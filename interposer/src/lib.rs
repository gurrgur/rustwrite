//! FreeType interposer: preload this library and TrueType glyphs that
//! programs render through FreeType come out of rustwrite instead.
//!
//! ```sh
//! LD_PRELOAD=/usr/lib/rustwrite/librustwrite.so gnome-text-editor
//! ```
//!
//! The wrappers keep FreeType in charge of everything but pixels: faces,
//! sizes, glyph loading, metrics and advances all come from the real
//! library. Only `FT_Render_Glyph` (and loads that ask to render) is
//! answered differently, and only for grayscale and horizontal-LCD
//! requests on TrueType outlines at plain sizes. Everything else passes
//! through untouched.
//!
//! Environment:
//! - `RUSTWRITE_DISABLE=1`: pass everything through.
//! - `RUSTWRITE_GRAYSCALE=0`: leave grayscale requests to FreeType.
//! - `RUSTWRITE_LCD=0`: leave LCD requests to FreeType.
//! - `RUSTWRITE_SNAP_Y=0`: keep fractional vertical positions in grayscale
//!   (Direct2D snaps runs to whole rows; that is the default).
//! - `RUSTWRITE_LOG=1`: report interceptions on stderr.

#![allow(non_camel_case_types, non_snake_case, clippy::missing_safety_doc)]

mod ft;

use ft::*;
use std::collections::HashMap;
use std::ffi::{c_char, c_int, c_long, c_uint, c_void, CStr};
use std::sync::{Arc, Mutex, OnceLock};

use dwritecore::font::FontData;

// ---- configuration -------------------------------------------------------

struct Config {
    disabled: bool,
    grayscale: bool,
    lcd: bool,
    snap_y: bool,
    log: bool,
}

fn config() -> &'static Config {
    static C: OnceLock<Config> = OnceLock::new();
    C.get_or_init(|| {
        let flag = |name: &str, default: bool| match std::env::var(name).as_deref() {
            Ok("0") | Ok("false") | Ok("no") => false,
            Ok(_) => true,
            Err(_) => default,
        };
        Config {
            disabled: flag("RUSTWRITE_DISABLE", false),
            grayscale: flag("RUSTWRITE_GRAYSCALE", true),
            lcd: flag("RUSTWRITE_LCD", true),
            snap_y: flag("RUSTWRITE_SNAP_Y", true),
            log: flag("RUSTWRITE_LOG", false),
        }
    })
}

macro_rules! log {
    ($($t:tt)*) => {
        if config().log {
            eprintln!("rustwrite: {}", format!($($t)*));
        }
    };
}

// ---- real FreeType entry points ----------------------------------------

/// Looks a symbol up past this library, caching the address.
macro_rules! real {
    ($name:literal, $ty:ty) => {{
        static P: OnceLock<usize> = OnceLock::new();
        let p = *P.get_or_init(|| unsafe {
            libc::dlsym(libc::RTLD_NEXT, concat!($name, "\0").as_ptr().cast()) as usize
        });
        if p == 0 {
            None
        } else {
            Some(unsafe { std::mem::transmute::<usize, $ty>(p) })
        }
    }};
}

// ---- state ----------------------------------------------------------------

/// What we know about a face FreeType opened.
struct FaceInfo {
    data: Option<Arc<FontData>>,
    boxes: HashMap<(FT_Fixed, u16), Option<FT_BBox>>,
    /// FT_Set_Transform: whether the matrix is the identity, and the delta.
    matrix_identity: bool,
    delta: (c_long, c_long),
}

/// Per glyph slot, keyed by the address of its outline.
#[derive(Default, Clone, Copy)]
struct SlotInfo {
    load_flags: i32,
    ink_box: Option<FT_BBox>,
    /// Translation applied by the program since the load, 26.6.
    dx: c_long,
    dy: c_long,
    /// The program changed the outline in a way we cannot reproduce.
    dirty: bool,
}

fn faces() -> &'static Mutex<HashMap<usize, FaceInfo>> {
    static F: OnceLock<Mutex<HashMap<usize, FaceInfo>>> = OnceLock::new();
    F.get_or_init(|| Mutex::new(HashMap::new()))
}

fn slots() -> &'static Mutex<HashMap<usize, SlotInfo>> {
    static S: OnceLock<Mutex<HashMap<usize, SlotInfo>>> = OnceLock::new();
    S.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Font files shared by every face opened on them.
fn file_cache() -> &'static Mutex<HashMap<String, Arc<Vec<u8>>>> {
    static C: OnceLock<Mutex<HashMap<String, Arc<Vec<u8>>>>> = OnceLock::new();
    C.get_or_init(|| Mutex::new(HashMap::new()))
}

fn load_file(path: &str) -> Option<Arc<Vec<u8>>> {
    if let Some(b) = file_cache().lock().unwrap().get(path) {
        return Some(b.clone());
    }
    let bytes = Arc::new(std::fs::read(path).ok()?);
    file_cache().lock().unwrap().insert(path.to_string(), bytes.clone());
    Some(bytes)
}

/// Builds our view of a face if rustwrite can draw it: a TrueType-outline
/// face that is not a variation instance.
fn font_data(bytes: Arc<Vec<u8>>, index: c_long) -> Option<Arc<FontData>> {
    if index < 0 || (index >> 16) != 0 {
        return None;
    }
    let data = FontData { bytes, index: index as u32, simulations: 0 };
    data.table(b"glyf")?;
    data.table(b"loca")?;
    if data.face()?.is_variable() {
        return None;
    }
    Some(Arc::new(data))
}

unsafe fn register(face: FT_Face, data: Option<Arc<FontData>>) {
    if face.is_null() {
        return;
    }
    if let Some(d) = &data {
        log!("tracking face {:p} ({} bytes, index {})", face, d.bytes.len(), d.index);
    }
    faces().lock().unwrap().insert(face as usize, FaceInfo {
        data,
        boxes: HashMap::new(),
        matrix_identity: true,
        delta: (0, 0),
    });
}

// ---- face lifetime -------------------------------------------------------

#[no_mangle]
pub unsafe extern "C" fn FT_New_Face(library: FT_Library, path: *const c_char, index: c_long, aface: *mut FT_Face) -> FT_Error {
    let Some(real) = real!("FT_New_Face", unsafe extern "C" fn(FT_Library, *const c_char, c_long, *mut FT_Face) -> FT_Error) else {
        return FT_ERR_UNIMPLEMENTED;
    };
    let err = real(library, path, index, aface);
    if err == 0 && !path.is_null() && !aface.is_null() && !config().disabled {
        let data = CStr::from_ptr(path).to_str().ok().and_then(load_file).and_then(|b| font_data(b, index));
        register(*aface, data);
    }
    err
}

#[no_mangle]
pub unsafe extern "C" fn FT_New_Memory_Face(library: FT_Library, base: *const u8, size: c_long, index: c_long, aface: *mut FT_Face) -> FT_Error {
    let Some(real) = real!("FT_New_Memory_Face", unsafe extern "C" fn(FT_Library, *const u8, c_long, c_long, *mut FT_Face) -> FT_Error) else {
        return FT_ERR_UNIMPLEMENTED;
    };
    let err = real(library, base, size, index, aface);
    if err == 0 && !base.is_null() && size > 0 && !aface.is_null() && !config().disabled {
        let bytes = Arc::new(std::slice::from_raw_parts(base, size as usize).to_vec());
        register(*aface, font_data(bytes, index));
    }
    err
}

#[no_mangle]
pub unsafe extern "C" fn FT_Open_Face(library: FT_Library, args: *const FT_Open_Args, index: c_long, aface: *mut FT_Face) -> FT_Error {
    let Some(real) = real!("FT_Open_Face", unsafe extern "C" fn(FT_Library, *const FT_Open_Args, c_long, *mut FT_Face) -> FT_Error) else {
        return FT_ERR_UNIMPLEMENTED;
    };
    let err = real(library, args, index, aface);
    if err == 0 && !args.is_null() && !aface.is_null() && !config().disabled {
        let a = &*args;
        let bytes = if a.flags & FT_OPEN_MEMORY != 0 && !a.memory_base.is_null() && a.memory_size > 0 {
            Some(Arc::new(std::slice::from_raw_parts(a.memory_base, a.memory_size as usize).to_vec()))
        } else if a.flags & FT_OPEN_PATHNAME != 0 && !a.pathname.is_null() {
            CStr::from_ptr(a.pathname).to_str().ok().and_then(load_file)
        } else {
            // Custom streams: leave to FreeType.
            None
        };
        register(*aface, bytes.and_then(|b| font_data(b, index)));
    }
    err
}

#[no_mangle]
pub unsafe extern "C" fn FT_Done_Face(face: FT_Face) -> FT_Error {
    let Some(real) = real!("FT_Done_Face", unsafe extern "C" fn(FT_Face) -> FT_Error) else {
        return FT_ERR_UNIMPLEMENTED;
    };
    // A referenced face survives this call, but forgetting it only means
    // its glyphs go back to FreeType; reused addresses get re-registered.
    if !face.is_null() {
        faces().lock().unwrap().remove(&(face as usize));
        let mut slot = (*face).glyph;
        let mut slots = slots().lock().unwrap();
        while !slot.is_null() {
            slots.remove(&(std::ptr::addr_of!((*slot).outline) as usize));
            slot = (*slot).next;
        }
    }
    real(face)
}

#[no_mangle]
pub unsafe extern "C" fn FT_Set_Transform(face: FT_Face, matrix: *const FT_Matrix, delta: *const FT_Vector) {
    if let Some(real) = real!("FT_Set_Transform", unsafe extern "C" fn(FT_Face, *const FT_Matrix, *const FT_Vector)) {
        real(face, matrix, delta);
    }
    if face.is_null() {
        return;
    }
    let identity = matrix.is_null() || near_identity(&*matrix);
    let d = if delta.is_null() { (0, 0) } else { ((*delta).x, (*delta).y) };
    if !matrix.is_null() {
        let m = &*matrix;
        log!("transform {} {} {} {} delta {:?}", m.xx, m.xy, m.yx, m.yy, d);
    }
    if let Some(info) = faces().lock().unwrap().get_mut(&(face as usize)) {
        info.matrix_identity = identity;
        info.delta = d;
    }
}

/// cairo hands over its unit matrix as 65535/65536, so allow a few units of
/// rounding noise.
fn near_identity(m: &FT_Matrix) -> bool {
    let close = |v: FT_Fixed, want: FT_Fixed| (v - want).abs() <= 4;
    close(m.xx, 0x10000) && close(m.yy, 0x10000) && close(m.xy, 0) && close(m.yx, 0)
}

// ---- outline changes made by the program --------------------------------

unsafe fn slot_outline_key(outline: *const FT_Outline) -> usize {
    outline as usize
}

fn mark_dirty(outline: usize) {
    if let Some(s) = slots().lock().unwrap().get_mut(&outline) {
        s.dirty = true;
    }
}

// Skia sizes its glyph image from the outline CBox, not slot.metrics.
#[no_mangle]
pub unsafe extern "C" fn FT_Outline_Get_CBox(outline: *const FT_Outline, bbox: *mut FT_BBox) {
    let Some(real) = real!("FT_Outline_Get_CBox", unsafe extern "C" fn(*const FT_Outline, *mut FT_BBox)) else {
        return;
    };
    real(outline, bbox);
    if config().disabled || outline.is_null() || bbox.is_null() || (*outline).n_points == 0 {
        return;
    }
    let Some(info) = slots().lock().unwrap().get(&slot_outline_key(outline)).copied() else { return };
    if let Some(ink) = info.ink_box.filter(|_| !info.dirty) {
        (*bbox).include(FT_BBox {
            x_min: ink.x_min + info.dx,
            y_min: ink.y_min + info.dy,
            x_max: ink.x_max + info.dx,
            y_max: ink.y_max + info.dy,
        });
    }
}

#[no_mangle]
pub unsafe extern "C" fn FT_Outline_Translate(outline: *const FT_Outline, x: FT_Pos, y: FT_Pos) {
    if let Some(real) = real!("FT_Outline_Translate", unsafe extern "C" fn(*const FT_Outline, FT_Pos, FT_Pos)) {
        real(outline, x, y);
    }
    if let Some(s) = slots().lock().unwrap().get_mut(&slot_outline_key(outline)) {
        s.dx += x;
        s.dy += y;
    }
}

#[no_mangle]
pub unsafe extern "C" fn FT_Outline_Transform(outline: *const FT_Outline, matrix: *const FT_Matrix) {
    if let Some(real) = real!("FT_Outline_Transform", unsafe extern "C" fn(*const FT_Outline, *const FT_Matrix)) {
        real(outline, matrix);
    }
    if matrix.is_null() || !near_identity(&*matrix) {
        mark_dirty(slot_outline_key(outline));
    }
}

#[no_mangle]
pub unsafe extern "C" fn FT_Outline_Embolden(outline: *mut FT_Outline, strength: FT_Pos) -> FT_Error {
    mark_dirty(slot_outline_key(outline));
    match real!("FT_Outline_Embolden", unsafe extern "C" fn(*mut FT_Outline, FT_Pos) -> FT_Error) {
        Some(real) => real(outline, strength),
        None => FT_ERR_UNIMPLEMENTED,
    }
}

#[no_mangle]
pub unsafe extern "C" fn FT_Outline_EmboldenXY(outline: *mut FT_Outline, xs: FT_Pos, ys: FT_Pos) -> FT_Error {
    mark_dirty(slot_outline_key(outline));
    match real!("FT_Outline_EmboldenXY", unsafe extern "C" fn(*mut FT_Outline, FT_Pos, FT_Pos) -> FT_Error) {
        Some(real) => real(outline, xs, ys),
        None => FT_ERR_UNIMPLEMENTED,
    }
}

#[no_mangle]
pub unsafe extern "C" fn FT_GlyphSlot_Embolden(slot: FT_GlyphSlot) {
    if !slot.is_null() {
        mark_dirty(std::ptr::addr_of!((*slot).outline) as usize);
    }
    if let Some(real) = real!("FT_GlyphSlot_Embolden", unsafe extern "C" fn(FT_GlyphSlot)) {
        real(slot);
    }
}

#[no_mangle]
pub unsafe extern "C" fn FT_GlyphSlot_Oblique(slot: FT_GlyphSlot) {
    if !slot.is_null() {
        mark_dirty(std::ptr::addr_of!((*slot).outline) as usize);
    }
    if let Some(real) = real!("FT_GlyphSlot_Oblique", unsafe extern "C" fn(FT_GlyphSlot)) {
        real(slot);
    }
}

// ---- loading and rendering ----------------------------------------------

#[no_mangle]
pub unsafe extern "C" fn FT_Load_Glyph(face: FT_Face, glyph: c_uint, flags: i32) -> FT_Error {
    let Some(real) = real!("FT_Load_Glyph", unsafe extern "C" fn(FT_Face, c_uint, i32) -> FT_Error) else {
        return FT_ERR_UNIMPLEMENTED;
    };
    if config().disabled || face.is_null() || !tracked(face) {
        return real(face, glyph, flags);
    }
    // FreeType may query the old outline's address while loading the new glyph.
    let slot = (*face).glyph;
    if !slot.is_null() {
        slots().lock().unwrap().remove(&(std::ptr::addr_of!((*slot).outline) as usize));
    }
    // Load without rendering so we can render ourselves.
    let err = real(face, glyph, flags & !FT_LOAD_RENDER);
    if err != 0 {
        return err;
    }
    let slot = (*face).glyph;
    if !slot.is_null() {
        let key = std::ptr::addr_of!((*slot).outline) as usize;
        let ink_box = widen_metrics(slot, flags);
        slots().lock().unwrap().insert(key, SlotInfo { load_flags: flags, ink_box, ..Default::default() });
        if flags & FT_LOAD_RENDER != 0 {
            let mode = if flags & FT_LOAD_MONOCHROME != 0 { FT_RENDER_MODE_MONO } else { (flags >> 16) & 15 };
            return FT_Render_Glyph(slot, mode as c_int);
        }
    }
    err
}

#[no_mangle]
pub unsafe extern "C" fn FT_Load_Char(face: FT_Face, charcode: c_ulong_t, flags: i32) -> FT_Error {
    let Some(real) = real!("FT_Load_Char", unsafe extern "C" fn(FT_Face, c_ulong_t, i32) -> FT_Error) else {
        return FT_ERR_UNIMPLEMENTED;
    };
    if config().disabled || face.is_null() || !tracked(face) {
        return real(face, charcode, flags);
    }
    let Some(index) = real!("FT_Get_Char_Index", unsafe extern "C" fn(FT_Face, c_ulong_t) -> c_uint) else {
        return real(face, charcode, flags);
    };
    let glyph = index(face, charcode);
    FT_Load_Glyph(face, glyph, flags)
}

/// Bound both replacement modes; the render mode can differ from the load target.
fn our_box(face: FT_Face, scale: FT_Fixed, data: &FontData, glyph: u16, em_px: f32) -> Option<FT_BBox> {
    let key = (scale, glyph);
    if let Some(&cached) = faces().lock().unwrap().get(&(face as usize))?.boxes.get(&key) {
        return cached;
    }
    let cfg = config();
    let mut bounds: Option<FT_BBox> = None;
    for (clear_type, enabled) in [(false, cfg.grayscale), (true, cfg.lcd)] {
        if !enabled {
            continue;
        }
        let mask = dwritecore::render::render_glyph(data, glyph, em_px, clear_type, 0.0, 0.0);
        if mask.is_empty() {
            continue;
        }
        let ink = FT_BBox {
            x_min: (mask.left as FT_Pos - 1) * 64,
            x_max: (mask.left + mask.width) as FT_Pos * 64 + 64,
            y_min: -(mask.top + mask.height) as FT_Pos * 64 - 64,
            y_max: (1 - mask.top as FT_Pos) * 64,
        };
        bounds.get_or_insert(ink).include(ink);
    }
    let mut faces = faces().lock().unwrap();
    let boxes = &mut faces.get_mut(&(face as usize))?.boxes;
    if boxes.len() >= 4096 {
        boxes.clear();
    }
    boxes.insert(key, bounds);
    bounds
}

/// Programs size glyph caches from the ink box FreeType reports after a
/// load (GTK 4's renderer copies only that rectangle), so grow it to hold
/// what we will draw, plus a pixel of slack for subpixel placement.
/// Advances are left alone.
unsafe fn widen_metrics(slot: FT_GlyphSlot, flags: i32) -> Option<FT_BBox> {
    let s = &mut *slot;
    if s.format != FT_GLYPH_FORMAT_OUTLINE || s.face.is_null() || flags & (FT_LOAD_NO_SCALE | FT_LOAD_VERTICAL_LAYOUT) != 0 {
        return None;
    }
    let face = s.face;
    let (data, (dx, dy)) = {
        let faces = faces().lock().unwrap();
        let info = faces.get(&(face as usize)).filter(|info| info.matrix_identity)?;
        (info.data.clone()?, info.delta)
    };
    let size = (*face).size.as_ref()?;
    let m = &size.metrics;
    if m.x_scale != m.y_scale || m.y_scale <= 0 {
        return None;
    }
    let em_px = (m.y_scale as f64 * (*face).units_per_EM as f64 / 65536.0 / 64.0) as f32;
    if !(1.0..=512.0).contains(&em_px) {
        return None;
    }
    let glyph = u16::try_from(s.glyph_index).ok()?;
    let ink = our_box(face, m.y_scale, &data, glyph, em_px)?;
    let gm = &mut s.metrics;
    let x0 = gm.hori_bearing_x.min(ink.x_min);
    let x1 = (gm.hori_bearing_x + gm.width).max(ink.x_max);
    let y1 = gm.hori_bearing_y.max(ink.y_max);
    let y0 = (gm.hori_bearing_y - gm.height).min(ink.y_min);
    if (x0, x1, y0, y1) != (gm.hori_bearing_x, gm.hori_bearing_x + gm.width, gm.hori_bearing_y - gm.height, gm.hori_bearing_y) {
        log!(
            "glyph {} ink box ({}, {}, {}, {}) -> ({}, {}, {}, {}) /64",
            glyph,
            gm.hori_bearing_x,
            gm.hori_bearing_y - gm.height,
            gm.hori_bearing_x + gm.width,
            gm.hori_bearing_y,
            x0,
            y0,
            x1,
            y1
        );
    }
    gm.hori_bearing_x = x0;
    gm.width = x1 - x0;
    gm.hori_bearing_y = y1;
    gm.height = y1 - y0;
    Some(FT_BBox {
        x_min: ink.x_min + dx,
        x_max: ink.x_max + dx,
        y_min: ink.y_min + dy,
        y_max: ink.y_max + dy,
    })
}

fn tracked(face: FT_Face) -> bool {
    faces().lock().unwrap().get(&(face as usize)).is_some_and(|f| f.data.is_some())
}

#[no_mangle]
pub unsafe extern "C" fn FT_Render_Glyph(slot: FT_GlyphSlot, mode: c_int) -> FT_Error {
    let Some(real) = real!("FT_Render_Glyph", unsafe extern "C" fn(FT_GlyphSlot, c_int) -> FT_Error) else {
        return FT_ERR_UNIMPLEMENTED;
    };
    if config().disabled || slot.is_null() {
        return real(slot, mode);
    }
    let job = prepare(slot, mode);
    // Only the caller needs the expanded box. FreeType's renderer also queries
    // the CBox internally and must see the original outline bounds.
    let key = std::ptr::addr_of!((*slot).outline) as usize;
    let info = slots().lock().unwrap().remove(&key);
    let err = match job {
        Some(job) => render(slot, mode, job, real),
        None => real(slot, mode),
    };
    if let Some(info) = info.filter(|_| err != 0 && (*slot).format == FT_GLYPH_FORMAT_OUTLINE) {
        slots().lock().unwrap().insert(key, info);
    }
    err
}

/// Everything needed to draw one glyph ourselves.
struct Job {
    data: Arc<FontData>,
    glyph: u16,
    em_px: f32,
    clear_type: bool,
    x: f32,
    y: f32,
}

/// Decides whether we draw this request, and gathers what we need.
unsafe fn prepare(slot: FT_GlyphSlot, mode: c_int) -> Option<Job> {
    let cfg = config();
    if cfg.disabled || slot.is_null() {
        return None;
    }
    let clear_type = match mode {
        FT_RENDER_MODE_NORMAL | FT_RENDER_MODE_LIGHT if cfg.grayscale => false,
        FT_RENDER_MODE_LCD if cfg.lcd => true,
        _ => return None,
    };
    let s = &*slot;
    if s.format != FT_GLYPH_FORMAT_OUTLINE || s.face.is_null() {
        log!("skip: format {:#x}", s.format);
        return None;
    }
    let face = s.face;
    let (data, delta) = {
        let faces = faces().lock().unwrap();
        let info = faces.get(&(face as usize))?;
        if !info.matrix_identity {
            log!("skip: face transform");
            return None;
        }
        (info.data.clone()?, info.delta)
    };
    let Some(info) = slots().lock().unwrap().get(&(std::ptr::addr_of!(s.outline) as usize)).copied() else {
        log!("skip: slot not loaded through us");
        return None;
    };
    if info.dirty || info.load_flags & (FT_LOAD_NO_SCALE | FT_LOAD_VERTICAL_LAYOUT) != 0 {
        log!("skip: dirty {} flags {:#x}", info.dirty, info.load_flags);
        return None;
    }
    let size = (*face).size;
    if size.is_null() {
        return None;
    }
    let m = &(*size).metrics;
    if m.x_scale != m.y_scale || m.y_scale <= 0 {
        log!("skip: scales {} {}", m.x_scale, m.y_scale);
        return None;
    }
    let upem = (*face).units_per_EM as f64;
    let em_px = (m.y_scale as f64 * upem / 65536.0 / 64.0) as f32;
    if !(1.0..=512.0).contains(&em_px) {
        return None;
    }
    let glyph = u16::try_from(s.glyph_index).ok()?;
    // FreeType's y grows up, ours down.
    let x = (info.dx + delta.0) as f32 / 64.0;
    let mut y = -((info.dy + delta.1) as f32) / 64.0;
    if !clear_type && cfg.snap_y {
        // Direct2D places runs on whole rows.
        y = y.round();
    }
    Some(Job { data, glyph, em_px, clear_type, x, y })
}

unsafe fn render(
    slot: FT_GlyphSlot,
    mode: c_int,
    job: Job,
    real: unsafe extern "C" fn(FT_GlyphSlot, c_int) -> FT_Error,
) -> FT_Error {
    let mask = dwritecore::render::render_glyph(&job.data, job.glyph, job.em_px, job.clear_type, job.x, job.y);
    // Let FreeType render first: it leaves the slot in its rendered state
    // and owning a bitmap buffer allocated by its own allocator, which we
    // then resize and fill. The slot then frees it as usual.
    let err = real(slot, mode);
    if err != 0 {
        return err;
    }
    let s = &mut *slot;
    if mask.is_empty() {
        s.bitmap.rows = 0;
        s.bitmap.width = 0;
        return 0;
    }
    let (w, h) = (mask.width as usize, mask.height as usize);
    let (width, pixel_mode) = if job.clear_type { (w * 3, FT_PIXEL_MODE_LCD) } else { (w, FT_PIXEL_MODE_GRAY) };
    let pitch = (width + 3) & !3;
    let old = s.bitmap.rows as usize * s.bitmap.pitch.unsigned_abs() as usize;
    let new = pitch * h;
    if s.bitmap.buffer.is_null() || old == 0 {
        // FreeType drew nothing and owns no buffer; keep its (empty) answer
        // rather than hand the slot memory it would not free.
        log!("glyph {} empty in FreeType, left alone", job.glyph);
        return 0;
    }
    let memory = *(s.library as *const *mut FT_MemoryRec);
    let buffer = if memory.is_null() {
        std::ptr::null_mut()
    } else {
        ((*memory).realloc)(memory, old as c_long, new as c_long, s.bitmap.buffer.cast()) as *mut u8
    };
    if buffer.is_null() {
        return 0;
    }
    let out = std::slice::from_raw_parts_mut(buffer, new);
    let c = mask.channels as usize;
    for y in 0..h {
        let row = &mut out[y * pitch..(y + 1) * pitch];
        row.fill(0);
        let src = &mask.data[y * w * c..(y + 1) * w * c];
        if job.clear_type {
            row[..w * 3].copy_from_slice(src);
        } else {
            row[..w].copy_from_slice(src);
        }
    }
    s.bitmap.buffer = buffer;
    s.bitmap.rows = h as c_uint;
    s.bitmap.width = width as c_uint;
    s.bitmap.pitch = pitch as c_int;
    s.bitmap.pixel_mode = pixel_mode;
    s.bitmap.num_grays = 256;
    s.bitmap_left = mask.left;
    s.bitmap_top = -mask.top;
    log!(
        "glyph {} at {:.2} px {} -> {}x{} at ({}, {})",
        job.glyph,
        job.em_px,
        if job.clear_type { "lcd" } else { "gray" },
        w,
        h,
        mask.left,
        -mask.top
    );
    0
}

#[allow(dead_code)]
fn _unused(_: *mut c_void) {}
