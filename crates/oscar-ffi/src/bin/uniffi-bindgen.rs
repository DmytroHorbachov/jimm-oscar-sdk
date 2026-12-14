//! Generates Kotlin, Swift and Python bindings from the compiled library.
//!
//! ```sh
//! cargo build -p oscar-ffi --release
//! cargo run -p oscar-ffi --features bindgen --bin uniffi-bindgen -- \
//!     generate --library target/release/libjimm_oscar.dylib --language kotlin --out-dir bindings/kotlin
//! ```

fn main() {
    uniffi::uniffi_bindgen_main();
}
