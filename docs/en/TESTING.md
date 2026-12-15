# Tests

| Kind | Where | Needs a server |
|---|---|---|
| unit: wire formats, charsets, statuses | `crates/oscar-proto/src/**` | no |
| unit: contact list rules, session | `crates/oscar-client/src/**` | no |
| doc tests from the documentation | `lib.rs` | no |
| live: the whole client scenario | `crates/oscar-client/tests/live.rs` | yes |

## Without a server

```sh
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all --check
```

Live tests skip themselves when the `OSCAR_TEST_*` variables are not set.

## With a live server

The script builds [open-oscar-server](https://github.com/mk6i/open-oscar-server)
from the sibling folder, runs it on `127.0.0.1:15190` with an empty database and
creates three accounts: `100001`, `100002`, `100003` with passwords `pw100001`
and so on.

```sh
scripts/test-server.sh start                      # or: start /path/to/open-oscar-server
OSCAR_TEST_HOST=127.0.0.1 OSCAR_TEST_PORT=15190 \
    cargo test -p oscar-client --test live
scripts/test-server.sh stop
```

Building the server needs Go. The tests sign on with the same accounts, so they
queue up behind a shared lock (`SERIAL`). The tests change data on the server,
so restart it with `start` before running them again: it deletes the database.
There is one more reason to restart: the server allows at most 10 sign-ons from
one IP, then one per minute.

### What `full_scenario` checks

1. Two users sign on, the contact list loads.
2. A group is created, a contact is added with an authorization request, the
   request is answered.
3. Messages both ways: Cyrillic with emoji, and ASCII.
4. "Typing…".
5. A status change reaches the contact.
6. Alias, moving between groups, renaming and deleting a group.
7. Ignore list, visible list, privacy mode.
8. Profile: basic info and "about", full and short profile.
9. Search by UIN and an empty search.
10. The "authorization required" flag.
11. Avatar: upload and download by a contact.
12. Offline message: the recipient signs off, gets a message, and after
    signing on again receives it with `offline == true`.
13. Removing a contact.

`extra_cases` checks the rest: the "more" and work profile sections, search by
e-mail and name, pre-authorization, idle, invisibility, the invisible list and
errors (`NotFound`, `AlreadyExists`, deleting a non-empty group).

`change_password` changes the password, signs on with the new one and restores
the old one. `wrong_password_is_refused` checks `Error::LoginRefused`.

## Example bot

```sh
scripts/test-server.sh start
cargo run -p oscar-client --example echo_bot -- 127.0.0.1 15190 100003 pw100003
```

Write to 100003 from any ICQ client and the bot answers with the same text. If
you restart the server, the bot reconnects by itself.

## Logs

The SDK logs through `tracing`. In the example, turn logs on like this:

```sh
RUST_LOG=oscar_client=debug cargo run -p oscar-client --example echo_bot -- ...
```

## CI and releases

GitHub Actions run everything; nothing is built or published by hand.

- `.github/workflows/ci.yml` runs `scripts/check.sh full` on every push to
  `main` and every pull request, with the live tests against a fresh
  `mk6i/open-oscar-server` (main).
- `.github/workflows/release.yml` makes a release. To release, raise
  `version` in `Cargo.toml` (and the versions in `java/pom.xml`,
  `dart/pubspec.yaml`, `flutter/pubspec.yaml`, `flutter/android/build.gradle`,
  `flutter/ios/jimm_oscar_flutter.podspec` and the docs; `check.sh` fails if a
  manifest differs from `Cargo.toml`), add a
  `## <version> — <date>` section to `CHANGELOG.md`, and push to `main`. The
  workflow builds the libraries on GitHub runners (Linux x86_64 and aarch64
  in Debian bullseye, macOS arm64, Android, iOS), runs CI, commits the
  prebuilt libraries in `php/lib` and the Flutter plugin, tags `v<version>`
  and `go/v<version>`, and creates the GitHub release with one download per
  language. It can also be started by hand from the Actions tab; a version
  that already has a tag is skipped.
