//! A Rust implementation of the DirectWrite surface that libdwritecore
//! exposes on Linux.
//!
//! The export list matches the shim in wintype's `libdwritecore`: the two
//! DWriteCore entry points, the `DWriteCreateFactory` spelling, and the
//! feature-staging no-ops. Everything else is reached through COM vtables.

mod analysis;
mod collection;
mod com;
pub mod face;
mod factory;
mod fallback;
pub mod font;
mod fontfile;
mod guid;
pub mod hint;
mod params;
pub mod raster;
pub mod render;
mod strings;
mod text;

use com::*;
use guid::*;
pub use guid::Guid as PublicGuid;
use std::ffi::c_void;

static SHARED_FACTORY: std::sync::OnceLock<usize> = std::sync::OnceLock::new();

/// `DWriteCoreCreateFactory` / `DWriteCreateFactory`.
unsafe fn create_factory(
    factory_type: i32,
    iid: *const Guid,
    out: *mut *mut c_void,
) -> HRESULT {
    let _ = factory_type;
    if out.is_null() {
        return E_INVALIDARG;
    }
    let factory = if factory_type == factory::DWRITE_FACTORY_TYPE_SHARED {
        *SHARED_FACTORY.get_or_init(|| {
            let ptr = factory::create_factory();
            // The shared factory lives for the process lifetime.
            let vt = *ptr.cast::<*const usize>();
            let add: unsafe extern "system" fn(*mut c_void) -> u32 =
                std::mem::transmute(*vt.add(1));
            add(ptr);
            ptr as usize
        }) as *mut c_void
    } else {
        factory::create_factory()
    };
    let vt = *factory.cast::<*const usize>();
    let qi: unsafe extern "system" fn(*mut c_void, *const Guid, *mut *mut c_void) -> HRESULT =
        std::mem::transmute(*vt);
    let hr = qi(factory, iid, out);
    // The local reference belongs to the caller.
    let release: unsafe extern "system" fn(*mut c_void) -> u32 = std::mem::transmute(*vt.add(2));
    release(factory);
    hr
}

#[no_mangle]
pub unsafe extern "C" fn DWriteCoreCreateFactory(
    factory_type: i32,
    iid: *const Guid,
    out: *mut *mut c_void,
) -> HRESULT {
    create_factory(factory_type, iid, out)
}

#[no_mangle]
pub unsafe extern "C" fn DWriteCreateFactory(
    factory_type: i32,
    iid: *const Guid,
    out: *mut *mut c_void,
) -> HRESULT {
    create_factory(factory_type, iid, out)
}

#[no_mangle]
pub unsafe extern "C" fn DWriteCoreSetFeatureStagingCallback(
    _context: *mut c_void,
    _callback: *mut c_void,
) {
}

#[no_mangle]
pub unsafe extern "C" fn DWrite10Velocity_SetFeatureStagingCallback(
    _context: *mut c_void,
    _callback: *mut c_void,
) {
}

#[no_mangle]
pub unsafe extern "C" fn DWriteCoreShimGetLastLoadError() -> *const libc::c_char {
    std::ptr::null()
}
