//! IDWriteFactory through IDWriteFactory5.

use crate::analysis::{self, GlyphRun};
use crate::com::*;
use crate::face::{create_face, DWriteMatrix};
use crate::font::FontData;
use crate::fontfile::*;
use crate::guid::*;
use crate::params;
use std::ffi::c_void;
use std::sync::{Arc, Mutex};

pub const DWRITE_FACTORY_TYPE_SHARED: i32 = 0;
pub const DWRITE_FACTORY_TYPE_ISOLATED: i32 = 1;

pub static FACTORY_VT: std::sync::OnceLock<Vec<usize>> = std::sync::OnceLock::new();

fn factory_vt() -> &'static [usize] {
    FACTORY_VT.get_or_init(|| {
        vtable::<48>(|s| {
            s[0] = factory_qi as usize;
            s[1] = factory_add_ref as usize;
            s[2] = factory_release as usize;
            s[3] = factory_get_system_collection as usize;
            s[4] = stub as usize; // CreateCustomFontCollection
            s[5] = stub as usize; // RegisterFontCollectionLoader
            s[6] = stub as usize; // UnregisterFontCollectionLoader
            s[7] = factory_create_font_file as usize;
            s[8] = factory_create_custom_font_file as usize;
            s[9] = factory_create_font_face as usize;
            s[10] = factory_create_rendering_params as usize;
            s[11] = factory_create_rendering_params as usize; // monitor params
            s[12] = factory_create_custom_params as usize;
            s[13] = factory_register_loader as usize;
            s[14] = factory_unregister_loader as usize;
            s[15] = factory_create_text_format as usize;
            s[16] = stub as usize; // CreateTypography
            s[17] = stub as usize; // GetGdiInterop
            s[18] = factory_create_text_layout as usize;
            s[19] = stub as usize; // CreateGdiCompatibleTextLayout
            s[20] = stub as usize; // CreateEllipsisTrimmingSign
            s[21] = stub as usize; // CreateTextAnalyzer
            s[22] = stub as usize; // CreateNumberSubstitution
            s[23] = factory_create_analysis as usize;
            s[24] = stub as usize; // GetEudcFontCollection
            s[25] = factory_create_custom_params1 as usize;
            s[26] = factory_get_fallback as usize;
            s[27] = stub as usize; // CreateFontFallbackBuilder
            s[28] = stub as usize; // TranslateColorGlyphRun
            s[29] = factory_create_custom_params2 as usize;
            s[30] = factory_create_analysis2 as usize;
            s[31] = factory_create_analysis2 as usize;
            s[32] = factory_create_custom_params3 as usize;
            for slot in s.iter_mut().skip(33) {
                *slot = stub as usize;
            }
            s[43] = factory_create_font_set_builder as usize;
            s[44] = factory_create_memory_loader as usize;
        })
    })
}

#[repr(C)]
pub struct Factory {
    pub header: Header,
    pub registered: Mutex<Vec<Arc<LoaderInner>>>,
}

pub fn create_factory() -> *mut c_void {
    Box::into_raw(Box::new(Factory {
        header: Header::new(factory_vt()),
        registered: Mutex::new(Vec::new()),
    }))
    .cast()
}

unsafe fn factory_ptr(this: *mut c_void) -> *mut Factory {
    this.cast()
}

unsafe extern "system" fn factory_qi(
    this: *mut c_void,
    iid: *const Guid,
    out: *mut *mut c_void,
) -> HRESULT {
    let ids = [
        IID_IUNKNOWN,
        IID_IDWRITE_FACTORY,
        IID_IDWRITE_FACTORY1,
        IID_IDWRITE_FACTORY2,
        IID_IDWRITE_FACTORY3,
        IID_IDWRITE_FACTORY4,
        IID_IDWRITE_FACTORY5,
    ];
    if ids.iter().any(|g| iid_is(iid, g)) {
        add_ref(as_header(factory_ptr(this)));
        set_out(out, this);
        S_OK
    } else {
        E_NOINTERFACE
    }
}

unsafe extern "system" fn factory_add_ref(this: *mut c_void) -> u32 {
    add_ref(as_header(factory_ptr(this)))
}

unsafe extern "system" fn factory_release(this: *mut c_void) -> u32 {
    release(factory_ptr(this), as_header(factory_ptr(this)))
}

unsafe extern "system" fn factory_get_system_collection(
    _this: *mut c_void,
    out: *mut *mut c_void,
    _check_for_updates: i32,
) -> HRESULT {
    set_out(out, crate::collection::create_collection());
    S_OK
}

unsafe extern "system" fn factory_create_font_file(
    _this: *mut c_void,
    path: *const u16,
    _last_write: *const u64,
    out: *mut *mut c_void,
) -> HRESULT {
    let Some(path) = wide_str(path) else {
        return E_INVALIDARG;
    };
    set_out(out, create_file_path(&path, None));
    S_OK
}

unsafe extern "system" fn factory_create_custom_font_file(
    _this: *mut c_void,
    key: *const c_void,
    key_size: u32,
    loader: *mut c_void,
    out: *mut *mut c_void,
) -> HRESULT {
    if key.is_null() || loader.is_null() {
        return E_INVALIDARG;
    }
    let vt = *loader.cast::<*const usize>();
    let create_stream: unsafe extern "system" fn(*mut c_void, *const c_void, u32, *mut *mut c_void) -> HRESULT =
        std::mem::transmute(*vt.add(3));
    let mut stream: *mut c_void = std::ptr::null_mut();
    let hr = create_stream(loader, key, key_size, &mut stream);
    if hr < 0 || stream.is_null() {
        return hr;
    }
    let svt = *stream.cast::<*const usize>();
    let get_size: unsafe extern "system" fn(*mut c_void, *mut u64) -> HRESULT =
        std::mem::transmute(*svt.add(5));
    let read: unsafe extern "system" fn(*mut c_void, u64, u64, *mut *const c_void, *mut *mut c_void) -> HRESULT =
        std::mem::transmute(*svt.add(3));
    let rel: unsafe extern "system" fn(*mut c_void) -> u32 = std::mem::transmute(*svt.add(2));
    let mut size = 0u64;
    get_size(stream, &mut size);
    let mut data_ptr: *const c_void = std::ptr::null();
    let mut ctx: *mut c_void = std::ptr::null_mut();
    let mut bytes = Vec::new();
    if read(stream, 0, size, &mut data_ptr, &mut ctx) >= 0 && !data_ptr.is_null() {
        bytes.extend_from_slice(core::slice::from_raw_parts(
            data_ptr.cast::<u8>(),
            size as usize,
        ));
    }
    rel(stream);
    if bytes.is_empty() {
        return E_FAIL;
    }
    let key_bytes = core::slice::from_raw_parts(key.cast::<u8>(), key_size as usize).to_vec();
    let file = Box::into_raw(Box::new(FontFile {
        header: Header::new(file_vt()),
        source: FileSource::Memory(Arc::new(bytes)),
        key: key_bytes.into_boxed_slice(),
        loader: None,
    }))
    .cast();
    set_out(out, file);
    S_OK
}

unsafe extern "system" fn factory_create_font_face(
    _this: *mut c_void,
    _face_type: i32,
    file_count: u32,
    files: *const *mut c_void,
    face_index: u32,
    simulations: u32,
    out: *mut *mut c_void,
) -> HRESULT {
    if files.is_null() || file_count == 0 {
        return E_INVALIDARG;
    }
    let file = *files;
    if file.is_null() {
        return E_INVALIDARG;
    }
    let vt = *file.cast::<*const usize>();
    let add: unsafe extern "system" fn(*mut c_void) -> u32 = std::mem::transmute(*vt.add(1));
    add(file);
    let ff = &*file.cast::<FontFile>();
    let Some(data) = ff.data() else {
        return E_FAIL;
    };
    let font = FontData {
        bytes: data,
        index: face_index,
        simulations,
    };
    if font.face().is_none() {
        return E_FAIL;
    }
    set_out(out, create_face(font, vec![file]));
    S_OK
}

unsafe extern "system" fn factory_create_rendering_params(
    _this: *mut c_void,
    out: *mut *mut c_void,
) -> HRESULT {
    set_out(out, params::create_default());
    S_OK
}

unsafe extern "system" fn factory_create_custom_params(
    _this: *mut c_void,
    gamma: f32,
    enhanced_contrast: f32,
    clear_type_level: f32,
    pixel_geometry: i32,
    rendering_mode: i32,
    out: *mut *mut c_void,
) -> HRESULT {
    if gamma < 0.0 || enhanced_contrast < 0.0 {
        return E_INVALIDARG;
    }
    set_out(
        out,
        params::create_custom(
            gamma,
            enhanced_contrast,
            1.0,
            clear_type_level,
            pixel_geometry,
            rendering_mode,
            params::DWRITE_GRID_FIT_MODE_DEFAULT,
        ),
    );
    S_OK
}

unsafe extern "system" fn factory_create_custom_params1(
    _this: *mut c_void,
    gamma: f32,
    enhanced_contrast: f32,
    grayscale_contrast: f32,
    clear_type_level: f32,
    pixel_geometry: i32,
    rendering_mode: i32,
    out: *mut *mut c_void,
) -> HRESULT {
    set_out(
        out,
        params::create_custom(
            gamma,
            enhanced_contrast,
            grayscale_contrast,
            clear_type_level,
            pixel_geometry,
            rendering_mode,
            params::DWRITE_GRID_FIT_MODE_DEFAULT,
        ),
    );
    S_OK
}

unsafe extern "system" fn factory_create_custom_params2(
    _this: *mut c_void,
    gamma: f32,
    enhanced_contrast: f32,
    grayscale_contrast: f32,
    clear_type_level: f32,
    pixel_geometry: i32,
    rendering_mode: i32,
    grid_fit_mode: i32,
    out: *mut *mut c_void,
) -> HRESULT {
    set_out(
        out,
        params::create_custom(
            gamma,
            enhanced_contrast,
            grayscale_contrast,
            clear_type_level,
            pixel_geometry,
            rendering_mode,
            grid_fit_mode,
        ),
    );
    S_OK
}

unsafe extern "system" fn factory_create_custom_params3(
    this: *mut c_void,
    gamma: f32,
    enhanced_contrast: f32,
    grayscale_contrast: f32,
    clear_type_level: f32,
    pixel_geometry: i32,
    rendering_mode: i32,
    grid_fit_mode: i32,
    out: *mut *mut c_void,
) -> HRESULT {
    factory_create_custom_params2(
        this,
        gamma,
        enhanced_contrast,
        grayscale_contrast,
        clear_type_level,
        pixel_geometry,
        rendering_mode,
        grid_fit_mode,
        out,
    )
}

unsafe extern "system" fn factory_register_loader(
    this: *mut c_void,
    loader: *mut c_void,
) -> HRESULT {
    if loader.is_null() {
        return E_INVALIDARG;
    }
    let vt = *loader.cast::<*const usize>();
    let add: unsafe extern "system" fn(*mut c_void) -> u32 = std::mem::transmute(*vt.add(1));
    add(loader);
    let l = &*loader.cast::<Loader>();
    (*factory_ptr(this)).registered.lock().unwrap().push(l.inner.clone());
    S_OK
}

unsafe extern "system" fn factory_unregister_loader(
    _this: *mut c_void,
    _loader: *mut c_void,
) -> HRESULT {
    S_OK
}

unsafe extern "system" fn factory_create_analysis(
    _this: *mut c_void,
    run: *const GlyphRun,
    pixels_per_dip: f32,
    transform: *const DWriteMatrix,
    rendering_mode: i32,
    measuring_mode: i32,
    origin_x: f32,
    origin_y: f32,
    out: *mut *mut c_void,
) -> HRESULT {
    let em_size = if run.is_null() { 0.0 } else { (*run).font_em_size };
    let a = analysis::create(
        run,
        em_size,
        pixels_per_dip,
        transform,
        rendering_mode,
        measuring_mode,
        crate::face::DWRITE_GRID_FIT_MODE_DEFAULT,
        crate::analysis::DWRITE_TEXT_ANTIALIAS_MODE_CLEARTYPE,
        origin_x,
        origin_y,
    );
    if a.is_null() {
        return E_INVALIDARG;
    }
    set_out(out, a);
    S_OK
}

unsafe extern "system" fn factory_create_analysis2(
    _this: *mut c_void,
    run: *const GlyphRun,
    transform: *const DWriteMatrix,
    rendering_mode: i32,
    measuring_mode: i32,
    grid_fit_mode: i32,
    antialias_mode: i32,
    origin_x: f32,
    origin_y: f32,
    out: *mut *mut c_void,
) -> HRESULT {
    let em_size = if run.is_null() { 0.0 } else { (*run).font_em_size };
    let a = analysis::create(
        run,
        em_size,
        1.0,
        transform,
        rendering_mode,
        measuring_mode,
        grid_fit_mode,
        antialias_mode,
        origin_x,
        origin_y,
    );
    if a.is_null() {
        return E_INVALIDARG;
    }
    set_out(out, a);
    S_OK
}

unsafe extern "system" fn factory_create_text_format(
    _this: *mut c_void,
    family: *const u16,
    collection: *mut c_void,
    weight: i32,
    style: i32,
    stretch: i32,
    size: f32,
    locale: *const u16,
    out: *mut *mut c_void,
) -> HRESULT {
    let family = wide_str(family).unwrap_or_default();
    let locale = wide_str(locale).unwrap_or_else(|| "en-us".into());
    if family.is_empty() || size <= 0.0 {
        return E_INVALIDARG;
    }
    let collection = if collection.is_null() {
        crate::collection::create_collection()
    } else {
        let vt = *collection.cast::<*const usize>();
        let add: unsafe extern "system" fn(*mut c_void) -> u32 = std::mem::transmute(*vt.add(1));
        add(collection);
        collection
    };
    let format = crate::text::create_format(
        &family,
        collection,
        weight,
        style,
        stretch,
        size,
        &locale,
    );
    // create_format took its own reference.
    unsafe {
        let vt = *collection.cast::<*const usize>();
        let release: unsafe extern "system" fn(*mut c_void) -> u32 =
            std::mem::transmute(*vt.add(2));
        release(collection);
    }
    set_out(out, format);
    S_OK
}

unsafe extern "system" fn factory_create_text_layout(
    _this: *mut c_void,
    text: *const u16,
    length: u32,
    format: *mut c_void,
    max_width: f32,
    max_height: f32,
    out: *mut *mut c_void,
) -> HRESULT {
    if text.is_null() || format.is_null() {
        return E_INVALIDARG;
    }
    let text = core::slice::from_raw_parts(text, length as usize);
    let base = format.cast::<crate::text::TextBase>();
    let state = (*base).state.clone();
    let layout = crate::text::create_layout(text, state, max_width, max_height);
    set_out(out, layout);
    S_OK
}

unsafe extern "system" fn factory_get_fallback(
    _this: *mut c_void,
    out: *mut *mut c_void,
) -> HRESULT {
    set_out(out, crate::fallback::create());
    S_OK
}

unsafe extern "system" fn factory_create_memory_loader(
    _this: *mut c_void,
    out: *mut *mut c_void,
) -> HRESULT {
    set_out(out, new_memory_loader());
    S_OK
}

unsafe extern "system" fn factory_create_font_set_builder(
    _this: *mut c_void,
    out: *mut *mut c_void,
) -> HRESULT {
    let _ = out;
    E_NOTIMPL
}
