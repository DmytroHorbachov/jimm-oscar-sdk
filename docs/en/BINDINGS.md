# Building for platforms

One Rust library, `jimm_oscar`, and a generated wrapper for each language.
[UniFFI](https://mozilla.github.io/uniffi-rs/) generates the wrappers from the
compiled library, so they always match the code.

| Platform | Output | Command |
|---|---|---|
| Android | `jniLibs/<abi>/libjimm_oscar.so` + `jimm_oscar.kt` | `scripts/build-bindings.sh android` |
| iOS, macOS | `JimmOscar.xcframework` + `jimm_oscar.swift` | `scripts/build-bindings.sh apple` |
| Python, desktop | `jimm_oscar.py` + `.dylib`/`.so` | `scripts/build-bindings.sh host` |

Everything goes to `out/`. The release library for macOS arm64 is about 1.3 MB
without TLS and 2.4 MB with TLS. The static `.a` for iOS weighs tens of
megabytes, but the linker takes only what is used, and the app grows by about
the same 2 MB.

## Requirements

- Rust from [rustup](https://rustup.rs) (not Homebrew: you need foreign
  targets), version 1.88 or newer.
- Android: the NDK (Android Studio → SDK Manager → NDK), the
  `ANDROID_NDK_HOME` variable and `cargo install cargo-ndk`.
- Apple: Xcode.

TLS is on by default (`FEATURES=tls`). To build without it:
`FEATURES= scripts/build-bindings.sh host`.

## Android

```sh
export ANDROID_NDK_HOME=~/Library/Android/sdk/ndk/28.2.13676358
scripts/build-bindings.sh android
```

1. Copy `out/android/jniLibs` to `app/src/main/jniLibs`.
2. Copy `out/kotlin/uniffi` to `app/src/main/java/`.
3. Add JNA to `build.gradle.kts`:

```kotlin
dependencies {
    implementation("net.java.dev.jna:jna:5.17.0@aar")
    implementation("org.jetbrains.kotlinx:kotlinx-coroutines-android:1.10.2")
}
```

4. Add the `INTERNET` permission to the manifest.

Example ViewModel:

```kotlin
class ChatViewModel : ViewModel(), EventListener {
    private var client: JimmClient? = null
    val messages = MutableStateFlow<List<MessageInfo>>(emptyList())

    fun login(uin: UInt, password: String) = viewModelScope.launch {
        client = JimmClient.connect(
            ConnectOptions(host = "jimm.online", port = 5190u, uin = uin, password = password),
            this@ChatViewModel,
        )
    }

    override fun onEvent(event: SdkEvent) {
        if (event is SdkEvent.MessageReceived) messages.update { it + event.message }
    }

    override fun onCleared() {
        viewModelScope.launch { client?.disconnect() }
    }
}
```

## iOS and macOS

```sh
scripts/build-bindings.sh apple
```

1. Drag `out/apple/JimmOscar.xcframework` into the project (Embed: Do Not
   Embed; it is a static library).
2. Add `out/swift/jimm_oscar.swift` to the target.
3. For a Swift package: put both files in an SPM package with a
   `binaryTarget`.

```swift
@MainActor
final class ChatModel: ObservableObject, EventListener {
    @Published var messages: [MessageInfo] = []
    private var client: JimmClient?

    func login(uin: UInt32, password: String) async throws {
        client = try await JimmClient.connect(
            options: ConnectOptions(host: "jimm.online", port: 5190, uin: uin, password: password),
            listener: self
        )
    }

    nonisolated func onEvent(event: SdkEvent) {
        Task { @MainActor in
            if case let .messageReceived(message) = event { messages.append(message) }
        }
    }
}
```

## Python

```sh
scripts/build-bindings.sh host
PYTHONPATH=out/python python3 my_bot.py
```

```python
import asyncio, jimm_oscar as j

class Listener(j.EventListener):
    def on_event(self, event):
        if isinstance(event, j.SdkEvent.MESSAGE_RECEIVED):
            print(event.message.sender, event.message.text)

async def main():
    c = await j.JimmClient.connect(
        j.ConnectOptions(host="127.0.0.1", port=5190, uin=100001, password="secret"), Listener())
    await c.send_message(100002, "Привет")

asyncio.run(main())
```

## PHP

A ready Composer package; its libraries are built by `scripts/build-php.sh`.
Everything is described in [PHP.md](PHP.md).

## Go, Java, Dart and Flutter

These wrap the C library from `crates/oscar-c` (`libjimm_oscar_c`), the same
one the PHP package uses:

| Language | Folder | Guide |
|---|---|---|
| Go | `go/` | [GO.md](GO.md) |
| Java (desktop, server) | `java/` | [JAVA.md](JAVA.md) |
| Dart, Flutter (Android, iOS) | `dart/`, `flutter/` | [DART.md](DART.md) |

The Flutter plugin's libraries are built by `scripts/build-flutter.sh`.

## Windows, Symbian

- **Windows (C#, Delphi, C++)**: build with `cargo build -p oscar-ffi --release
  --target x86_64-pc-windows-msvc`. For C#, use a third-party UniFFI generator
  (uniffi-bindgen-cs) or the C ABI from `crates/oscar-c` (JSON in and out, see
  [PHP.md](PHP.md)).
- **Symbian, W10M**: Rust does not support them; the SDK will not work for
  those clients.

## What has been verified

| Build | Status |
|---|---|
| macOS arm64, Python: sign-on, messages, search, errors on a live server | verified |
| Kotlin and Swift: wrapper generation | verified |
| `JimmOscar.xcframework` (iOS, simulator, macOS) | builds |
| Android `.so` (arm64-v8a, armeabi-v7a, x86_64) | builds |
| Go, Java, Dart: sign-on, messages, typing, search, profile, errors on a live server | verified |
| Flutter plugin: example app builds for Android (APK) and iOS | verified |
| Running inside an app on a phone | not verified |
