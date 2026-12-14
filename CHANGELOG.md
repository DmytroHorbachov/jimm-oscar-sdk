# Changelog

## 0.2.0 — 2026-12-15

New language packages on the C library (`crates/oscar-c`). The Rust crates and
the native library are unchanged since 0.1.0 (`jimm_version()` still reports
`0.1.0`).

- **Go**: package `github.com/DmytroHorbachov/jimm-oscar-sdk/go` (cgo,
  `dlopen`), typed events, `errors.Is` sentinels, range-over-func `Events`.
  Guide: `docs/en/GO.md`.
- **Java**: `io.github.dmytrohorbachov:jimm-oscar` on JNA; the jar carries the
  native library for Linux x86_64/aarch64 and macOS arm64. Guide:
  `docs/en/JAVA.md`.
- **Dart**: package `jimm_oscar` on `dart:ffi`; every call runs on a helper
  isolate. Guide: `docs/en/DART.md`.
- **Flutter**: plugin `jimm_oscar_flutter` that bundles the library for Android
  (arm64-v8a, armeabi-v7a, x86_64) and iOS (device, simulator), plus an
  example chat app.
- Rebuilt Android (`jniLibs`) and Apple (`JimmOscar.xcframework`) artifacts for
  the Kotlin and Swift bindings.
- `scripts/check.sh` runs Go, Java, Dart and Flutter checks and their live
  tests; `scripts/build-flutter.sh` builds the plugin's libraries.
- README in English with examples for every language; `LICENSE` (MIT).

## 0.1.0 — 2026-12-14

First release: Rust core (`oscar-proto`, `oscar-client`), Kotlin, Swift and
Python bindings (UniFFI), C ABI and the PHP package `jimm/oscar`.
