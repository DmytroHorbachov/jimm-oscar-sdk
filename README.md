# jimm-oscar-sdk

The ICQ client core for messenger apps on [jimm.online](https://jimm.online)
and any server running [open-oscar-server](https://github.com/mk6i/open-oscar-server).

Everything a classic ICQ client does on the wire is implemented once, in
Rust, and tested against a real server on every commit: sign-on, contact
list, presence, messages, statuses, authorization, profiles and avatars. An
app adds only its UI: Kotlin for Android, Swift for iOS and macOS, or
Flutter for both. Bots and services use the same core from PHP, Go, Java or
Python.

[![Release](https://img.shields.io/github/v/release/DmytroHorbachov/jimm-oscar-sdk)](https://github.com/DmytroHorbachov/jimm-oscar-sdk/releases)
[![CI](https://github.com/DmytroHorbachov/jimm-oscar-sdk/actions/workflows/ci.yml/badge.svg)](https://github.com/DmytroHorbachov/jimm-oscar-sdk/actions/workflows/ci.yml)
![License: MIT](https://img.shields.io/badge/license-MIT-blue)

## What an app gets

| Area | What you get |
|---|---|
| Sign-on | MD5 login and TLS. If the connection drops, the client reconnects with backoff and keeps the status, texts and contact list. Use TLS: without it a recorded login can be cracked offline |
| Contact list | Groups and contacts: add, remove, rename, move. Aliases and "awaiting authorization". Cached between runs, so an unchanged list is not downloaded again |
| Presence | For every contact, and for anyone else on request (`watch_presence`), as events: Online, Away, N/A, Occupied, DND, Free for chat, Invisible, and the ICQ 6 / QIP statuses Lunch, Evil, Depression, At home and At work, plus idle time, online since and avatar |
| Statuses | Status text, x-status (36 mood icons, as in Jimm, QIP and Miranda) with its title and description, and away message. Set your own and read contacts', from the server or straight from their QIP, Miranda or Jimm. An event tells you who read yours |
| Clients | Detects a contact's client (QIP, Miranda, Jimm, ICQ 6, Kopete, …). Presents itself as Jimm or one of 15 presets |
| Messages | Send and receive, including UTF-16, emoji and cp1251 from old clients. Delivery acks, "typing…", auto-replies, and messages that old clients relay through the server. Every message has an id (its OSCAR cookie) that sender and recipient both see, to build read receipts or edits on |
| Your own data | `send_custom`: your app's own bytes under its own 16-byte tag, for calls, read receipts or anything else, in the same channel 2 form jimmapp uses. Announce your tags with the `capabilities` option and see others' in their presence, so each side knows what the other understands |
| Offline | Offline messages fetched after sign-on, then deleted on the server |
| Authorization | Request, reply, "you were added", pre-authorization, remove yourself from someone's list |
| Privacy | Ignore list, visible and invisible lists, privacy modes, "authorization required", web aware |
| Traffic | `traffic()`: bytes sent and received over the network, every connection and reconnect, TLS included. The app stores and shows them |
| Directory and profile | Search by UIN, e-mail or name, or by several criteria at once (White Pages: names, e-mail, city, keyword, online only, everyone), as jimmapp searches. Short and full profiles, editing your own, changing the password |
| Avatars | Upload or remove your own, download contacts' |

## Platforms

| Language | Package | Status |
|---|---|---|
| Kotlin / Android | `.so` + Kotlin bindings (UniFFI) | builds for arm64-v8a, armeabi-v7a, x86_64 |
| Swift / iOS, macOS | `JimmOscar.xcframework` + Swift bindings (UniFFI) | builds |
| Dart / Flutter | `jimm_oscar` + plugin `jimm_oscar_flutter` (Android, iOS) | Dart tested on a live server; Flutter app builds for Android and iOS |
| Rust | crate `oscar-client` (async, tokio) | tested on a live server |
| Python | module + `.dylib`/`.so` (UniFFI) | tested on a live server |
| PHP 8.1+ | Composer package `jimm/oscar` (FFI, libraries included) | tested on a live server, Linux and macOS |
| Go 1.23+ | `github.com/DmytroHorbachov/jimm-oscar-sdk/go` (cgo) | tested on a live server |
| Java 11+ | `io.github.dmytrohorbachov:jimm-oscar` (JNA, libraries in the jar) | tested on a live server |
| C and anything with an FFI | `crates/oscar-c`, JSON in and out | the base of PHP, Go, Java and Dart |

## Downloads

Every [release](https://github.com/DmytroHorbachov/jimm-oscar-sdk/releases)
has one archive per language, plus `SHA256SUMS`:

- for apps: `android`, `apple` (xcframework and Swift), `flutter`, `dart`;
- for services and bots: `rust`, `php`, `go`, the Java `.jar`, and `python`
  and `c` for each platform.

GitHub Actions builds them from the tagged commit after every check has
passed. Nothing is built by hand.

## Quick start

Keep UINs and passwords out of code. Read them from settings, the keychain
or the environment.

### Kotlin (Android)

```kotlin
class ChatViewModel : ViewModel(), EventListener {
    private var client: JimmClient? = null
    val contacts = MutableStateFlow<RosterInfo?>(null)

    fun login(uin: UInt, password: String, cache: ByteArray?) = viewModelScope.launch {
        client = JimmClient.connect(
            ConnectOptions(
                host = "jimm.online", port = 5190u, uin = uin, password = password,
                statusText = "на связи", rosterCache = cache,
            ),
            this@ChatViewModel,
        )
    }

    override fun onEvent(event: SdkEvent) {
        when (event) {
            is SdkEvent.RosterLoaded -> contacts.value = event.roster
            is SdkEvent.PresenceChanged -> { /* status, status text, x-status, client of event.uin */ }
            is SdkEvent.MessageReceived -> { /* show event.message */ }
            is SdkEvent.StatusRequested -> { /* event.uin read your status */ }
            else -> {}
        }
    }

    fun send(to: UInt, text: String) = viewModelScope.launch { client?.sendMessage(to, text) }
    fun moodOf(uin: UInt) = viewModelScope.launch { client?.fetchXStatusText(uin) }
}
```

Build and setup: [docs/en/BINDINGS.md](docs/en/BINDINGS.md#android). All
scenarios: [docs/en/GUIDE.md](docs/en/GUIDE.md).

### Swift (iOS, macOS)

```swift
let client = try await JimmClient.connect(
    options: ConnectOptions(host: "jimm.online", port: 5190, uin: uin, password: password),
    listener: listener
)
try await client.setStatus(status: .away)
try await client.setAwayMessage(text: "Back at five")
let away = try await client.fetchAwayMessage(uin: 100002)
try await client.sendMessage(to: 100002, text: "Hello 👋")
```

Build and setup: [docs/en/BINDINGS.md](docs/en/BINDINGS.md#ios-and-macos).

### Flutter

```yaml
dependencies:
  jimm_oscar_flutter:
    git: { url: https://github.com/DmytroHorbachov/jimm-oscar-sdk, path: flutter, ref: v0.7.4 }
```

```dart
final client = await JimmClient.connect('jimm.online', 5190, uin, password,
    const ConnectOptions(statusText: 'на связи', xStatus: 10));
client.events().listen((e) {
  switch (e.type) {
    case EventType.rosterLoaded: // e.data['roster']
    case EventType.presenceChanged: // e.data['presence']
    case EventType.message: // e.sender, e.text
  }
});
final mood = await client.fetchXStatusText(100002); // {title, description} or null
```

Guide: [docs/en/DART.md](docs/en/DART.md). Example app: [`flutter/example`](flutter/example/lib/main.dart);
without Flutter: [`dart/example/echo_bot.dart`](dart/example/echo_bot.dart).

### Rust

```toml
[dependencies]
oscar-client = { git = "https://github.com/DmytroHorbachov/jimm-oscar-sdk", tag = "v0.7.4" }
tokio = { version = "1", features = ["full"] }
```

```rust
use oscar_client::{Client, Config, Credentials, Event};

let config = Config::new("jimm.online", 5190).with_away_message("Back at five");
let (client, mut events) = Client::connect(config, Credentials::new(uin, password)).await?;
while let Some(event) = events.recv().await {
    match event {
        Event::RosterLoaded(roster) => { /* groups and contacts */ }
        Event::PresenceChanged { uin, presence } => { /* … */ }
        Event::MessageReceived(msg) => { client.send_message(msg.from, "got it").await?; }
        _ => {}
    }
}
```

Example: [`crates/oscar-client/examples/echo_bot.rs`](crates/oscar-client/examples/echo_bot.rs).

### Bots: PHP, Go, Java

Bots use the same core through a JSON API and a polling loop. An echo bot in PHP:

```sh
composer require jimm/oscar   # add the repository as vcs, see docs/en/PHP.md
```

```php
$client = Jimm\Oscar\Client::connect('jimm.online', 5190, (int) getenv('JIMM_UIN'), getenv('JIMM_PASSWORD'));
foreach ($client->events() as $event) {
    if ($event['type'] === 'message' && $event['kind'] !== 'auto_reply') {
        $client->sendMessage($event['sender'], 'echo: ' . $event['text']);
    }
}
```

Go (`go get github.com/DmytroHorbachov/jimm-oscar-sdk/go@v0.7.4`) and Java
work the same way. Guides: [PHP](docs/en/PHP.md), [Go](docs/en/GO.md),
[Java](docs/en/JAVA.md). Examples: [`php/examples`](php/examples/echo_bot.php),
[`go/examples`](go/examples/echobot/main.go) and
[`java/examples`](java/examples/EchoBot.java).

## Your own features: capabilities and custom data

Calls, read receipts, reactions: anything two of your clients agree on can
travel over plain OSCAR, with no change to the server.

1. **Pick a tag**: 16 bytes, starting with your app's name, such as
   `MyAppCalls000001`. Two apps with the same tag would read each other's
   data as their own.
2. **Announce it at sign-on** (`capabilities` option, up to 16 tags). Others
   see it in your presence and know whom to offer the feature.
3. **Send your bytes** under that tag with `sendCustom` (up to 8000 bytes,
   not stored by the server: the recipient must be online). They arrive as a
   `custom` event with the tag and the payload.

```dart
final calls = ascii.encode('MyAppCalls000001');
final client = await JimmClient.connect(host, 5190, uin, password,
    ConnectOptions(capabilities: [calls]));

// show the call button only to contacts whose client understands it
final hex = calls.map((b) => b.toRadixString(16).padLeft(2, '0')).join();
bool canCall(Map<String, Object?> presence) =>
    (presence['capabilities'] as List? ?? const []).contains(hex);

await client.sendCustom(100002, calls, utf8.encode('{"offer":"..."}'));

client.events().listen((e) {
  if (e.type == EventType.custom && e.capability == hex) {
    final offer = utf8.decode(e.payload!); // from e.sender
  }
});
```

Go: `Options{Capabilities: [][16]byte{tag}}`, `SendCustom(to, tag, payload)`,
`EventCustom`. Rust: `config.profile.capabilities`, `send_custom`,
`Event::CustomReceived`. Details: [GUIDE.md](docs/en/GUIDE.md), section
"Your own data".

## Running it well

- **One client per account, for the life of the app or process.** It keeps the
  connection, answers keep-alives and reconnects by itself.
- **Read events continuously.** They queue until you read them.
- **Many clients in one process are fine.** In Go, idle clients cost no CPU:
  one goroutine waits for all of them (`jimm_wait`). In another language, use
  `jimm_wait` the same way instead of a blocking poll per client.
- **Keep the contact list cache** (`roster_cache`) between runs. Sign-on is
  faster and uses less mobile traffic.
- **Mind the sign-on limit.** open-oscar-server allows 10 sign-ons per IP,
  then one per minute.
- **A timeout on send is not a failure.** The message may still arrive. Do not
  resend blindly.
- **Terminal disconnects.** After `signed_on_elsewhere`, `login_refused` or
  `gave_up` the client stops. Create a new one if you need to.
- **TLS.** Use it where the server offers it (port 5193 on icq.jimm.online).

## Versions

Releases follow [semver](https://semver.org) for 0.x: a patch release
(0.7.2 → 0.7.4) never breaks code that built before; a minor release
(0.7 → 0.8) may, and its [CHANGELOG](CHANGELOG.md) section says what under
**Breaking**. Pin a tag (`ref: v0.7.4`, `@v0.7.4`) rather than a branch.

## Documentation

| Document | For |
|---|---|
| [GUIDE.md](docs/en/GUIDE.md) | app developers: every scenario with Rust, Kotlin and Swift examples |
| [BINDINGS.md](docs/en/BINDINGS.md) | building for Android, iOS, macOS, Python, Flutter |
| [DART.md](docs/en/DART.md) | Dart and Flutter |
| [PHP.md](docs/en/PHP.md), [GO.md](docs/en/GO.md), [JAVA.md](docs/en/JAVA.md) | PHP, Go and Java, bots on a server |
| [ARCHITECTURE.md](docs/en/ARCHITECTURE.md) | how the SDK is built inside, and why |
| [PROTOCOL.md](docs/en/PROTOCOL.md) | protocol notes and server quirks |
| [TESTING.md](docs/en/TESTING.md) | tests, CI and releases |
| [CHANGELOG.md](CHANGELOG.md) | what changed in each version |
| [bench/](bench/README.md) | benchmarks against JOscarLib (Java): how to run, [latest results](bench/results/RESULTS.md) |

The same documents in Russian: [docs/ru/](docs/ru/). Rules for AI agents
working on the code: [AGENTS.md](AGENTS.md).

## Repository layout

```
crates/
  oscar-proto/    sans-IO protocol codec: bytes <-> typed messages
  oscar-client/   async client: session, contact list, events, reconnect
  oscar-ffi/      Kotlin, Swift and Python bindings (UniFFI)
  oscar-c/        C library with JSON in and out
flutter/          Flutter plugin: native libraries for Android and iOS, example app
dart/             Dart package (dart:ffi)
php/              PHP package: classes, prebuilt libraries, examples, tests
go/               Go package (cgo)
java/             Java package (JNA)
bench/            benchmarks against JOscarLib, with results
docs/             documentation: en/ and ru/
scripts/          checks, test server, builds for every platform
.github/          CI and release workflows
```

## Development

```sh
cargo build --workspace
scripts/check.sh quick    # fmt, clippy, unit and doc tests, Go/Java/Dart/Flutter checks
scripts/check.sh full     # + live tests of every language against a local open-oscar-server
```

`full` expects open-oscar-server sources in `../open-oscar-server` (or
`OSCAR_SERVER_SRC`) and Go to build them. Rust 1.88 or newer.

CI runs `check.sh full` on every push and pull request. A release starts when
the version in `Cargo.toml` changes on `main`. The release workflow then:

1. builds the libraries for Linux, macOS, Android and iOS;
2. commits them and tags `v<version>`;
3. publishes the archives.

See [TESTING.md](docs/en/TESTING.md#ci-and-releases).

## License

[MIT](LICENSE).
