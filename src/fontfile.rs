//! Font file references, loaders and streams.

use crate::com::*;
use crate::font::{self, FontData};
use crate::guid::*;
use std::collections::HashMap;
use std::ffi::c_void;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::Mutex;

pub const VTABLE_LEN: usize = 6;
pub static FILE_VT: std::sync::OnceLock<Vec<usize>> = std::sync::OnceLock::new();
pub static STREAM_VT: std::sync::OnceLock<Vec<usize>> = std::sync::OnceLock::new();
pub static LOADER_VT: std::sync::OnceLock<Vec<usize>> = std::sync::OnceLock::new();
pub static MEMORY_LOADER_VT: std::sync::OnceLock<Vec<usize>> = std::sync::OnceLock::new();

pub fn file_vt() -> &'static [usize] {
    FILE_VT.get_or_init(|| {
        vtable::<6>(|s| {
            s[0] = file_qi as usize;
            s[1] = file_add_ref as usize;
            s[2] = file_release as usize;
            s[3] = file_get_reference_key as usize;
            s[4] = file_get_loader as usize;
            s[5] = file_analyze as usize;
        })
    })
}

pub fn stream_vt() -> &'static [usize] {
    STREAM_VT.get_or_init(|| {
        vtable::<7>(|s| {
            s[0] = stream_qi as usize;
            s[1] = stream_add_ref as usize;
            s[2] = stream_release as usize;
            s[3] = stream_read_fragment as usize;
            s[4] = stream_release_fragment as usize;
            s[5] = stream_get_size as usize;
            s[6] = stream_get_last_write_time as usize;
        })
    })
}

pub fn loader_vt() -> &'static [usize] {
    LOADER_VT.get_or_init(|| {
        vtable::<7>(|s| {
            s[0] = loader_qi as usize;
            s[1] = loader_add_ref as usize;
            s[2] = loader_release as usize;
            s[3] = loader_create_stream as usize;
            s[4] = loader_path_length as usize;
            s[5] = loader_path as usize;
            s[6] = loader_last_write as usize;
        })
    })
}

pub fn memory_loader_vt() -> &'static [usize] {
    MEMORY_LOADER_VT.get_or_init(|| {
        vtable::<6>(|s| {
            s[0] = loader_qi as usize;
            s[1] = loader_add_ref as usize;
            s[2] = loader_release as usize;
            s[3] = loader_create_stream as usize;
            s[4] = memory_loader_create_reference as usize;
            s[5] = memory_loader_file_count as usize;
        })
    })
}

#[derive(Clone)]
pub enum FileSource {
    Path(PathBuf),
    Memory(Arc<Vec<u8>>),
}

#[repr(C)]
pub struct FontFile {
    pub header: Header,
    pub source: FileSource,
    pub key: Box<[u8]>,
    pub loader: Option<Arc<LoaderInner>>,
}

#[repr(C)]
pub struct FontFileStream {
    pub header: Header,
    pub data: Arc<Vec<u8>>,
}

#[repr(C)]
pub struct Loader {
    pub header: Header,
    pub inner: Arc<LoaderInner>,
}

pub struct LoaderInner {
    pub memory: bool,
    pub files: Mutex<HashMap<u32, Arc<Vec<u8>>>>,
    pub next_id: Mutex<u32>,
}

impl LoaderInner {
    pub fn local() -> Arc<Self> {
        Arc::new(Self {
            memory: false,
            files: Mutex::new(HashMap::new()),
            next_id: Mutex::new(1),
        })
    }
    pub fn memory() -> Arc<Self> {
        Arc::new(Self {
            memory: true,
            files: Mutex::new(HashMap::new()),
            next_id: Mutex::new(1),
        })
    }
}

pub fn new_local_loader() -> *mut c_void {
    Box::into_raw(Box::new(Loader {
        header: Header::new(loader_vt()),
        inner: LoaderInner::local(),
    }))
    .cast()
}

pub fn new_memory_loader() -> *mut c_void {
    let loader = Loader {
        header: Header::new(memory_loader_vt()),
        inner: LoaderInner::memory(),
    };
    Box::into_raw(Box::new(loader)).cast()
}

pub fn create_file_path(path: &str, loader: Option<Arc<LoaderInner>>) -> *mut c_void {
    let p = PathBuf::from(path);
    let key = path.as_bytes().to_vec().into_boxed_slice();
    Box::into_raw(Box::new(FontFile {
        header: Header::new(file_vt()),
        source: FileSource::Path(p),
        key,
        loader,
    }))
    .cast()
}

pub fn create_file_memory(data: Arc<Vec<u8>>, loader: Arc<LoaderInner>) -> *mut c_void {
    let id = {
        let mut next = loader.next_id.lock().unwrap();
        let id = *next;
        *next = next.wrapping_add(1).max(1);
        id
    };
    loader.files.lock().unwrap().insert(id, data.clone());
    let key = id.to_le_bytes().to_vec().into_boxed_slice();
    Box::into_raw(Box::new(FontFile {
        header: Header::new(file_vt()),
        source: FileSource::Memory(data),
        key,
        loader: Some(loader),
    }))
    .cast()
}

impl FontFile {
    pub fn data(&self) -> Option<Arc<Vec<u8>>> {
        match &self.source {
            FileSource::Path(p) => std::fs::read(p).ok().map(Arc::new),
            FileSource::Memory(d) => Some(d.clone()),
        }
    }

    pub fn font_data(&self, index: u32, simulations: u32) -> Option<FontData> {
        Some(FontData {
            bytes: self.data()?,
            index,
            simulations,
        })
    }
}

impl FontFileStream {
    fn new(data: Arc<Vec<u8>>) -> *mut c_void {
        Box::into_raw(Box::new(FontFileStream {
            header: Header::new(stream_vt()),
            data,
        }))
        .cast()
    }
}

unsafe fn file_ptr(this: *mut c_void) -> *mut FontFile {
    this.cast()
}

unsafe extern "system" fn file_qi(
    this: *mut c_void,
    iid: *const Guid,
    out: *mut *mut c_void,
) -> HRESULT {
    if iid_is(iid, &IID_IUNKNOWN) || iid_is(iid, &IID_IDWRITE_FONT_FILE) {
        add_ref(as_header(file_ptr(this)));
        set_out(out, this);
        S_OK
    } else {
        E_NOINTERFACE
    }
}

unsafe extern "system" fn file_add_ref(this: *mut c_void) -> u32 {
    add_ref(as_header(file_ptr(this)))
}

unsafe extern "system" fn file_release(this: *mut c_void) -> u32 {
    release(file_ptr(this), as_header(file_ptr(this)))
}

unsafe extern "system" fn file_get_reference_key(
    this: *mut c_void,
    size: *mut u32,
    key: *mut *const c_void,
) -> HRESULT {
    let file = &*file_ptr(this);
    if !size.is_null() {
        *size = file.key.len() as u32;
    }
    if !key.is_null() {
        *key = file.key.as_ptr().cast();
    }
    S_OK
}

unsafe extern "system" fn file_get_loader(this: *mut c_void, out: *mut *mut c_void) -> HRESULT {
    let file = &*file_ptr(this);
    if let Some(inner) = &file.loader {
        let loader = Box::into_raw(Box::new(Loader {
            header: Header::new(if inner.memory {
                memory_loader_vt()
            } else {
                loader_vt()
            }),
            inner: inner.clone(),
        }))
        .cast();
        set_out(out, loader);
    } else {
        let loader = new_local_loader();
        set_out(out, loader);
    }
    S_OK
}

unsafe extern "system" fn file_analyze(
    this: *mut c_void,
    supported: *mut i32,
    file_type: *mut i32,
    face_type: *mut i32,
    face_count: *mut u32,
) -> HRESULT {
    let file = &*file_ptr(this);
    let Some(data) = file.data() else {
        if !supported.is_null() {
            *supported = 0;
        }
        return E_FAIL;
    };
    let d = FontData {
        bytes: data.clone(),
        index: 0,
        simulations: 0,
    };
    let ft = d.file_type();
    let supported_flag = ft != font::DWRITE_FONT_FILE_TYPE_UNKNOWN;
    if !supported.is_null() {
        *supported = supported_flag as i32;
    }
    if !file_type.is_null() {
        *file_type = ft;
    }
    if !face_type.is_null() {
        *face_type = d.face_type();
    }
    if !face_count.is_null() {
        *face_count = FontData::face_count(&data);
    }
    S_OK
}

unsafe fn stream_ptr(this: *mut c_void) -> *mut FontFileStream {
    this.cast()
}

unsafe extern "system" fn stream_qi(
    this: *mut c_void,
    iid: *const Guid,
    out: *mut *mut c_void,
) -> HRESULT {
    if iid_is(iid, &IID_IUNKNOWN) || iid_is(iid, &IID_IDWRITE_FONT_FILE_STREAM) {
        add_ref(as_header(stream_ptr(this)));
        set_out(out, this);
        S_OK
    } else {
        E_NOINTERFACE
    }
}

unsafe extern "system" fn stream_add_ref(this: *mut c_void) -> u32 {
    add_ref(as_header(stream_ptr(this)))
}

unsafe extern "system" fn stream_release(this: *mut c_void) -> u32 {
    release(stream_ptr(this), as_header(stream_ptr(this)))
}

unsafe extern "system" fn stream_read_fragment(
    this: *mut c_void,
    offset: u64,
    length: u64,
    fragment_start: *mut *const c_void,
    fragment_context: *mut *mut c_void,
) -> HRESULT {
    let stream = &*stream_ptr(this);
    let start = offset as usize;
    let len = length as usize;
    if start > stream.data.len() || len > stream.data.len() - start {
        return E_FAIL;
    }
    if !fragment_start.is_null() {
        *fragment_start = stream.data.as_ptr().add(start).cast();
    }
    if !fragment_context.is_null() {
        *fragment_context = std::ptr::null_mut();
    }
    S_OK
}

unsafe extern "system" fn stream_release_fragment(
    _this: *mut c_void,
    _context: *mut c_void,
) -> HRESULT {
    S_OK
}

unsafe extern "system" fn stream_get_size(this: *mut c_void, size: *mut u64) -> HRESULT {
    if !size.is_null() {
        *size = (*stream_ptr(this)).data.len() as u64;
    }
    S_OK
}

unsafe extern "system" fn stream_get_last_write_time(
    _this: *mut c_void,
    _time: *mut u64,
) -> HRESULT {
    if !_time.is_null() {
        *_time = 0;
    }
    S_OK
}

unsafe fn loader_ptr(this: *mut c_void) -> *mut Loader {
    this.cast()
}

unsafe extern "system" fn loader_qi(
    this: *mut c_void,
    iid: *const Guid,
    out: *mut *mut c_void,
) -> HRESULT {
    let loader = &*loader_ptr(this);
    let ok = iid_is(iid, &IID_IUNKNOWN)
        || iid_is(iid, &IID_IDWRITE_FONT_FILE_LOADER)
        || (!loader.inner.memory && iid_is(iid, &IID_IDWRITE_LOCAL_FONT_FILE_LOADER))
        || (loader.inner.memory && iid_is(iid, &IID_IDWRITE_INMEMORY_FONT_FILE_LOADER));
    if ok {
        add_ref(as_header(loader_ptr(this)));
        set_out(out, this);
        S_OK
    } else {
        E_NOINTERFACE
    }
}

unsafe extern "system" fn loader_add_ref(this: *mut c_void) -> u32 {
    add_ref(as_header(loader_ptr(this)))
}

unsafe extern "system" fn loader_release(this: *mut c_void) -> u32 {
    release(loader_ptr(this), as_header(loader_ptr(this)))
}

unsafe extern "system" fn loader_create_stream(
    this: *mut c_void,
    key: *const c_void,
    key_size: u32,
    out: *mut *mut c_void,
) -> HRESULT {
    let loader = &*loader_ptr(this);
    if key.is_null() {
        return E_INVALIDARG;
    }
    let bytes = core::slice::from_raw_parts(key.cast::<u8>(), key_size as usize);
    let data = if loader.inner.memory {
        if bytes.len() >= 4 {
            let id = u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
            loader.inner.files.lock().unwrap().get(&id).cloned()
        } else {
            None
        }
    } else {
        String::from_utf8_lossy(bytes)
            .parse::<PathBuf>()
            .ok()
            .and_then(|p| std::fs::read(p).ok())
            .map(Arc::new)
    };
    match data {
        Some(d) => {
            set_out(out, FontFileStream::new(d));
            S_OK
        }
        None => E_FAIL,
    }
}

unsafe extern "system" fn loader_path_length(
    _this: *mut c_void,
    key: *const c_void,
    key_size: u32,
    length: *mut u32,
) -> HRESULT {
    if key.is_null() || length.is_null() {
        return E_INVALIDARG;
    }
    let bytes = core::slice::from_raw_parts(key.cast::<u8>(), key_size as usize);
    let path = String::from_utf8_lossy(bytes);
    *length = path.encode_utf16().count() as u32;
    S_OK
}

unsafe extern "system" fn loader_path(
    _this: *mut c_void,
    key: *const c_void,
    key_size: u32,
    path: *mut u16,
    size: u32,
) -> HRESULT {
    if key.is_null() || path.is_null() {
        return E_INVALIDARG;
    }
    let bytes = core::slice::from_raw_parts(key.cast::<u8>(), key_size as usize);
    let path_str = String::from_utf8_lossy(bytes);
    let mut units: Vec<u16> = path_str.encode_utf16().collect();
    if units.len() as u32 + 1 > size {
        return E_INVALIDARG;
    }
    units.push(0);
    core::ptr::copy_nonoverlapping(units.as_ptr(), path, units.len());
    S_OK
}

unsafe extern "system" fn loader_last_write(
    _this: *mut c_void,
    _key: *const c_void,
    _key_size: u32,
    time: *mut u64,
) -> HRESULT {
    if !time.is_null() {
        *time = 0;
    }
    S_OK
}

unsafe extern "system" fn memory_loader_create_reference(
    this: *mut c_void,
    _factory: *mut c_void,
    data: *const c_void,
    size: u32,
    _owner: *mut c_void,
    out: *mut *mut c_void,
) -> HRESULT {
    let loader = &*loader_ptr(this);
    if data.is_null() {
        return E_INVALIDARG;
    }
    let bytes = core::slice::from_raw_parts(data.cast::<u8>(), size as usize);
    let arc = Arc::new(bytes.to_vec());
    let file = create_file_memory(arc, loader.inner.clone());
    set_out(out, file);
    S_OK
}

unsafe extern "system" fn memory_loader_file_count(
    this: *mut c_void,
    count: *mut u32,
) -> HRESULT {
    if !count.is_null() {
        let loader = &*loader_ptr(this);
        *count = loader.inner.files.lock().unwrap().len() as u32;
    }
    S_OK
}
