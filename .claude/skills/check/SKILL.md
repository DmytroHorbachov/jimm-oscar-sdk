---
name: check
description: Verify jimm-oscar-sdk before handing work back - formatting, clippy (with and without TLS), unit and doc tests, rustdoc, PHP lint, C header vs PHP FFI declarations, ru/en docs parity, git hygiene, and live Rust and PHP tests against a local open-oscar-server. Use after changing code, docs or scripts in this repo, before a commit or PR, or when asked to "run the checks", "проверить", "прогнать тесты".
---

# Checking jimm-oscar-sdk

All checks live in `scripts/check.sh`. Run it; do not retype the commands.

## 1. Pick the mode

| Change | Command |
|---|---|
| Docs, comments, PHP wrappers only | `scripts/check.sh quick` |
| Anything in `crates/` or `php/src/` | `scripts/check.sh full` |
| The user gave real server credentials in the environment | `scripts/check.sh smoke` (read-only) |

`quick` needs no server. `live` and `full` build `../open-oscar-server` (needs
Go) and start it on `127.0.0.1:15190`. The script stops the server when it
finishes.

## 2. What `quick` covers

- `cargo fmt --check`
- `cargo clippy -D warnings`, plain and with `--features oscar-client/tls`
- `cargo test --workspace` with `OSCAR_TEST_*` unset (unit + doc tests)
- `cargo doc` with `RUSTDOCFLAGS=-D warnings`
- MSRV (`rust-version` from `Cargo.toml`) if that toolchain is installed
- `cargo audit` if installed
- `php -l` and `declare(strict_types=1)` in every PHP file
- the C declarations in `crates/oscar-c/include/jimm_oscar.h` match
  `php/src/Native.php`
- `docs/ru` and `docs/en` contain the same files
- nothing from `target/`, `out/`, `bindings/`, `.oscar-test/`, `.env` or
  `*.sqlite` is tracked; no real `JIMM_UIN=`/`JIMM_PASSWORD=` values in files

`live` adds: Rust live tests (`crates/oscar-client/tests/live.rs`), then a
fresh server and `php/tests/live_test.php`, then a scan of the server log for
`WARN`/`ERROR`.

## 3. Read the result

The script prints `ok` / `FAILED` / `skipped (...)` per step, the tail of each
failed step's log, and a log folder. Report skipped steps to the user with
their reason; a skip is not a pass.

Known causes of live failures that are not SDK bugs:

- **`go build` fails in `../open-oscar-server`.** That repo may have local
  edits. Do not edit it. Test against its last commit instead:
  ```sh
  D=$(mktemp -d) && git -C ../open-oscar-server archive HEAD | tar -x -C "$D"
  OSCAR_SERVER_SRC="$D" scripts/check.sh live
  ```
- **`LoginRefused(RateLimited)` or `Connection reset by peer` at sign-on.**
  The server allows 10 sign-ons per IP, then one per minute. Each suite needs
  a fresh server; the script restarts it between suites. If it still happens,
  another server holds port 15190: find it with `lsof -i :15190` and stop it
  only if this session started it.
- **`address already in use`.** Same cause; the script waits for the ports,
  but an unrelated process may hold them.

## 4. What the script cannot check

Do these by reading the diff:

- **Protocol changes** (`crates/oscar-proto`, `login.rs`, `session/`): check
  the layout against the server source, not memory:
  `../open-oscar-server/wire/snacs.go` (structs),
  `../open-oscar-server/foodgroup/*.go` (behaviour, flags, request ids).
  Write down the file and line you checked.
- **Docs**: a change in `docs/ru/X.md` needs the same change in `docs/en/X.md`
  and the other way round. Method names, event fields, defaults and timeouts
  in the docs must match the code.
- **Public API**: new public enums get `#[non_exhaustive]`; a new client
  method is added to `oscar-c/src/api.rs` (dispatch), `php/src/Client.php`,
  `oscar-ffi/src/lib.rs` and both `docs/*/PHP.md` and `docs/*/GUIDE.md`.
- **FFI**: `unsafe` only in `crates/oscar-c/src/ffi.rs`, each block with a
  `// SAFETY:` comment; every exported function goes through `guarded`.
- **Panics on network input**: no indexing, `unwrap` or unchecked arithmetic
  on data from the server; decoders return `DecodeError`.

## 5. Rules

- Never write a UIN, password or host of a real account into a file, a commit
  or a command line saved in the repo. `smoke` reads them from the
  environment only, and only when the user provided them.
- Do not commit or push unless the user asks.
- Stop only the test server this session started (`scripts/test-server.sh
  stop`).
