# Changelog

Versions follow [semver](https://semver.org) for 0.x: a patch release does
not break code that built before, a minor release may. What breaks is listed
under **Breaking** in the release's section.

## 0.7.4 — 2026-12-21

- `traffic()`: bytes a client sent and received since `connect`, over every
  connection (login server, main connection, reconnects), counted below TLS
  as they go over the network. The SDK only counts; storing and showing the
  numbers is the app's job. Rust `Client::traffic() -> Traffic`; C
  `traffic`; Go `Traffic()`; Dart, Java, PHP, Kotlin and Swift `traffic()`.

## 0.7.3 — 2026-12-21

- Dart and Flutter: cancelling an `events()` subscription while no events
  arrive no longer hangs until the next event or `close()`; it returns
  within the poll timeout (500 ms by default) and the client keeps working.
  The stream also still ends when the client is closed.

## 0.7.2 — 2026-12-21

- White Pages search, the one jimmapp uses: several criteria at once —
  UIN, nickname, first and last name, e-mail, city, keyword (the server
  matches it against interests), online only, and everyone. Rust
  `SearchQuery::WhitePages(WhitePagesQuery { .. })`; C `search_white_pages`;
  Go `SearchWhitePages`; Dart, Java, PHP, Kotlin and Swift
  `searchWhitePages`. The request is byte for byte what jimmapp sends.
  Results carry online, gender and age, as the other searches do.

**Breaking**, though this is a patch release: Rust code with an exhaustive
`match` on `SearchQuery` needs an arm for `WhitePages`.

## 0.7.1 — 2026-12-21

- The `capabilities` connect option in the C library and every wrapper: an
  application's own 16-byte tags (at most 16), announced on top of the client
  profile, so other clients know what this one understands, such as calls
  sent with `send_custom`. Until now only Rust could announce them. They stay
  when the status or mood changes. In Go `Options.Capabilities`, Dart
  `ConnectOptions(capabilities:)`, Java `Options.capabilities(...)`, PHP
  `'capabilities' => [...]`, Kotlin and Swift `ConnectOptions.capabilities`.
- Presence in JSON and in Kotlin and Swift now carries `capabilities`: what
  the contact's client announced (hex in JSON, bytes in Kotlin and Swift).
  Rust had it as `OnlineInfo::capabilities`; the other languages could not
  see it.

**Breaking**, though this is a patch release: Kotlin and Swift code that
builds a `PresenceInfo` itself (in tests, say) must pass `capabilities`.

## 0.7.0 — 2026-12-21

- `send_custom(to, capability, payload)` and `Event::CustomReceived`: an
  application's own data between clients, for calls, read receipts or
  anything else. It travels as a channel 2 message under the application's
  16-byte capability with the payload in TLV `0x2711`, byte for byte as
  jimmapp sends its calls and read receipts. Up to 8000 bytes, not split,
  not stored by the server. In the C library the capability is 32 hex digits
  and the payload base64; in all wrappers: `sendCustom`, Go `SendCustom`,
  event `custom`.

- `jimm_wait(timeout_ms)` in the C library: waits until some client has
  queued events or stopped and returns their handles, so one thread can
  watch every client and read each with `jimm_poll(handle, 0, max)`. Bound
  in every wrapper; `Events::set_waker` in the Rust client is what it is
  built on.
- Go: `Poll` and `Events` no longer block a thread per client and wake it
  twice a second. One goroutine waits in `jimm_wait` for all clients of the
  process. With 500 idle clients in one process the CPU use falls from
  5.4 s a minute to nothing `ps` can see in 30 s, and the threads from 514
  to 34.
- `bench/`: benchmarks against JOscarLib, the Java library the Jimm bots used
  before; results in `bench/results/`.
- Message ids: every message carries its OSCAR cookie, the 8-byte number the
  sender picks. `send_message` returns it, `MessageAcked` and the incoming
  `Message` carry it (`id`), so both sides can refer to the same message for
  their own read receipts, edits or deletes. In the C library and the
  wrappers it is 16 hex digits. Go keeps `SendMessage` as it was and adds
  `SendMessageWithID`; in Rust `send_message` now returns `u64` instead of
  `()`.
- Five more statuses, from ICQ 6 and QIP: `Lunch`, `Evil`, `Depression`,
  `AtHome`, `AtWork`. Clients older than those see lunch as away and the rest
  as online.
- `clear_avatar()`: removes your avatar, as AIM and ICQ clients do, by storing
  the well-known "no icon" id. In all wrappers: `clearAvatar`, Go
  `ClearAvatar`.

**Breaking**

- Rust: `Client::send_message` returns the message id (`u64`) instead of `()`.
- Rust: `Event::MessageAcked` has an `id` field: a pattern `{ to }` becomes
  `{ to, .. }` or `{ to, id }`. `Message` has an `id` field too.
- Rust and Dart: `Status` has five more values; an exhaustive `match` or
  `switch` needs them.
- Dart, Java, PHP, Kotlin and Swift: `sendMessage` returns the id instead of
  nothing. Code that ignores the result is unaffected.

## 0.6.0 — 2026-12-17

- `watch_presence(uins)`: the presence of people who are not contacts, as
  `PresenceChanged`, without changing the contact list. It lasts until the
  connection ends. In all wrappers: `watchPresence`, Go `WatchPresence`.
- macOS 27 refused to load a dylib built by some Rust releases (Homebrew's
  1.95): their `strip` left the string table misaligned ("mis-aligned LINKEDIT
  string pool"). On Apple targets `.cargo/config.toml` now has Apple's linker
  drop the symbols instead. Released libraries were not affected: CI builds
  them with rustup's toolchain.
- The Flutter plugin's `build.gradle` and podspec said 0.2.0; they now carry
  the package version, and `check.sh` checks every manifest against
  `Cargo.toml`.

## 0.5.0 — 2026-12-15

For messenger apps: the texts behind a status, as QIP, Miranda and Jimm show them.

- Away message: `set_away_message` (up to 1024 bytes), `Config::with_away_message`.
  The server holds it only while the status is Away, N/A, Occupied or DND:
  in other statuses it would mark the user as away for AIM clients.
- `fetch_away_message(uin)`: asks the server, and if the contact is away in a
  client that keeps the message to itself (QIP, Miranda, Jimm, &RQ), asks that
  client over the server relay. `None` if there is none or no answer in 5 s.
- X-status title and description (Xtraz): `set_x_status_text`,
  `Config::with_x_status_text`, `fetch_x_status_text(uin)` returning
  `XStatusText { title, description }`. Both the ICQ form and jimmapp's short
  form are read and answered.
- The SDK answers these questions from other clients by itself and reports
  them as `Event::StatusRequested { uin, what }` (the "magic eye").
- Text that old clients send over channel 2 to get a delivery receipt is now
  delivered as a message and acknowledged; before, it was dropped. It mattered
  when presenting as QIP or Miranda.
- The SDK announces the server relay and Xtraz capabilities, so these clients
  know they can ask.
- C/JSON API: options `away_message`, `x_status_title`, `x_status_description`;
  methods `set_away_message`, `set_x_status_text`, `fetch_away_message`,
  `fetch_x_status_text`; event `status_requested`. PHP, Go, Java, Dart,
  Kotlin, Swift and Python get the same.
- `oscar-proto`: module `messages::relay`; `locate::SetAwayMessage`,
  `AwayMessageQuery`, `UserInfoReply` (`Incoming::UserInfo`);
  `icbm::ClientError` gains `channel` and `data`; `LegacyCharset::encode`.

**Breaking**: `oscar-proto` only — code that builds an `icbm::ClientError`
must set `channel` and `data`.
- README rewritten for app developers, with release downloads and CI.

## 0.4.0 — 2026-12-15

For messenger apps: what the user sees in the contact list.

- Status text: `set_status_text` (up to 251 bytes of UTF-8), and a contact's
  text in `OnlineInfo::status_text`. Kept across reconnects.
- X-status (36 mood icons, as in Jimm, QIP and Miranda): `XStatus`,
  `set_x_status`, `OnlineInfo::x_status`. Kept across reconnects.
- The contact's client: `OnlineInfo::client` (`name`, `version`), guessed from
  capabilities, short capabilities and direct-connection fingerprints by the
  rules of Jimm. `OnlineInfo::capabilities` has the raw list.
- Which client to present as: `Config::with_profile`, presets in
  `KnownClient` (Jimm by default, Miranda, QIP 2005, QIP Infium, ICQ 6, …).
  The SDK now sends direct-connection info with the preset's fingerprints.
- Contact list cache: `Roster::to_cache` and `Config::with_roster_cache`.
  Sign-on asks the server whether the list changed (`0x13/0x05`) and skips
  the download if not; reconnects do the same with the current list.
- `Config::with_status_text` and `with_x_status` set both from sign-on on.
- C/JSON API: options `client_profile`, `status_text`, `x_status`,
  `roster_cache`; methods `set_status_text`, `set_x_status`, `roster_cache`;
  `jimm_call(0, "client_profiles" | "x_statuses")` work without a connection.
  `presence` has `status_text`, `x_status`, `client`.
- PHP, Go, Java, Dart, Kotlin, Swift and Python get the same.

**Breaking**

- Rust: `OnlineInfo` is now `#[non_exhaustive]`: it cannot be built outside
  the crate, and a pattern needs `..`.
- `oscar-proto`: `Incoming::FeedbagNotModified` carries `last_update` and
  `count`; `SetStatus` has a `dc_info` field.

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
- Composer archives leave out `go/`, `java/`, `dart/` and `flutter/`.

**Breaking**

- `change_password` fails without TLS unless
  `allow_password_change_without_tls` is set, and accepts only 6–8 ASCII
  characters.
- `oscar-proto`: `icq::Request::SetPassword` holds a `Password` instead of a
  `String`.
- Go: `Load` with another path after the library was loaded returns
  `ErrInvalidArgument`.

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
