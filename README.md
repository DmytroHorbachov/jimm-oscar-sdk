# jimm-oscar-sdk

A production-ready ICQ client core for [jimm.online](https://jimm.online) and
any server running [open-oscar-server](https://github.com/mk6i/open-oscar-server).

The OSCAR protocol (FLAP, SNAC, TLV, MD5 sign-on, server-side contact list,
offline messages) is implemented once, in Rust, and tested against a real
server. Your app only needs a UI or bot logic, in the language you already use.

[![Release](https://img.shields.io/github/v/release/DmytroHorbachov/jimm-oscar-sdk)](https://github.com/DmytroHorbachov/jimm-oscar-sdk/releases)
![License: MIT](https://img.shields.io/badge/license-MIT-blue)

## Platforms

| Language | Package | Status |
|---|---|---|
| Rust | crate `oscar-client` (async, tokio) | tested on a live server |
| Kotlin / Android | `.so` + Kotlin bindings (UniFFI) | builds for arm64-v8a, armeabi-v7a, x86_64 |
| Swift / iOS, macOS | `JimmOscar.xcframework` + Swift bindings (UniFFI) | builds |
| Python | module + `.dylib`/`.so` (UniFFI) | tested on a live server |
| PHP 8.1+ | Composer package `jimm/oscar` (FFI, libraries included) | tested on a live server, Linux and macOS |
| Go 1.23+ | `github.com/DmytroHorbachov/jimm-oscar-sdk/go` (cgo) | tested on a live server |
| Java 11+ | `io.github.dmytrohorbachov:jimm-oscar` (JNA, libraries in the jar) | tested on a live server |
| Dart / Flutter | `jimm_oscar` + plugin `jimm_oscar_flutter` (Android, iOS) | Dart tested on a live server; Flutter app builds for Android and iOS |
| C and anything with an FFI | `crates/oscar-c`, JSON in and out | the base of PHP, Go, Java and Dart |

## Features

| Area | What you get |
|---|---|
| Sign-on | MD5 login, TLS, automatic reconnect with backoff, status kept across reconnects. Use TLS: without it a recorded login can be cracked offline and the session taken over |
| Messages | send and receive, UTF-16 and emoji, cp1251 from old clients, server delivery acks, "typing…", auto-replies |
| Offline | offline messages fetched and deleted after sign-on |
| Status | Online, Away, N/A, Occupied, DND, Free for chat, Invisible, idle time; status text and x-status (36 moods), own and contacts' |
| Clients | tells which client a contact uses (QIP, Miranda, Jimm, ICQ 6, Kopete, …); presents itself as Jimm or one of 15 presets |
| Contact list | groups (create, rename, delete), contacts (add, remove, rename, move), aliases; cache between runs: an unchanged list is not downloaded again |
| Authorization | request, reply, "you were added", pre-authorization, remove yourself from someone's list |
| Privacy | ignore, visible and invisible lists, privacy modes, "authorization required", web aware |
| Directory | search by UIN, e-mail, name; short and full profiles |
| Profile | edit basic, more, work info and "about me"; change password |
| Avatars | upload your own, download others' |

## Quick start

Every example is an echo bot: it signs on and answers each message with its
own text. Keep credentials in the environment, never in code.

### Rust

```toml
[dependencies]
oscar-client = { git = "https://github.com/DmytroHorbachov/jimm-oscar-sdk", tag = "v0.4.0" }
tokio = { version = "1", features = ["full"] }
```

```rust
use oscar_client::{Client, Config, Credentials, Event};

#[tokio::main]
async fn main() -> oscar_client::Result<()> {
    let uin = std::env::var("JIMM_UIN").expect("JIMM_UIN").parse().expect("a number");
    let password = std::env::var("JIMM_PASSWORD").expect("JIMM_PASSWORD");
    let (client, mut events) =
        Client::connect(Config::new("jimm.online", 5190), Credentials::new(uin, password)).await?;

    while let Some(event) = events.recv().await {
        if let Event::MessageReceived(msg) = event {
            client.send_message(msg.from, format!("echo: {}", msg.text)).await?;
        }
    }
    Ok(())
}
```

Full example: [`crates/oscar-client/examples/echo_bot.rs`](crates/oscar-client/examples/echo_bot.rs).

### Kotlin (Android)

```kotlin
class ChatViewModel : ViewModel(), EventListener {
    private var client: JimmClient? = null

    fun login(uin: UInt, password: String) = viewModelScope.launch {
        client = JimmClient.connect(
            ConnectOptions(host = "jimm.online", port = 5190u, uin = uin, password = password),
            this@ChatViewModel,
        )
    }

    override fun onEvent(event: SdkEvent) {
        if (event is SdkEvent.MessageReceived) {
            viewModelScope.launch { client?.sendMessage(event.message.sender, "echo: ${event.message.text}") }
        }
    }
}
```

Build and setup: [docs/en/BINDINGS.md](docs/en/BINDINGS.md#android).

### Swift (iOS, macOS)

```swift
let client = try await JimmClient.connect(
    options: ConnectOptions(host: "jimm.online", port: 5190, uin: 100001, password: password),
    listener: listener
)
try await client.sendMessage(to: 100002, text: "Hello 👋")
```

Build and setup: [docs/en/BINDINGS.md](docs/en/BINDINGS.md#ios-and-macos).

### PHP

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

Guide: [docs/en/PHP.md](docs/en/PHP.md).

### Go

```sh
go get github.com/DmytroHorbachov/jimm-oscar-sdk/go@v0.4.0
```

```go
client, err := jimmoscar.Connect("jimm.online", 5190, uin, os.Getenv("JIMM_PASSWORD"), nil)
if err != nil {
    log.Fatal(err)
}
defer client.Close()

for ev, err := range client.Events(ctx) {
    if err != nil {
        log.Fatal(err)
    }
    if ev.Type == jimmoscar.EventMessage && ev.Kind != "auto_reply" {
        _ = client.SendMessage(ev.Sender, "echo: "+ev.Text)
    }
}
```

Guide: [docs/en/GO.md](docs/en/GO.md). Example: [`go/examples/echobot`](go/examples/echobot/main.go).

### Java

```java
try (JimmClient client = JimmClient.connect("jimm.online", 5190, uin, System.getenv("JIMM_PASSWORD"), null)) {
    while (true) {
        for (Event e : client.poll(Duration.ofSeconds(1))) {
            if (Event.TYPE_MESSAGE.equals(e.type()) && !"auto_reply".equals(e.kind())) {
                client.sendMessage(e.sender(), "echo: " + e.text());
            }
        }
    }
}
```

Guide: [docs/en/JAVA.md](docs/en/JAVA.md). Example: [`java/examples/EchoBot.java`](java/examples/EchoBot.java).

### Dart and Flutter

```yaml
dependencies:
  jimm_oscar_flutter:
    git: { url: https://github.com/DmytroHorbachov/jimm-oscar-sdk, path: flutter, ref: v0.4.0 }
```

```dart
final client = await JimmClient.connect('jimm.online', 5190, uin, password);
client.events().listen((e) {
  if (e.type == EventType.message && e.kind != 'auto_reply') {
    client.sendMessage(e.sender, 'echo: ${e.text}');
  }
});
```

Guide: [docs/en/DART.md](docs/en/DART.md). Example app: [`flutter/example`](flutter/example/lib/main.dart).

## Running in production

- **One client per account, for the life of the process.** The client keeps
  the connection, answers server keep-alives and reconnects with backoff by
  itself. Do not connect per request.
- **Read events continuously.** They queue until you read them.
- **Mind the sign-on limit.** open-oscar-server allows 10 sign-ons per IP,
  then one per minute. A crash loop gets `login_refused` ("too many logins").
- **A timeout on send is not a failure.** The message may still arrive; do not
  resend blindly.
- **Terminal disconnects.** After `signed_on_elsewhere`, `login_refused` or
  `gave_up` the client stops; create a new one if you need to.
- **Secrets.** Pass UINs and passwords through environment variables or a
  secret store. `.env` is git-ignored.
- **TLS.** Use it where the server offers it (port 5193 on icq.jimm.online).

A systemd unit for a bot is in [docs/en/PHP.md](docs/en/PHP.md#running-a-bot-on-a-server);
the same setup works for Go and Java bots.

## Documentation

| Document | For |
|---|---|
| [GUIDE.md](docs/en/GUIDE.md) | app developers: every scenario with Rust, Kotlin and Swift examples |
| [PHP.md](docs/en/PHP.md) | PHP: Composer, events, methods, errors, bots on a server |
| [GO.md](docs/en/GO.md) | Go |
| [JAVA.md](docs/en/JAVA.md) | Java |
| [DART.md](docs/en/DART.md) | Dart and Flutter |
| [BINDINGS.md](docs/en/BINDINGS.md) | building for Android, iOS, macOS, Python, Flutter |
| [ARCHITECTURE.md](docs/en/ARCHITECTURE.md) | how the SDK is built inside, and why |
| [PROTOCOL.md](docs/en/PROTOCOL.md) | protocol notes and server quirks |
| [TESTING.md](docs/en/TESTING.md) | running the tests, including against a live server |

The same documents in Russian: [docs/ru/](docs/ru/). Rules for AI agents
working on the code: [AGENTS.md](AGENTS.md).

## Repository layout

```
crates/
  oscar-proto/    sans-IO protocol codec: bytes <-> typed messages
  oscar-client/   async client: session, contact list, events, reconnect
  oscar-ffi/      Kotlin, Swift and Python bindings (UniFFI)
  oscar-c/        C library with JSON in and out
php/              PHP package: classes, prebuilt libraries, examples, tests
go/               Go package (cgo)
java/             Java package (JNA)
dart/             Dart package (dart:ffi)
flutter/          Flutter plugin: native libraries for Android and iOS, example app
docs/             documentation: en/ and ru/
scripts/          checks, test server, builds for every platform
```

## Building and testing

```sh
cargo build --workspace
scripts/check.sh quick    # fmt, clippy, unit and doc tests, Go/Java/Dart/Flutter checks
scripts/check.sh full     # + live tests of every language against a local open-oscar-server
```

`full` expects open-oscar-server sources in `../open-oscar-server` (or
`OSCAR_SERVER_SRC`) and Go to build them. Rust 1.88 or newer.

| Build | Command |
|---|---|
| PHP libraries (macOS, Linux via Docker) | `scripts/build-php.sh all` |
| Kotlin, Swift, Python bindings | `scripts/build-bindings.sh host\|android\|apple` |
| Flutter plugin libraries | `scripts/build-flutter.sh android\|ios` |
| Java jar | `java/build.sh` |

## License

[MIT](LICENSE).
