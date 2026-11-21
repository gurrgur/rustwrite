//! IDWriteRenderingParams.

use crate::com::*;
use crate::guid::*;
use std::ffi::c_void;

pub const DWRITE_PIXEL_GEOMETRY_FLAT: i32 = 0;
pub const DWRITE_PIXEL_GEOMETRY_RGB: i32 = 1;
pub const DWRITE_PIXEL_GEOMETRY_BGR: i32 = 2;

pub const DWRITE_RENDERING_MODE_DEFAULT: i32 = 0;
pub const DWRITE_RENDERING_MODE_NATURAL_SYMMETRIC: i32 = 5;
pub const DWRITE_GRID_FIT_MODE_DEFAULT: i32 = 0;

pub static PARAMS_VT: std::sync::OnceLock<Vec<usize>> = std::sync::OnceLock::new();

pub fn params_vt() -> &'static [usize] {
    PARAMS_VT.get_or_init(|| {
        vtable::<12>(|s| {
            s[0] = params_qi as usize;
            s[1] = params_add_ref as usize;
            s[2] = params_release as usize;
            s[3] = params_get_gamma as usize;
            s[4] = params_get_contrast as usize;
            s[5] = params_get_clear_type_level as usize;
            s[6] = params_get_pixel_geometry as usize;
            s[7] = params_get_rendering_mode as usize;
            s[8] = params_get_grayscale_contrast as usize;
            s[9] = params_get_grid_fit_mode as usize;
            s[10] = params_get_rendering_mode1 as usize;
            for slot in s.iter_mut().skip(11) {
                *slot = stub as usize;
            }
        })
    })
}

#[repr(C)]
pub struct RenderingParams {
    pub header: Header,
    pub gamma: f32,
    pub enhanced_contrast: f32,
    pub grayscale_contrast: f32,
    pub clear_type_level: f32,
    pub pixel_geometry: i32,
    pub rendering_mode: i32,
    pub grid_fit_mode: i32,
}

impl RenderingParams {
    pub fn defaults() -> Self {
        Self {
            header: Header::new(params_vt()),
            gamma: 1.8,
            enhanced_contrast: 0.5,
            grayscale_contrast: 1.0,
            clear_type_level: 1.0,
            pixel_geometry: DWRITE_PIXEL_GEOMETRY_RGB,
            rendering_mode: DWRITE_RENDERING_MODE_DEFAULT,
            grid_fit_mode: DWRITE_GRID_FIT_MODE_DEFAULT,
        }
    }
}

pub fn create_default() -> *mut c_void {
    Box::into_raw(Box::new(RenderingParams::defaults())).cast()
}

pub fn create_custom(
    gamma: f32,
    enhanced_contrast: f32,
    grayscale_contrast: f32,
    clear_type_level: f32,
    pixel_geometry: i32,
    rendering_mode: i32,
    grid_fit_mode: i32,
) -> *mut c_void {
    let mut p = RenderingParams::defaults();
    p.gamma = gamma;
    p.enhanced_contrast = enhanced_contrast;
    p.grayscale_contrast = grayscale_contrast;
    p.clear_type_level = clear_type_level;
    p.pixel_geometry = pixel_geometry;
    p.rendering_mode = rendering_mode;
    p.grid_fit_mode = grid_fit_mode;
    Box::into_raw(Box::new(p)).cast()
}

pub unsafe fn params_ptr(this: *mut c_void) -> *mut RenderingParams {
    this.cast()
}

unsafe extern "system" fn params_qi(
    this: *mut c_void,
    iid: *const Guid,
    out: *mut *mut c_void,
) -> HRESULT {
    let ids = [
        IID_IUNKNOWN,
        IID_IDWRITE_RENDERING_PARAMS,
        IID_IDWRITE_RENDERING_PARAMS1,
        IID_IDWRITE_RENDERING_PARAMS2,
        IID_IDWRITE_RENDERING_PARAMS3,
    ];
    if ids.iter().any(|g| iid_is(iid, g)) {
        add_ref(as_header(params_ptr(this)));
        set_out(out, this);
        S_OK
    } else {
        E_NOINTERFACE
    }
}

unsafe extern "system" fn params_add_ref(this: *mut c_void) -> u32 {
    add_ref(as_header(params_ptr(this)))
}

unsafe extern "system" fn params_release(this: *mut c_void) -> u32 {
    release(params_ptr(this), as_header(params_ptr(this)))
}

unsafe extern "system" fn params_get_gamma(this: *mut c_void) -> f32 {
    (*params_ptr(this)).gamma
}

unsafe extern "system" fn params_get_contrast(this: *mut c_void) -> f32 {
    (*params_ptr(this)).enhanced_contrast
}

unsafe extern "system" fn params_get_grayscale_contrast(this: *mut c_void) -> f32 {
    (*params_ptr(this)).grayscale_contrast
}

unsafe extern "system" fn params_get_clear_type_level(this: *mut c_void) -> f32 {
    (*params_ptr(this)).clear_type_level
}

unsafe extern "system" fn params_get_pixel_geometry(this: *mut c_void) -> i32 {
    (*params_ptr(this)).pixel_geometry
}

unsafe extern "system" fn params_get_rendering_mode(this: *mut c_void) -> i32 {
    (*params_ptr(this)).rendering_mode
}

unsafe extern "system" fn params_get_rendering_mode1(this: *mut c_void) -> i32 {
    (*params_ptr(this)).rendering_mode
}

unsafe extern "system" fn params_get_grid_fit_mode(this: *mut c_void) -> i32 {
    (*params_ptr(this)).grid_fit_mode
}
