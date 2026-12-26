//! Only load freshly built, trusted benchmark images. A versioned entry
//! point cannot make native code from an unknown source safe to execute.
use crate::{
    abi::{CONTRACT, Table},
    frame::{Frame, N},
};
use std::{
    ffi::{CString, c_char, c_int, c_void},
    path::Path,
    ptr,
    sync::atomic::{AtomicBool, Ordering},
};

unsafe extern "C" {
    fn heat_open(path: *const c_char, entry: *mut *mut c_void) -> *mut c_void;
    fn dlclose(handle: *mut c_void) -> c_int;
    fn heat_mapped(path: *const c_char) -> c_int;
    fn resident_bytes() -> u64;
}

pub fn rss() -> u64 {
    // SAFETY: the SDK helper takes no input and returns the current task's RSS.
    let bytes = unsafe { resident_bytes() };
    assert_ne!(bytes, 0, "task_info failed");
    bytes
}

struct Handle {
    raw: *mut c_void,
    path: CString,
}

// A failed close disqualifies this entire run. In particular the
// disposable probe cannot approve a DLL that dyld kept resident.
static RETAINED: AtomicBool = AtomicBool::new(false);

pub fn check_retirement() -> Result<(), &'static str> {
    if RETAINED.load(Ordering::Relaxed) {
        return Err("image retained after close");
    }
    Ok(())
}

impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY: this handle owns one successful open. The only export
        // is synchronous. The entry and batch pointer never escape Image.
        let closed = unsafe { dlclose(self.raw) } == 0;
        // SAFETY: the path belongs to this handle and is still valid.
        if !closed || unsafe { heat_mapped(self.path.as_ptr()) } != 0 {
            RETAINED.store(true, Ordering::Relaxed);
        }
    }
}

pub struct Image {
    _handle: Handle,
    api: Table,
}

impl Image {
    pub fn open(file: &Path, generation: u64) -> Result<Self, &'static str> {
        let path = CString::new(file.as_os_str().as_encoded_bytes()).map_err(|_| "invalid path")?;
        let mut entry = ptr::null_mut();
        // SAFETY: the NUL-terminated name and writable entry slot live
        // through the call. No image paths come from checkpoint data.
        let raw = unsafe { heat_open(path.as_ptr(), &mut entry) };
        if raw.is_null() {
            return Err("loader error");
        }
        let handle = Handle { raw, path };
        // SAFETY: the path outlives the dyld query. Check the same
        // mapping query that will be used to verify retirement.
        if unsafe { heat_mapped(handle.path.as_ptr()) } == 0 {
            return Err("image not located");
        }
        if entry.is_null() {
            return Err("missing symbol");
        }
        // SAFETY: only locally built module.rs implements this fixed C
        // bootstrap. The contract governs the separate batch call below.
        let get: unsafe extern "C" fn() -> Table = unsafe { std::mem::transmute(entry) };
        // SAFETY: the handle still owns the checked v1 entry point.
        let api = unsafe { get() };
        if api.contract != CONTRACT {
            return Err("incompatible contract");
        }
        if api.generation != generation {
            return Err("wrong generation");
        }
        if api.run.is_none() {
            return Err("missing function");
        }
        Ok(Self {
            _handle: handle,
            api,
        })
    }

    pub fn step(&self, f: &Frame) -> Result<Frame, &'static str> {
        let inputs = f.inputs();
        let mut next = [f64::NAN; N];
        // SAFETY: both arrays have N elements with the checked layout.
        // They are disjoint, and self keeps the module loaded throughout.
        let status = unsafe { (self.api.run.unwrap())(inputs.as_ptr(), next.as_mut_ptr(), N) };
        if status != 0 || next.iter().any(|t| !t.is_finite() || *t <= 0.) {
            return Err("invalid batch result");
        }
        Ok(f.next(self.api.generation, next))
    }
}
