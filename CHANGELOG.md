# Changelog

## 0.3.1 — 2026-12-15

- `change_password`: when the server explicitly refuses the change, the new
  password is forgotten, so a later reconnect does not try it.
- Java: a client found by the garbage collector is signed off on its own
  thread, not on the shared `Cleaner` thread.
- Dart: if the helper isolate cannot start, its port is closed so the program
  can exit.
- Release downloads: `scripts/release-assets.sh` builds one archive per
  language (C library, PHP, Java, Kotlin/Android, Swift/Apple, Python, Go,
  Dart, Flutter, Rust) plus `SHA256SUMS`.
- `build-flutter.sh` no longer stops silently when one of the usual NDK
  folders is missing.

## 0.3.0 — 2026-12-15

All crates and the native library are now 0.3.0 (`jimm_version()` reports
`0.3.0`); every package version follows it.

- Events: the queue keeps at most 10 000 unread events (`EVENT_QUEUE_LIMIT`).
  When it is full the oldest are dropped and a new `events_dropped` event
  (`EventsDropped { count }`) comes first.
- Go, Java and Dart: a client dropped without `close` is signed off when the
  garbage collector finds it (`SetFinalizer`, `Cleaner`, `Finalizer`).
- Dart: `poll` and `events()` use one long-lived helper isolate per client
  instead of a new isolate per call.
- Go: `Load` with another path after the library was loaded returns
  `ErrInvalidArgument` instead of being ignored.
- `change_password` needs TLS, or the new option
  `allow_password_change_without_tls`, because the new password is sent in
  clear text. It accepts only 6–8 ASCII characters. If its reply never comes,
  a reconnect refused with the old password retries with the new one.
- The password no longer shows in `Debug` output of `ConnectOptions` (FFI) and
  `icq::Request::SetPassword` (now `Password`, a redacting wrapper).
- BOS addresses in IPv6 form (`[::1]:5191`) are parsed correctly.
- C library: `jimm_close` in a forked child no longer takes the client lock.
- README no longer says the password never crosses the network; GUIDE and the
  language guides recommend TLS.
- Composer archives leave out `go/`, `java/`, `dart/`, `flutter/` and
  `REVIEW_PROMPT.md`.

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
