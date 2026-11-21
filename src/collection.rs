//! System font collection, families and fonts, backed by fontconfig.

use crate::com::*;
use crate::face::{create_face, DWriteFontMetrics, FontFace};
use crate::font::{FontData, Metrics};
use crate::fontfile::create_file_path;
use crate::guid::*;
use crate::strings::{one, LocalizedStrings};
use fontconfig::{list_fonts, Fontconfig, ObjectSet, Pattern};
use std::collections::HashMap;
use std::ffi::{c_void, CStr};
use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

pub const DWRITE_FONT_WEIGHT_NORMAL: i32 = 400;
pub const DWRITE_FONT_STRETCH_NORMAL: i32 = 5;
pub const DWRITE_FONT_STYLE_NORMAL: i32 = 0;
pub const DWRITE_FONT_STYLE_OBLIQUE: i32 = 1;
pub const DWRITE_FONT_STYLE_ITALIC: i32 = 2;

#[derive(Clone, Debug)]
pub struct FontEntry {
    pub path: PathBuf,
    pub index: u32,
    pub family: String,
    pub style: String,
    pub weight: i32,
    pub stretch: i32,
    pub slant: i32,
}

impl FontEntry {
    pub fn data(&self) -> Option<FontData> {
        let bytes = std::fs::read(&self.path).ok()?;
        Some(FontData {
            bytes: Arc::new(bytes),
            index: self.index,
            simulations: 0,
        })
    }

    pub fn metrics(&self) -> Metrics {
        self.data().map(|d| d.metrics()).unwrap_or_default()
    }

    pub fn has_character(&self, ch: char) -> bool {
        self.data().map(|d| d.has_character(ch)).unwrap_or(false)
    }
}

#[derive(Clone, Debug)]
pub struct FamilyData {
    pub name: String,
    pub fonts: Vec<FontEntry>,
}

pub struct SystemData {
    pub families: Vec<FamilyData>,
    pub by_name: HashMap<String, usize>,
}

static SYSTEM: OnceLock<Arc<SystemData>> = OnceLock::new();

pub fn system_data() -> Arc<SystemData> {
    SYSTEM
        .get_or_init(|| Arc::new(load_system()))
        .clone()
}

fn fc_const(name: &'static [u8]) -> &'static CStr {
    CStr::from_bytes_with_nul(name).unwrap()
}

fn load_system() -> SystemData {
    let mut families: Vec<FamilyData> = Vec::new();
    let mut by_name: HashMap<String, usize> = HashMap::new();
    let Some(fc) = Fontconfig::new() else {
        return SystemData { families, by_name };
    };
    let mut pattern = Pattern::new(&fc);
    // fontconfig's Rust wrapper has no add_bool, and an integer here earns a
    // warning because the object is BOOL-valued.
    unsafe extern "C" {
        fn FcPatternAddBool(
            pattern: *mut c_void,
            object: *const libc::c_char,
            value: i32,
        ) -> i32;
    }
    unsafe {
        FcPatternAddBool(pattern.as_mut_ptr().cast(), fc_const(b"outline\0").as_ptr(), 1);
    }
    let mut objects = ObjectSet::new(&fc);
    for name in [
        b"file\0".as_slice(),
        b"index\0",
        b"family\0",
        b"style\0",
        b"weight\0",
        b"slant\0",
        b"width\0",
    ] {
        objects.add(fc_const(name));
    }
    let set = list_fonts(&pattern, Some(&objects));
    for font in set.iter() {
        let Some(path) = font.filename() else { continue };
        let Some(family) = font.get_string(fc_const(b"family\0")) else {
            continue;
        };
        let family = family.split(',').next().unwrap_or(family).trim().to_string();
        if family.is_empty() {
            continue;
        }
        let style = font
            .get_string(fc_const(b"style\0"))
            .unwrap_or("Regular")
            .to_string();
        let weight = map_weight(font.get_int(fc_const(b"weight\0")).unwrap_or(80));
        let stretch = map_stretch(font.get_int(fc_const(b"width\0")).unwrap_or(100));
        let slant = match font.slant().unwrap_or(0) {
            0 => DWRITE_FONT_STYLE_NORMAL,
            100 => DWRITE_FONT_STYLE_ITALIC,
            _ => DWRITE_FONT_STYLE_OBLIQUE,
        };
        let entry = FontEntry {
            path: PathBuf::from(path),
            index: font.face_index().unwrap_or(0).max(0) as u32,
            family: family.clone(),
            style,
            weight,
            stretch,
            slant,
        };
        let key = family.to_ascii_lowercase();
        let idx = *by_name.entry(key).or_insert_with(|| {
            families.push(FamilyData {
                name: family.clone(),
                fonts: Vec::new(),
            });
            families.len() - 1
        });
        families[idx].fonts.push(entry);
    }
    for f in &mut families {
        f.fonts.sort_by_key(|e| (e.weight, e.slant, e.stretch));
    }
    SystemData { families, by_name }
}

fn map_weight(fc: i32) -> i32 {
    // fontconfig and DirectWrite use the same OpenType weight scale, but
    // fontconfig also has the legacy 80/200/210 names.
    match fc {
        0..=90 => 100,
        91..=130 => 200,
        131..=180 => 300,
        181..=250 => 350,
        251..=349 => 400,
        350..=450 => 400,
        451..=550 => 500,
        551..=650 => 600,
        651..=750 => 700,
        751..=850 => 800,
        _ => 900,
    }
}

fn map_stretch(fc: i32) -> i32 {
    match fc {
        ..=50 => 1,
        51..=62 => 2,
        63..=75 => 3,
        76..=87 => 4,
        88..=112 => 5,
        113..=125 => 6,
        126..=150 => 7,
        151..=175 => 8,
        _ => 9,
    }
}

// ---------------------------------------------------------------------------
// Collection
// ---------------------------------------------------------------------------

static COLLECTION_VT: OnceLock<Vec<usize>> = OnceLock::new();

fn collection_vt() -> &'static [usize] {
    COLLECTION_VT.get_or_init(|| {
        vtable::<8>(|s| {
            s[0] = collection_qi as usize;
            s[1] = collection_add_ref as usize;
            s[2] = collection_release as usize;
            s[3] = collection_count as usize;
            s[4] = collection_family as usize;
            s[5] = collection_find as usize;
            s[6] = collection_from_face as usize;
        })
    })
}

#[repr(C)]
pub struct Collection {
    pub header: Header,
    pub data: Arc<SystemData>,
}

pub fn create_collection() -> *mut c_void {
    Box::into_raw(Box::new(Collection {
        header: Header::new(collection_vt()),
        data: system_data(),
    }))
    .cast()
}

unsafe fn collection_ptr(this: *mut c_void) -> *mut Collection {
    this.cast()
}

unsafe extern "system" fn collection_qi(
    this: *mut c_void,
    iid: *const Guid,
    out: *mut *mut c_void,
) -> HRESULT {
    if iid_is(iid, &IID_IUNKNOWN) || iid_is(iid, &IID_IDWRITE_FONT_COLLECTION) {
        add_ref(as_header(collection_ptr(this)));
        set_out(out, this);
        S_OK
    } else {
        E_NOINTERFACE
    }
}

unsafe extern "system" fn collection_add_ref(this: *mut c_void) -> u32 {
    add_ref(as_header(collection_ptr(this)))
}

unsafe extern "system" fn collection_release(this: *mut c_void) -> u32 {
    release(collection_ptr(this), as_header(collection_ptr(this)))
}

unsafe extern "system" fn collection_count(this: *mut c_void) -> u32 {
    let c = &*collection_ptr(this);
    c.data.families.len() as u32
}

unsafe extern "system" fn collection_family(
    this: *mut c_void,
    index: u32,
    out: *mut *mut c_void,
) -> HRESULT {
    let c = &*collection_ptr(this);
    let Some(family) = c.data.families.get(index as usize) else {
        return E_INVALIDARG;
    };
    set_out(out, create_family(this, family.clone()));
    S_OK
}

unsafe extern "system" fn collection_find(
    this: *mut c_void,
    name: *const u16,
    index: *mut u32,
    exists: *mut i32,
) -> HRESULT {
    let c = &*collection_ptr(this);
    let wanted = wide_str(name).unwrap_or_default().to_ascii_lowercase();
    let found = c.data.by_name.get(&wanted).copied();
    if !index.is_null() {
        *index = found.unwrap_or(0) as u32;
    }
    if !exists.is_null() {
        *exists = found.is_some() as i32;
    }
    S_OK
}

unsafe extern "system" fn collection_from_face(
    _this: *mut c_void,
    face: *mut c_void,
    out: *mut *mut c_void,
) -> HRESULT {
    if face.is_null() {
        return E_INVALIDARG;
    }
    if !out.is_null() {
        *out = std::ptr::null_mut();
    }
    E_NOTIMPL
}

// ---------------------------------------------------------------------------
// Family
// ---------------------------------------------------------------------------

static FAMILY_VT: OnceLock<Vec<usize>> = OnceLock::new();

fn family_vt() -> &'static [usize] {
    FAMILY_VT.get_or_init(|| {
        vtable::<9>(|s| {
            s[0] = family_qi as usize;
            s[1] = family_add_ref as usize;
            s[2] = family_release as usize;
            s[3] = family_get_collection as usize;
            s[4] = family_count as usize;
            s[5] = family_font as usize;
            s[6] = family_names as usize;
            s[7] = family_first_matching as usize;
            s[8] = family_matching as usize;
        })
    })
}

#[repr(C)]
pub struct FontFamily {
    pub header: Header,
    pub collection: *mut c_void,
    pub data: FamilyData,
}

unsafe fn family_ptr(this: *mut c_void) -> *mut FontFamily {
    this.cast()
}

fn create_family(collection: *mut c_void, data: FamilyData) -> *mut c_void {
    unsafe {
        let vt = *collection.cast::<*const usize>();
        let add: unsafe extern "system" fn(*mut c_void) -> u32 = std::mem::transmute(*vt.add(1));
        add(collection);
    }
    Box::into_raw(Box::new(FontFamily {
        header: Header::new(family_vt()),
        collection,
        data,
    }))
    .cast()
}

impl Drop for FontFamily {
    fn drop(&mut self) {
        unsafe {
            let vt = *self.collection.cast::<*const usize>();
            let release: unsafe extern "system" fn(*mut c_void) -> u32 =
                std::mem::transmute(*vt.add(2));
            release(self.collection);
        }
    }
}

unsafe extern "system" fn family_qi(
    this: *mut c_void,
    iid: *const Guid,
    out: *mut *mut c_void,
) -> HRESULT {
    if iid_is(iid, &IID_IUNKNOWN)
        || iid_is(iid, &IID_IDWRITE_FONT_FAMILY)
        || iid_is(iid, &IID_IDWRITE_FONT_LIST)
    {
        add_ref(as_header(family_ptr(this)));
        set_out(out, this);
        S_OK
    } else {
        E_NOINTERFACE
    }
}

unsafe extern "system" fn family_add_ref(this: *mut c_void) -> u32 {
    add_ref(as_header(family_ptr(this)))
}

unsafe extern "system" fn family_release(this: *mut c_void) -> u32 {
    release(family_ptr(this), as_header(family_ptr(this)))
}

unsafe extern "system" fn family_get_collection(
    this: *mut c_void,
    out: *mut *mut c_void,
) -> HRESULT {
    let family = &*family_ptr(this);
    unsafe {
        let vt = *family.collection.cast::<*const usize>();
        let add: unsafe extern "system" fn(*mut c_void) -> u32 = std::mem::transmute(*vt.add(1));
        add(family.collection);
    }
    set_out(out, family.collection);
    S_OK
}

unsafe extern "system" fn family_count(this: *mut c_void) -> u32 {
    (*family_ptr(this)).data.fonts.len() as u32
}

unsafe extern "system" fn family_font(
    this: *mut c_void,
    index: u32,
    out: *mut *mut c_void,
) -> HRESULT {
    let family = &*family_ptr(this);
    let Some(entry) = family.data.fonts.get(index as usize) else {
        return E_INVALIDARG;
    };
    set_out(out, create_font(family.collection, entry.clone()));
    S_OK
}

unsafe extern "system" fn family_names(
    this: *mut c_void,
    out: *mut *mut c_void,
) -> HRESULT {
    let name = (*family_ptr(this)).data.name.clone();
    set_out(out, one("en-us", &name));
    S_OK
}

unsafe extern "system" fn family_first_matching(
    this: *mut c_void,
    weight: i32,
    stretch: i32,
    style: i32,
    out: *mut *mut c_void,
) -> HRESULT {
    let family = &*family_ptr(this);
    let best = best_match(&family.data.fonts, weight, stretch, style);
    let Some(entry) = best else {
        return E_FAIL;
    };
    set_out(out, create_font(family.collection, entry));
    S_OK
}

unsafe extern "system" fn family_matching(
    this: *mut c_void,
    weight: i32,
    stretch: i32,
    style: i32,
    out: *mut *mut c_void,
) -> HRESULT {
    let family = &*family_ptr(this);
    let mut fonts = family.data.fonts.clone();
    fonts.sort_by_key(|e| distance(e, weight, stretch, style));
    set_out(out, create_list(family.collection, fonts));
    S_OK
}

pub(crate) fn lookup_font(
    family: &str,
    weight: i32,
    stretch: i32,
    style: i32,
    ch: Option<char>,
) -> Option<FontEntry> {
    let data = system_data();
    let mut family = family;
    if let Some(&i) = data.by_name.get(&family.to_ascii_lowercase()) {
        let fonts = &data.families[i].fonts;
        if let Some(e) = fonts
            .iter()
            .filter(|e| ch.map(|c| e.has_character(c)).unwrap_or(true))
            .min_by_key(|e| distance(e, weight, stretch, style))
        {
            return Some(e.clone());
        }
    }
    if let Some(ch) = ch {
        for family in &data.families {
            if let Some(e) = family.fonts.iter().find(|e| e.has_character(ch)) {
                return Some(e.clone());
            }
        }
    }
    let _ = &mut family;
    None
}

pub(crate) fn face_for_entry(entry: &FontEntry) -> *mut c_void {
    let Some(data) = entry.data() else {
        return std::ptr::null_mut();
    };
    let path = entry.path.to_string_lossy().to_string();
    let file = create_file_path(&path, None);
    create_face(data, vec![file])
}

fn distance(e: &FontEntry, weight: i32, stretch: i32, style: i32) -> i32 {
    (e.weight - weight).abs()
        + (e.stretch - stretch).abs() * 100
        + if e.slant == style {
            0
        } else if e.slant == DWRITE_FONT_STYLE_ITALIC && style == DWRITE_FONT_STYLE_OBLIQUE {
            100
        } else {
            1000
        }
}

fn best_match(fonts: &[FontEntry], weight: i32, stretch: i32, style: i32) -> Option<FontEntry> {
    fonts
        .iter()
        .min_by_key(|e| distance(e, weight, stretch, style))
        .cloned()
}

// ---------------------------------------------------------------------------
// FontList
// ---------------------------------------------------------------------------

static LIST_VT: OnceLock<Vec<usize>> = OnceLock::new();

fn list_vt() -> &'static [usize] {
    LIST_VT.get_or_init(|| {
        vtable::<6>(|s| {
            s[0] = list_qi as usize;
            s[1] = list_add_ref as usize;
            s[2] = list_release as usize;
            s[3] = list_get_collection as usize;
            s[4] = list_count as usize;
            s[5] = list_font as usize;
        })
    })
}

#[repr(C)]
pub struct FontList {
    pub header: Header,
    pub collection: *mut c_void,
    pub fonts: Vec<FontEntry>,
}

fn create_list(collection: *mut c_void, fonts: Vec<FontEntry>) -> *mut c_void {
    unsafe {
        let vt = *collection.cast::<*const usize>();
        let add: unsafe extern "system" fn(*mut c_void) -> u32 = std::mem::transmute(*vt.add(1));
        add(collection);
    }
    Box::into_raw(Box::new(FontList {
        header: Header::new(list_vt()),
        collection,
        fonts,
    }))
    .cast()
}

impl Drop for FontList {
    fn drop(&mut self) {
        unsafe {
            let vt = *self.collection.cast::<*const usize>();
            let release: unsafe extern "system" fn(*mut c_void) -> u32 =
                std::mem::transmute(*vt.add(2));
            release(self.collection);
        }
    }
}

unsafe fn list_ptr(this: *mut c_void) -> *mut FontList {
    this.cast()
}

unsafe extern "system" fn list_qi(
    this: *mut c_void,
    iid: *const Guid,
    out: *mut *mut c_void,
) -> HRESULT {
    if iid_is(iid, &IID_IUNKNOWN) || iid_is(iid, &IID_IDWRITE_FONT_LIST) {
        add_ref(as_header(list_ptr(this)));
        set_out(out, this);
        S_OK
    } else {
        E_NOINTERFACE
    }
}

unsafe extern "system" fn list_add_ref(this: *mut c_void) -> u32 {
    add_ref(as_header(list_ptr(this)))
}

unsafe extern "system" fn list_release(this: *mut c_void) -> u32 {
    release(list_ptr(this), as_header(list_ptr(this)))
}

unsafe extern "system" fn list_get_collection(
    this: *mut c_void,
    out: *mut *mut c_void,
) -> HRESULT {
    let list = &*list_ptr(this);
    unsafe {
        let vt = *list.collection.cast::<*const usize>();
        let add: unsafe extern "system" fn(*mut c_void) -> u32 = std::mem::transmute(*vt.add(1));
        add(list.collection);
    }
    set_out(out, list.collection);
    S_OK
}

unsafe extern "system" fn list_count(this: *mut c_void) -> u32 {
    (*list_ptr(this)).fonts.len() as u32
}

unsafe extern "system" fn list_font(
    this: *mut c_void,
    index: u32,
    out: *mut *mut c_void,
) -> HRESULT {
    let list = &*list_ptr(this);
    let Some(entry) = list.fonts.get(index as usize) else {
        return E_INVALIDARG;
    };
    set_out(out, create_font(list.collection, entry.clone()));
    S_OK
}

// ---------------------------------------------------------------------------
// Font
// ---------------------------------------------------------------------------

static FONT_VT: OnceLock<Vec<usize>> = OnceLock::new();

fn font_vt() -> &'static [usize] {
    FONT_VT.get_or_init(|| {
        vtable::<14>(|s| {
            s[0] = font_qi as usize;
            s[1] = font_add_ref as usize;
            s[2] = font_release as usize;
            s[3] = font_get_family as usize;
            s[4] = font_weight as usize;
            s[5] = font_stretch as usize;
            s[6] = font_style as usize;
            s[7] = font_is_symbol as usize;
            s[8] = font_face_names as usize;
            s[9] = font_info_strings as usize;
            s[10] = font_simulations as usize;
            s[11] = font_metrics as usize;
            s[12] = font_has_character as usize;
            s[13] = font_create_face as usize;
        })
    })
}

#[repr(C)]
pub struct Font {
    pub header: Header,
    pub collection: *mut c_void,
    pub entry: FontEntry,
}

pub(crate) fn create_font(collection: *mut c_void, entry: FontEntry) -> *mut c_void {
    if !collection.is_null() {
        unsafe {
            let vt = *collection.cast::<*const usize>();
            let add: unsafe extern "system" fn(*mut c_void) -> u32 =
                std::mem::transmute(*vt.add(1));
            add(collection);
        }
    }
    Box::into_raw(Box::new(Font {
        header: Header::new(font_vt()),
        collection,
        entry,
    }))
    .cast()
}

impl Drop for Font {
    fn drop(&mut self) {
        if self.collection.is_null() {
            return;
        }
        unsafe {
            let vt = *self.collection.cast::<*const usize>();
            let release: unsafe extern "system" fn(*mut c_void) -> u32 =
                std::mem::transmute(*vt.add(2));
            release(self.collection);
        }
    }
}

unsafe fn font_ptr(this: *mut c_void) -> *mut Font {
    this.cast()
}

unsafe extern "system" fn font_qi(
    this: *mut c_void,
    iid: *const Guid,
    out: *mut *mut c_void,
) -> HRESULT {
    if iid_is(iid, &IID_IUNKNOWN) || iid_is(iid, &IID_IDWRITE_FONT) {
        add_ref(as_header(font_ptr(this)));
        set_out(out, this);
        S_OK
    } else {
        E_NOINTERFACE
    }
}

unsafe extern "system" fn font_add_ref(this: *mut c_void) -> u32 {
    add_ref(as_header(font_ptr(this)))
}

unsafe extern "system" fn font_release(this: *mut c_void) -> u32 {
    release(font_ptr(this), as_header(font_ptr(this)))
}

unsafe extern "system" fn font_get_family(
    this: *mut c_void,
    out: *mut *mut c_void,
) -> HRESULT {
    let font = &*font_ptr(this);
    let family = FamilyData {
        name: font.entry.family.clone(),
        fonts: vec![font.entry.clone()],
    };
    set_out(out, create_family(font.collection, family));
    S_OK
}

unsafe extern "system" fn font_weight(this: *mut c_void) -> i32 {
    (*font_ptr(this)).entry.weight
}

unsafe extern "system" fn font_stretch(this: *mut c_void) -> i32 {
    (*font_ptr(this)).entry.stretch
}

unsafe extern "system" fn font_style(this: *mut c_void) -> i32 {
    (*font_ptr(this)).entry.slant
}

unsafe extern "system" fn font_is_symbol(this: *mut c_void) -> i32 {
    let _ = this;
    0
}

unsafe extern "system" fn font_face_names(
    this: *mut c_void,
    out: *mut *mut c_void,
) -> HRESULT {
    let style = (*font_ptr(this)).entry.style.clone();
    set_out(out, one("en-us", &style));
    S_OK
}

unsafe extern "system" fn font_info_strings(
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
    S_OK
}

unsafe extern "system" fn font_simulations(_this: *mut c_void) -> u32 {
    0
}

unsafe extern "system" fn font_metrics(this: *mut c_void, out: *mut DWriteFontMetrics) {
    if out.is_null() {
        return;
    }
    let m = (*font_ptr(this)).entry.metrics();
    *out = DWriteFontMetrics {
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
    };
}

unsafe extern "system" fn font_has_character(this: *mut c_void, ch: u32) -> i32 {
    char::from_u32(ch)
        .map(|c| (*font_ptr(this)).entry.has_character(c) as i32)
        .unwrap_or(0)
}

unsafe extern "system" fn font_create_face(
    this: *mut c_void,
    out: *mut *mut c_void,
) -> HRESULT {
    let font = &*font_ptr(this);
    let Some(data) = font.entry.data() else {
        return E_FAIL;
    };
    let path = font.entry.path.to_string_lossy().to_string();
    let file = create_file_path(&path, None);
    let face = create_face(data, vec![file]);
    set_out(out, face);
    S_OK
}

// FontFace is referenced so the type check in create_face stays concrete.
#[allow(dead_code)]
fn _face_type(_: &FontFace) {}
