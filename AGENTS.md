# AGENTS.md

## Project overview

jimm-oscar-sdk is a client SDK for ICQ over the OSCAR protocol, built for
[open-oscar-server](https://github.com/mk6i/open-oscar-server) (expected in the
sibling folder `../open-oscar-server`). Rust core, with bindings for Kotlin,
Swift, Python (UniFFI), and PHP, Go, Java, Dart/Flutter (C ABI + FFI).

## Quick commands

| Task | Command |
|---|---|
| Build | `cargo build --workspace` |
| All offline checks | `scripts/check.sh quick` |
| Offline + live server checks | `scripts/check.sh full` |
| Unit and doc tests | `cargo test --workspace` |
| Lint (CI level) | `cargo clippy --workspace --all-targets -- -D warnings` (also with `--features oscar-client/tls`) |
| Format | `cargo fmt --all` |
| Local test server | `scripts/test-server.sh start` / `stop` |
| PHP native libraries | `scripts/build-php.sh host` |
| Kotlin/Swift/Python bindings | `scripts/build-bindings.sh host\|android\|apple` |
| Flutter plugin libraries | `scripts/build-flutter.sh android\|ios` |

Releases are made only by `.github/workflows/release.yml` (raise the version
and add a CHANGELOG section, push to `main`); do not build or publish them by
hand. See `docs/en/TESTING.md#ci-and-releases`.

Before handing work back, run the `check` skill (`.claude/skills/check`),
or `scripts/check.sh` directly.

## Crates and packages

| Path | Role |
|---|---|
| `crates/oscar-proto` | Sans-IO codec: FLAP, SNAC, TLV, typed messages. No sockets, no async, no tokio. |
| `crates/oscar-client` | Async tokio client. `session/actor.rs` owns the socket and the roster; `session/supervisor.rs` reconnects; `domain/` holds `Uin`, `Roster` (plan → server confirmation → apply). |
| `crates/oscar-ffi` | UniFFI bindings. Type translation only, no logic. |
| `crates/oscar-c` | C ABI with JSON in and out; numeric handles, `jimm_poll` instead of callbacks. `unsafe` is allowed only in `src/ffi.rs`. |
| `php/` | Composer package `jimm/oscar` (PHP 8.1+, FFI). Prebuilt libraries in `php/lib/<os>-<arch>/`. |
| `go/` | Go package (cgo, loads `libjimm_oscar_c` with `dlopen`). |
| `java/` | Java package (JNA); `java/build.sh` builds and tests without Maven. |
| `dart/` | Dart package (`dart:ffi`); every call runs on a helper isolate. |
| `flutter/` | Flutter plugin bundling `libjimm_oscar_c` for Android and iOS (`scripts/build-flutter.sh`). |
| `docs/ru`, `docs/en` | The same documents in Russian and English. |

## Conventions

- Rust edition 2024, MSRV in `Cargo.toml` (`rust-version`). Workspace lints:
  `unsafe_code = "forbid"`, `missing_docs`, clippy `pedantic`. Keep them
  clean; do not add `#[allow]` without a comment saying why.
- Errors use `thiserror`. Public enums that may grow are `#[non_exhaustive]`.
- Decoders must never panic on server data: no indexing, `unwrap` or
  unchecked arithmetic on input; return `DecodeError`.
- Byte order: big-endian everywhere except the ICQ envelope in family `0x15`
  (little-endian). Use the named `Reader`/`Writer` methods so the order is
  visible at the call site.
- Text: incoming bytes that are valid UTF-8 are UTF-8, otherwise the legacy
  charset (cp1251 by default); outgoing non-ASCII text is UTF-16BE.
- PHP: `declare(strict_types=1)`, PSR-4 (`Jimm\Oscar\` → `php/src/`), enums
  for fixed sets, exceptions extend `Exception\OscarException`.
- The C header `crates/oscar-c/include/jimm_oscar.h` and the `HEADER` in
  `php/src/Native.php` must declare the same functions; `go/native.go`,
  `java/.../NativeLib.java` and `dart/lib/src/native.dart` bind the same set.
- A new client method goes into every wrapper: PHP, Go, Java, Dart.

## Protocol work

Check every wire-format detail against the server source, not memory:
`../open-oscar-server/wire/snacs.go` for layouts and
`../open-oscar-server/foodgroup/*.go` for behaviour (flags, request ids,
multi-part replies, charsets). Notes on the server's quirks are in
`docs/en/PROTOCOL.md`.

## Documentation

`docs/ru` and `docs/en` hold the same set of files. Change both languages in
the same change. Method names, event fields, defaults and timeouts in the
docs must match the code. Code comments link to `docs/en/`.

## Tests

- Unit tests sit next to the code; live tests are in
  `crates/oscar-client/tests/live.rs` and `php/tests/live_test.php`.
- Live tests share accounts `100001`–`100003` (passwords `pw100001`…), run
  one at a time behind the `SERIAL` lock, and change server data. The server
  allows 10 sign-ons per IP, then one per minute: start a fresh server before
  each suite (`scripts/check.sh live` does this).
- `php/tests/smoke_test.php` runs against a real server with credentials from
  `JIMM_HOST`, `JIMM_PORT`, `JIMM_TLS`, `JIMM_UIN`, `JIMM_PASSWORD`. Run it only
  when the user provides them.

## Safety rules

- Never write real UINs, passwords or tokens into files, commits or logs. Use
  environment variables; `.env` is git-ignored.
- Do not edit `../open-oscar-server`; it is a separate project.
- Do not commit or push unless asked. Do not commit `target/`, `out/`,
  `bindings/`, `.oscar-test/` or local report files.
