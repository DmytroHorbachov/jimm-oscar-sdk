# Сборка под платформы

Одна Rust-библиотека `jimm_oscar` и сгенерированная обёртка для каждого языка.
Обёртки генерирует [UniFFI](https://mozilla.github.io/uniffi-rs/) из
скомпилированной библиотеки, поэтому они всегда совпадают с кодом.

| Платформа | Что получится | Команда |
|---|---|---|
| Android | `jniLibs/<abi>/libjimm_oscar.so` + `jimm_oscar.kt` | `scripts/build-bindings.sh android` |
| iOS, macOS | `JimmOscar.xcframework` + `jimm_oscar.swift` | `scripts/build-bindings.sh apple` |
| Python, desktop | `jimm_oscar.py` + `.dylib`/`.so` | `scripts/build-bindings.sh host` |

Всё складывается в `out/`. Размер release-библиотеки под macOS arm64: около
1,3 МБ без TLS и 2,4 МБ с TLS. Статическая `.a` для iOS весит десятки мегабайт,
но в приложение линкер берёт только нужное, и оно вырастает примерно на те же
2 МБ.

## Что нужно

- Rust через [rustup](https://rustup.rs) (не Homebrew: нужны чужие целевые
  платформы), версия 1.88 или новее.
- Android: NDK (Android Studio → SDK Manager → NDK), переменная
  `ANDROID_NDK_HOME` и `cargo install cargo-ndk`.
- Apple: Xcode.

TLS включён по умолчанию (`FEATURES=tls`). Чтобы собрать без него:
`FEATURES= scripts/build-bindings.sh host`.

## Android

```sh
export ANDROID_NDK_HOME=~/Library/Android/sdk/ndk/28.2.13676358
scripts/build-bindings.sh android
```

1. Скопируйте `out/android/jniLibs` в `app/src/main/jniLibs`.
2. Скопируйте `out/kotlin/uniffi` в `app/src/main/java/`.
3. Добавьте JNA в `build.gradle.kts`:

```kotlin
dependencies {
    implementation("net.java.dev.jna:jna:5.17.0@aar")
    implementation("org.jetbrains.kotlinx:kotlinx-coroutines-android:1.10.2")
}
```

4. Добавьте разрешение `INTERNET` в манифест.

Пример ViewModel:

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

## iOS и macOS

```sh
scripts/build-bindings.sh apple
```

1. Перетащите `out/apple/JimmOscar.xcframework` в проект (Embed: Do Not Embed,
   это статическая библиотека).
2. Добавьте `out/swift/jimm_oscar.swift` в таргет.
3. Сборка Swift-пакета: положите оба файла в SPM-пакет с `binaryTarget`.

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

Готовый Composer-пакет, библиотеки собираются `scripts/build-php.sh`.
Всё описано в [PHP.md](PHP.md).

## Go, Java, Dart и Flutter

Это обёртки над C-библиотекой из `crates/oscar-c` (`libjimm_oscar_c`), той же,
что использует PHP-пакет:

| Язык | Папка | Руководство |
|---|---|---|
| Go | `go/` | [GO.md](GO.md) |
| Java (десктоп, сервер) | `java/` | [JAVA.md](JAVA.md) |
| Dart, Flutter (Android, iOS) | `dart/`, `flutter/` | [DART.md](DART.md) |

Библиотеки для Flutter-плагина собирает `scripts/build-flutter.sh`.

## Windows, Symbian

- **Windows (C#, Delphi, C++)**: собрать `cargo build -p oscar-ffi --release
  --target x86_64-pc-windows-msvc`. Для C# подходят сторонние генераторы
  UniFFI (uniffi-bindgen-cs) или C ABI из `crates/oscar-c`
  (JSON на входе и выходе, см. [PHP.md](PHP.md)).
- **Symbian, W10M**: Rust их не поддерживает, для этих клиентов SDK не подойдёт.

## Что проверено

| Сборка | Статус |
|---|---|
| macOS arm64, Python: вход, сообщения, поиск, ошибки на живом сервере | проверено |
| Kotlin и Swift: генерация обёрток | проверено |
| `JimmOscar.xcframework` (iOS, симулятор, macOS) | собирается |
| Android `.so` (arm64-v8a, armeabi-v7a, x86_64) | собирается |
| Go, Java, Dart: вход, сообщения, «печатает», поиск, профиль, ошибки на живом сервере | проверено |
| Flutter-плагин: пример собирается под Android (APK) и iOS | проверено |
| Запуск в приложении на телефоне | не проверялся |
