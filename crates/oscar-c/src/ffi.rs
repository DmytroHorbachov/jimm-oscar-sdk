//! The exported C functions. This is the only module that uses `unsafe`.
//!
//! Every function catches panics, so a bug never unwinds into PHP: it turns
//! into an `internal` error instead.

#![allow(unsafe_code)]

use std::ffi::{CStr, CString, c_char};
use std::panic::{AssertUnwindSafe, catch_unwind};

use serde_json::json;

use crate::error::{ApiError, ErrorKind};

/// Runs `f`, turning a panic into an error reply, and hands the reply to C.
fn guarded(f: impl FnOnce() -> String) -> *mut c_char {
    let reply = catch_unwind(AssertUnwindSafe(f)).unwrap_or_else(|panic| {
        let message = panic
            .downcast_ref::<&str>()
            .map(ToString::to_string)
            .or_else(|| panic.downcast_ref::<String>().cloned())
            .unwrap_or_else(|| "panic".into());
        json!({ "error": ApiError::new(ErrorKind::Internal, message) }).to_string()
    });
    // JSON escapes NUL as \u0000, so the reply has no interior NUL.
    CString::new(reply).map_or(std::ptr::null_mut(), CString::into_raw)
}

/// Reads a C string argument; NULL reads as empty.
///
/// # Safety
///
/// `ptr` is NULL or a valid NUL-terminated string that outlives the call.
unsafe fn arg<'a>(ptr: *const c_char) -> Result<&'a str, String> {
    if ptr.is_null() {
        return Ok("");
    }
    // SAFETY: guaranteed by the caller.
    unsafe { CStr::from_ptr(ptr) }
        .to_str()
        .map_err(|_| json!({ "error": ApiError::invalid("argument is not UTF-8") }).to_string())
}

/// Signs on. See `include/jimm_oscar.h`.
///
/// # Safety
///
/// `options` is NULL or a valid NUL-terminated string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jimm_connect(options: *const c_char) -> *mut c_char {
    guarded(|| {
        // SAFETY: forwarded from the caller.
        match unsafe { arg(options) } {
            Ok(options) => crate::connect(options),
            Err(reply) => reply,
        }
    })
}

/// Runs a client method. See `include/jimm_oscar.h`.
///
/// # Safety
///
/// `method` and `args` are NULL or valid NUL-terminated strings.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jimm_call(
    handle: u64,
    method: *const c_char,
    args: *const c_char,
) -> *mut c_char {
    guarded(|| {
        // SAFETY: forwarded from the caller.
        match unsafe { (arg(method), arg(args)) } {
            (Ok(method), Ok(args)) => crate::call(handle, method, args),
            (Err(reply), _) | (_, Err(reply)) => reply,
        }
    })
}

/// Returns the next events. See `include/jimm_oscar.h`.
#[unsafe(no_mangle)]
pub extern "C" fn jimm_poll(handle: u64, timeout_ms: u32, max_events: u32) -> *mut c_char {
    guarded(|| crate::poll(handle, timeout_ms, max_events))
}

/// Waits until some client has events. See `include/jimm_oscar.h`.
#[unsafe(no_mangle)]
pub extern "C" fn jimm_wait(timeout_ms: u32) -> *mut c_char {
    guarded(|| crate::wait(timeout_ms))
}

/// Signs off and releases the handle. See `include/jimm_oscar.h`.
#[unsafe(no_mangle)]
pub extern "C" fn jimm_close(handle: u64) -> *mut c_char {
    guarded(|| crate::close(handle))
}

/// Releases a string returned by this library.
///
/// # Safety
///
/// `reply` is NULL or a pointer returned by this library, freed only once.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jimm_free(reply: *mut c_char) {
    if !reply.is_null() {
        // SAFETY: the pointer came from `CString::into_raw` in `guarded`.
        drop(unsafe { CString::from_raw(reply) });
    }
}

/// Library version, e.g. `0.1.0`. Static: do not free.
#[unsafe(no_mangle)]
pub extern "C" fn jimm_version() -> *const c_char {
    concat!(env!("CARGO_PKG_VERSION"), "\0").as_ptr().cast()
}
