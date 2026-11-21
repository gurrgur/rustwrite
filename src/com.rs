//! Minimal COM plumbing for the DirectWrite C ABI.

use crate::guid::Guid;
use core::sync::atomic::{AtomicU32, Ordering};
use std::ffi::c_void;

pub type HRESULT = i32;
pub const S_OK: HRESULT = 0;
pub const S_FALSE: HRESULT = 1;
pub const E_NOTIMPL: HRESULT = 0x8000_4001u32 as i32;
pub const E_NOINTERFACE: HRESULT = 0x8000_4002u32 as i32;
pub const E_INVALIDARG: HRESULT = 0x8007_0057u32 as i32;
pub const E_FAIL: HRESULT = 0x8000_4005u32 as i32;
pub const E_OUTOFMEMORY: HRESULT = 0x8007_000Eu32 as i32;

pub type FnPtr = unsafe extern "system" fn() -> i32;

pub unsafe extern "system" fn stub() -> HRESULT {
    E_NOTIMPL
}

pub unsafe extern "system" fn query_interface_unsupported(
    _this: *mut c_void,
    _iid: *const Guid,
    _out: *mut *mut c_void,
) -> HRESULT {
    E_NOINTERFACE
}

/// The common prefix of every object we hand out.
#[repr(C)]
pub struct Header {
    pub vtbl: *const usize,
    pub refs: AtomicU32,
}

impl Header {
    pub fn new(vtbl: &'static [usize]) -> Self {
        Self {
            vtbl: vtbl.as_ptr(),
            refs: AtomicU32::new(1),
        }
    }
}

pub unsafe fn add_ref(header: *mut Header) -> u32 {
    (*header).refs.fetch_add(1, Ordering::Relaxed) + 1
}

pub unsafe fn release<T>(this: *mut T, header: *mut Header) -> u32 {
    let old = (*header).refs.fetch_sub(1, Ordering::AcqRel);
    if old == 1 {
        drop(Box::from_raw(this));
        0
    } else {
        old - 1
    }
}

pub unsafe fn as_header<T>(this: *mut T) -> *mut Header {
    this.cast::<Header>()
}

/// Build a vtable once. Slot 0..3 are IUnknown and are filled by the caller.
pub fn vtable<const N: usize>(init: impl FnOnce(&mut [usize; N])) -> Vec<usize> {
    let mut slots = [stub as usize; N];
    init(&mut slots);
    slots.to_vec()
}

pub fn iid_is(iid: *const Guid, expected: &Guid) -> bool {
    unsafe { !iid.is_null() && *iid == *expected }
}

pub fn set_out<T>(out: *mut *mut T, value: *mut T) {
    unsafe {
        if !out.is_null() {
            *out = value;
        }
    }
}

/// A borrowed UTF-16 string, as the DirectWrite API uses.
pub unsafe fn wide_str(p: *const u16) -> Option<String> {
    if p.is_null() {
        return None;
    }
    let mut len = 0usize;
    while *p.add(len) != 0 {
        len += 1;
    }
    Some(String::from_utf16_lossy(core::slice::from_raw_parts(p, len)))
}

pub fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(core::iter::once(0)).collect()
}
