//! C ABI for `oscar-client`, with JSON in and out.
//!
//! This is the native half of the PHP package (`php/` in the repository),
//! loaded through PHP's FFI extension. Any language with a C FFI can use it:
//! Node.js, Ruby, Go, Lua.
//!
//! # The contract
//!
//! * `jimm_connect(options)` signs on and returns a numeric handle.
//! * `jimm_call(handle, method, args)` runs one client method.
//! * `jimm_poll(handle, timeout_ms, max)` returns the next events.
//! * `jimm_close(handle)` signs off.
//!
//! Each of them returns a JSON string the caller must release with
//! `jimm_free`: either `{"ok": <value>}` or
//! `{"error": {"kind": "not_found", "message": "..."}}`. Calls block the
//! calling thread; the network work runs on a background runtime, so events
//! keep queueing between `jimm_poll` calls.
//!
//! The header is `include/jimm_oscar.h`; methods and JSON shapes are listed
//! in `docs/en/PHP.md`.

mod api;
pub mod error;
mod ffi;
mod json;

use std::time::Duration;

use serde_json::{Value, json};

pub use error::{ApiError, ErrorKind};

/// Wraps a result in the `{"ok": ...}` / `{"error": ...}` envelope.
fn envelope(result: Result<Value, ApiError>) -> String {
    match result {
        Ok(value) => json!({ "ok": value }),
        Err(error) => json!({ "error": error }),
    }
    .to_string()
}

/// Signs on. `options` is a JSON object; the reply's `ok` is
/// `{"handle": n, "uin": n}`.
pub fn connect(options: &str) -> String {
    envelope(api::connect(options))
}

/// Runs a client method; `args` is a JSON object (or empty).
pub fn call(handle: u64, method: &str, args: &str) -> String {
    envelope(api::call(handle, method, args))
}

/// Waits up to `timeout_ms` until some client has events or stopped; the
/// reply's `ok` is the list of their handles.
pub fn wait(timeout_ms: u32) -> String {
    envelope(api::wait(Duration::from_millis(timeout_ms.into())))
}

/// Returns up to `max_events` events, waiting up to `timeout_ms` for the
/// first. `0` returns at once.
pub fn poll(handle: u64, timeout_ms: u32, max_events: u32) -> String {
    let max = usize::try_from(max_events).unwrap_or(usize::MAX);
    envelope(api::poll(
        handle,
        Duration::from_millis(timeout_ms.into()),
        max,
    ))
}

/// Signs off and releases the handle.
pub fn close(handle: u64) -> String {
    envelope(api::close(handle))
}
