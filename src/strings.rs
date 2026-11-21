//! IDWriteLocalizedStrings.

use crate::com::*;
use crate::guid::*;
use std::ffi::c_void;

static STRINGS_VT: std::sync::OnceLock<Vec<usize>> = std::sync::OnceLock::new();

fn strings_vt() -> &'static [usize] {
    STRINGS_VT.get_or_init(|| {
        vtable::<9>(|s| {
            s[0] = strings_qi as usize;
            s[1] = strings_add_ref as usize;
            s[2] = strings_release as usize;
            s[3] = strings_count as usize;
            s[4] = strings_find_locale as usize;
            s[5] = strings_locale_len as usize;
            s[6] = strings_locale as usize;
            s[7] = strings_len as usize;
            s[8] = strings_get as usize;
        })
    })
}

#[repr(C)]
pub struct LocalizedStrings {
    pub header: Header,
    pub entries: Vec<(String, String)>,
}

pub fn create(entries: Vec<(String, String)>) -> *mut c_void {
    Box::into_raw(Box::new(LocalizedStrings {
        header: Header::new(strings_vt()),
        entries,
    }))
    .cast()
}

pub fn one(locale: &str, value: &str) -> *mut c_void {
    create(vec![(locale.to_string(), value.to_string())])
}

unsafe fn ptr(this: *mut c_void) -> *mut LocalizedStrings {
    this.cast()
}

unsafe extern "system" fn strings_qi(
    this: *mut c_void,
    iid: *const Guid,
    out: *mut *mut c_void,
) -> HRESULT {
    if iid_is(iid, &IID_IUNKNOWN) || iid_is(iid, &IID_IDWRITE_LOCALIZED_STRINGS) {
        add_ref(as_header(ptr(this)));
        set_out(out, this);
        S_OK
    } else {
        E_NOINTERFACE
    }
}

unsafe extern "system" fn strings_add_ref(this: *mut c_void) -> u32 {
    add_ref(as_header(ptr(this)))
}

unsafe extern "system" fn strings_release(this: *mut c_void) -> u32 {
    release(ptr(this), as_header(ptr(this)))
}

unsafe extern "system" fn strings_count(this: *mut c_void) -> u32 {
    (*ptr(this)).entries.len() as u32
}

unsafe extern "system" fn strings_find_locale(
    this: *mut c_void,
    locale: *const u16,
    index: *mut u32,
    exists: *mut i32,
) -> HRESULT {
    let strings = &*ptr(this);
    let wanted = wide_str(locale).unwrap_or_default().to_ascii_lowercase();
    let mut found = None;
    // Exact locale first, then its primary language.
    for (i, (loc, _)) in strings.entries.iter().enumerate() {
        if loc.to_ascii_lowercase() == wanted {
            found = Some(i);
            break;
        }
    }
    if found.is_none() {
        let primary = wanted.split(['-', '_']).next().unwrap_or("");
        for (i, (loc, _)) in strings.entries.iter().enumerate() {
            if loc.to_ascii_lowercase().starts_with(primary) {
                found = Some(i);
                break;
            }
        }
    }
    if !index.is_null() {
        *index = found.unwrap_or(0) as u32;
    }
    if !exists.is_null() {
        *exists = found.is_some() as i32;
    }
    S_OK
}

unsafe extern "system" fn strings_locale_len(
    this: *mut c_void,
    index: u32,
    len: *mut u32,
) -> HRESULT {
    let strings = &*ptr(this);
    let Some((locale, _)) = strings.entries.get(index as usize) else {
        return E_INVALIDARG;
    };
    if !len.is_null() {
        *len = locale.encode_utf16().count() as u32;
    }
    S_OK
}

unsafe extern "system" fn strings_locale(
    this: *mut c_void,
    index: u32,
    buffer: *mut u16,
    size: u32,
) -> HRESULT {
    let strings = &*ptr(this);
    let Some((locale, _)) = strings.entries.get(index as usize) else {
        return E_INVALIDARG;
    };
    let mut units: Vec<u16> = locale.encode_utf16().collect();
    if units.len() as u32 + 1 > size || buffer.is_null() {
        return E_INVALIDARG;
    }
    units.push(0);
    core::ptr::copy_nonoverlapping(units.as_ptr(), buffer, units.len());
    S_OK
}

unsafe extern "system" fn strings_len(
    this: *mut c_void,
    index: u32,
    len: *mut u32,
) -> HRESULT {
    let strings = &*ptr(this);
    let Some((_, value)) = strings.entries.get(index as usize) else {
        return E_INVALIDARG;
    };
    if !len.is_null() {
        *len = value.encode_utf16().count() as u32;
    }
    S_OK
}

unsafe extern "system" fn strings_get(
    this: *mut c_void,
    index: u32,
    buffer: *mut u16,
    size: u32,
) -> HRESULT {
    let strings = &*ptr(this);
    let Some((_, value)) = strings.entries.get(index as usize) else {
        return E_INVALIDARG;
    };
    let mut units: Vec<u16> = value.encode_utf16().collect();
    if units.len() as u32 + 1 > size || buffer.is_null() {
        return E_INVALIDARG;
    }
    units.push(0);
    core::ptr::copy_nonoverlapping(units.as_ptr(), buffer, units.len());
    S_OK
}
