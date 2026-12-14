# jimm-oscar-sdk

Готовое ядро ICQ-клиента для [jimm.online](https://jimm.online) и любого сервера на
[open-oscar-server](https://github.com/mk6i/open-oscar-server).

Протокол OSCAR (FLAP, SNAC, TLV, MD5-логин, контакт-лист, офлайн-сообщения) уже
реализован и проверен на настоящем сервере. Клиенту остаётся только интерфейс:

```kotlin
val client = JimmClient.connect(
    ConnectOptions(host = "jimm.online", port = 5190u, uin = 100001u, password = "secret"),
    listener,
)
client.sendMessage(100002u, "Привет 👋")
```

| Платформа | Как подключить | Статус |
|---|---|---|
| Rust | crate `oscar-client` | готово, протестировано |
| Android (Kotlin) | `.so` + Kotlin-обёртка (UniFFI) | привязки генерируются, сборка под NDK — скрипт |
| iOS / macOS (Swift) | `.xcframework` + Swift-обёртка (UniFFI) | привязки генерируются, сборка — скрипт |
| Python | модуль + `.dylib/.so` (UniFFI) | проверено на живом сервере |
| PHP 8.1+ | Composer-пакет `jimm/oscar` (FFI, готовые библиотеки внутри) | проверено на icq.jimm.online, Linux x86_64 и macOS |
| Flutter | через `flutter_rust_bridge` поверх `oscar-client` | в планах |
| C, Node.js, Ruby, Go | C-библиотека с JSON (`crates/oscar-c`) | работает, на ней построен PHP-пакет |

## Что умеет

| Область | Возможности |
|---|---|
| Вход | MD5-логин (пароль не передаётся), TLS, автопереподключение с backoff, сохранение статуса |
| Сообщения | отправка и приём, UTF-16 и эмодзи, cp1251 от старых клиентов, подтверждение доставки на сервер, «печатает…», автоответы |
| Офлайн | автоматическая загрузка и удаление офлайн-сообщений после входа |
| Статусы | Online, Away, N/A, Occupied, DND, Free for chat, Invisible, idle |
| Контакт-лист | группы (создать, переименовать, удалить), контакты (добавить, удалить, переименовать, переместить), алиасы |
| Авторизация | запрос, ответ, «вас добавили», предварительная авторизация, удаление себя из чужого списка |
| Приватность | игнор, видимый и невидимый списки, режимы приватности, «нужна авторизация», web aware |
| Каталог | поиск по UIN, e-mail, имени; короткая и полная анкета |
| Профиль | изменение основной информации, «о себе», дополнительной и рабочей; смена пароля |
| Аватары | загрузка своей и скачивание чужих |

## Быстрый старт (Rust)

```toml
[dependencies]
oscar-client = { git = "https://github.com/DmytroHorbachov/jimm-oscar-sdk" }
tokio = { version = "1", features = ["full"] }
```

```rust
use oscar_client::{Client, Config, Credentials, Event};

#[tokio::main]
async fn main() -> oscar_client::Result<()> {
    let (client, mut events) = Client::connect(
        Config::new("jimm.online", 5190),
        Credentials::new("100001".parse().unwrap(), "secret"),
    )
    .await?;

    while let Some(event) = events.recv().await {
        if let Event::MessageReceived(msg) = event {
            client.send_message(msg.from, format!("echo: {}", msg.text)).await?;
        }
    }
    Ok(())
}
```

Готовый пример: [`crates/oscar-client/examples/echo_bot.rs`](crates/oscar-client/examples/echo_bot.rs).

## Быстрый старт (PHP)

```sh
composer require jimm/oscar   # репозиторий подключается как vcs, см. docs/ru/PHP.md
```

```php
$client = Jimm\Oscar\Client::connect('icq.jimm.online', 5193, 100001, 'secret', ['tls' => true]);
foreach ($client->events() as $event) {
    if ($event['type'] === 'message') {
        $client->sendMessage($event['sender'], 'echo: ' . $event['text']);
    }
}
```

Нужно расширение FFI (`php -m | grep FFI`). Подробности: [docs/ru/PHP.md](docs/ru/PHP.md).

## Документация

| Документ | Для кого |
|---|---|
| [docs/ru/GUIDE.md](docs/ru/GUIDE.md) | разработчикам клиентов: все сценарии с примерами на Rust, Kotlin и Swift |
| [docs/ru/PHP.md](docs/ru/PHP.md) | PHP-разработчикам: установка через Composer, события, методы, боты |
| [docs/ru/BINDINGS.md](docs/ru/BINDINGS.md) | как собрать библиотеку под Android, iOS, macOS, Python |
| [docs/ru/ARCHITECTURE.md](docs/ru/ARCHITECTURE.md) | как устроен SDK внутри и почему именно так |
| [docs/ru/PROTOCOL.md](docs/ru/PROTOCOL.md) | заметки о протоколе и особенностях сервера |
| [docs/ru/TESTING.md](docs/ru/TESTING.md) | как запускать тесты, включая тесты на живом сервере |

English: [docs/en/](docs/en/) — те же документы на английском. Правила для ИИ-агентов: [AGENTS.md](AGENTS.md).

## Структура

```
crates/
  oscar-proto/    кодек протокола без ввода-вывода: байты <-> типизированные сообщения
  oscar-client/   асинхронный клиент: сессия, контакт-лист, события, переподключение
  oscar-ffi/      привязки для Kotlin, Swift и Python (UniFFI)
  oscar-c/        C-библиотека с JSON на входе и выходе; на ней работает PHP
php/              PHP-пакет: классы, готовые библиотеки, примеры, тесты
docs/             документация: ru/ — на русском, en/ — на английском
scripts/          тестовый сервер, сборка под платформы
```

## Сборка и проверка

```sh
cargo build --workspace
cargo test --workspace                    # unit- и doc-тесты
cargo clippy --workspace --all-targets    # линтер (pedantic)
scripts/test-server.sh start              # поднять open-oscar-server для живых тестов
OSCAR_TEST_HOST=127.0.0.1 OSCAR_TEST_PORT=15190 \
    cargo test -p oscar-client --test live
```

Нужен Rust 1.88 или новее.

## Лицензия

MIT.
