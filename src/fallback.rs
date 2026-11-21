//! System font fallback: map the next characters to a font that covers them.

use crate::collection::{create_font, system_data, FontEntry};
use crate::com::*;
use crate::guid::*;
use std::ffi::c_void;
use std::sync::OnceLock;

static FALLBACK_VT: OnceLock<Vec<usize>> = OnceLock::new();

fn fallback_vt() -> &'static [usize] {
    FALLBACK_VT.get_or_init(|| {
        vtable::<4>(|s| {
            s[0] = fallback_qi as usize;
            s[1] = fallback_add_ref as usize;
            s[2] = fallback_release as usize;
            s[3] = fallback_map as usize;
        })
    })
}

#[repr(C)]
pub struct FontFallback {
    pub header: Header,
}

pub fn create() -> *mut c_void {
    Box::into_raw(Box::new(FontFallback {
        header: Header::new(fallback_vt()),
    }))
    .cast()
}

unsafe fn ptr(this: *mut c_void) -> *mut FontFallback {
    this.cast()
}

unsafe extern "system" fn fallback_qi(
    this: *mut c_void,
    iid: *const Guid,
    out: *mut *mut c_void,
) -> HRESULT {
    if iid_is(iid, &IID_IUNKNOWN) || iid_is(iid, &IID_IDWRITE_FONT_FALLBACK) {
        add_ref(as_header(ptr(this)));
        set_out(out, this);
        S_OK
    } else {
        E_NOINTERFACE
    }
}

unsafe extern "system" fn fallback_add_ref(this: *mut c_void) -> u32 {
    add_ref(as_header(ptr(this)))
}

unsafe extern "system" fn fallback_release(this: *mut c_void) -> u32 {
    release(ptr(this), as_header(ptr(this)))
}

type GetTextAtPosition = unsafe extern "system" fn(
    *mut c_void,
    u32,
    *mut *const u16,
    *mut u32,
) -> HRESULT;

unsafe fn text_at(source: *mut c_void, position: u32) -> Option<Vec<u16>> {
    if source.is_null() {
        return None;
    }
    let vt = *source.cast::<*const usize>();
    let get: GetTextAtPosition = std::mem::transmute(*vt.add(3));
    let mut text: *const u16 = std::ptr::null();
    let mut len = 0u32;
    if get(source, position, &mut text, &mut len) < 0 || text.is_null() {
        return None;
    }
    Some(core::slice::from_raw_parts(text, len as usize).to_vec())
}

unsafe fn char_at(source: *mut c_void, position: u32) -> Option<char> {
    let text = text_at(source, position)?;
    let first = *text.first()?;
    if (0xD800..0xDC00).contains(&first) && text.len() > 1 {
        let second = text[1];
        char::decode_utf16([first, second]).next()?.ok()
    } else {
        char::from_u32(first as u32)
    }
}

fn covers(entry: &FontEntry, ch: char) -> bool {
    entry.has_character(ch)
}

unsafe extern "system" fn fallback_map(
    _this: *mut c_void,
    source: *mut c_void,
    position: u32,
    text_length: u32,
    _base_collection: *mut c_void,
    base_family: *const u16,
    weight: i32,
    style: i32,
    stretch: i32,
    mapped_length: *mut u32,
    mapped_font: *mut *mut c_void,
    scale: *mut f32,
) -> HRESULT {
    if !mapped_length.is_null() {
        *mapped_length = 1;
    }
    if !mapped_font.is_null() {
        *mapped_font = std::ptr::null_mut();
    }
    if !scale.is_null() {
        *scale = 1.0;
    }
    if source.is_null() || text_length == 0 {
        return S_OK;
    }
    let text = match text_at(source, position) {
        Some(t) if !t.is_empty() => t,
        _ => return S_OK,
    };
    let Some(ch) = char_at(source, position) else {
        return S_OK;
    };
    let data = system_data();
    let mut chosen: Option<FontEntry> = None;
    let base = wide_str(base_family).unwrap_or_default();
    if !base.is_empty() {
        if let Some(&i) = data.by_name.get(&base.to_ascii_lowercase()) {
            let family = &data.families[i];
            if let Some(entry) = family.fonts.iter().find(|e| covers(e, ch)) {
                chosen = Some(entry.clone());
            }
        }
    }
    if chosen.is_none() {
        'outer: for family in &data.families {
            for entry in &family.fonts {
                if covers(entry, ch) {
                    chosen = Some(entry.clone());
                    break 'outer;
                }
            }
        }
    }
    let Some(mut entry) = chosen else {
        // Skip one UTF-16 code unit so the caller makes progress.
        if text.len() >= 2 && (0xD800..0xDC00).contains(&text[0]) {
            if !mapped_length.is_null() {
                *mapped_length = 2.min(text_length);
            }
        }
        return S_OK;
    };
    // Prefer the requested face within the chosen family.
    let data2 = system_data();
    if let Some(&i) = data2.by_name.get(&entry.family.to_ascii_lowercase()) {
        let family = &data2.families[i];
        if let Some(best) = family
            .fonts
            .iter()
            .filter(|e| covers(e, ch))
            .min_by_key(|e| {
                (e.weight - weight).abs()
                    + (e.stretch - stretch).abs() * 100
                    + if e.slant == style { 0 } else { 1000 }
            })
        {
            entry = best.clone();
        }
    }
    // Count the run of characters the selected font covers.
    let mut mapped = 1u32;
    let mut units = 0usize;
    for c in char::decode_utf16(text.iter().copied()) {
        let Ok(c) = c else { break };
        units += c.len_utf16();
        if units > text_length as usize || units > text.len() {
            break;
        }
        if mapped > 1 && !covers(&entry, c) {
            break;
        }
        if mapped == 1 && c != ch {
            break;
        }
        mapped = units as u32;
    }
    if !mapped_length.is_null() {
        *mapped_length = mapped.max(1);
    }
    if !mapped_font.is_null() {
        *mapped_font = create_font(std::ptr::null_mut(), entry);
    }
    S_OK
}
