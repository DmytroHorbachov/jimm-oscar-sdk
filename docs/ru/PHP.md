# PHP: боты и скрипты

Пакет `jimm/oscar` даёт PHP тот же ICQ-клиент, что и остальным платформам.
Протокол работает в Rust-библиотеке, а PHP вызывает её через встроенное
расширение FFI. Компилировать ничего не нужно: в пакете уже лежат готовые
библиотеки.

```php
require 'vendor/autoload.php';

use Jimm\Oscar\Client;

$client = Client::connect('icq.jimm.online', 5193, 100001, 'secret', ['tls' => true]);

foreach ($client->events() as $event) {
    if ($event['type'] === 'message') {
        $client->sendMessage($event['sender'], 'echo: ' . $event['text']);
    }
}
```

## Требования

| Что | Как проверить |
|---|---|
| PHP 8.1 или новее | `php -v` |
| Расширение FFI | `php -m \| grep FFI` |
| Linux x86_64 или ARM64 (glibc 2.31+, это Ubuntu 20.04+ и Debian 11+), либо macOS на Apple Silicon | `uname -m`, `ldd --version` |

FFI входит в PHP с версии 7.4. Если его нет, на Ubuntu он ставится пакетом
`php8.x-ffi`.

По умолчанию FFI разрешён только в консольных скриптах (`php bot.php`), а
боты как раз так и запускаются. Для веб-запросов через php-fpm пакет не
подходит: PHP-запрос живёт секунды, а ICQ-соединение должно жить постоянно.
Для веб-чата нужен постоянно работающий процесс-посредник (см. «Веб-чат»).

Одна и та же библиотека работает на любой версии PHP, начиная с 8.1:
пересобирать её под 8.3, 8.4 и т. д. не нужно.

## Установка

Пакет лежит в git-репозитории SDK. В `composer.json` проекта:

```json
{
    "repositories": [
        {"type": "vcs", "url": "https://github.com/DmytroHorbachov/jimm-oscar-sdk"}
    ],
    "require": {
        "jimm/oscar": "dev-main"
    }
}
```

```sh
composer install
```

Composer скачивает только PHP-часть и готовые библиотеки: Rust-код исключён
через `.gitattributes`.

Если нужна своя сборка библиотеки, укажите путь к ней в переменной окружения
`JIMM_OSCAR_LIB`:

```sh
JIMM_OSCAR_LIB=/opt/jimm/libjimm_oscar_c.so php bot.php
```

## Как это работает

```
PHP-скрипт ──FFI──▶ libjimm_oscar_c.so ──▶ фоновый поток Rust ──TCP/TLS──▶ сервер
     ▲                                            │
     └──────── poll(): события из очереди ◀───────┘
```

* Соединение живёт в фоновом потоке библиотеки. Пока PHP занят (ходит в базу,
  в API, спит), библиотека отвечает серверу, держит соединение и складывает
  входящие события в очередь.
* `poll()` забирает накопившиеся события. Если их нет, ждёт до `$timeoutMs`.
* Вызовы вроде `sendMessage()` блокируют скрипт до ответа сервера (обычно
  миллисекунды, максимум `request_timeout_ms`).
* Если сеть пропала, библиотека сама переподключается и сообщает об этом
  событиями `disconnected` и `reconnecting`. Скрипт перезапускать не нужно.

Если долго не вызывать `poll()`, события копятся в памяти. В боте вызывайте
`poll()` или `events()` постоянно.

## Подключение

```php
$client = Client::connect($host, $port, $uin, $password, [
    'tls' => true,                       // для порта 5193
    'initial_status' => Status::Online,  // или 'away', 'invisible', ...
    'client_name' => 'my bot',           // видно в логах сервера
    'auto_reconnect' => true,            // по умолчанию true
    'request_timeout_ms' => 20000,       // по умолчанию 20 с
    'fetch_offline_messages' => true,    // забрать сообщения, пришедшие без нас
    'legacy_charset' => 'windows1251',   // кодировка старых клиентов: windows1251 | latin1
    'allow_password_change_without_tls' => false, // changePassword() без TLS шлёт пароль открытым текстом
    'client_profile' => 'jimm',          // каким клиентом представляться: ключ из Client::clientProfiles()
    'capabilities' => ['MyAppCalls00001'], // свои 16-байтные метки приложения, до 16 (см. sendCustom)
    'status_text' => 'на море',          // текстовый статус сразу после входа
    'x_status' => 10,                    // x-статус (настроение) 0–35, см. Client::xStatuses()
    'x_status_title' => 'Слушаю',        // заголовок и описание x-статуса для тех, кто спросит
    'x_status_description' => 'Кино',
    'away_message' => 'Вернусь в пять',  // отдаётся тем, кто спросит, пока вы отошли
    'roster_cache' => $cache,            // $client->rosterCache() из прошлого запуска
]);
```

| Порт icq.jimm.online | Опция |
|---|---|
| 5190 | без TLS |
| 5193 | `'tls' => true` |

**Вне тестового стенда включайте TLS.** Без него сам пароль не передаётся, но
тот, кто записал трафик, может подобрать пароль из 6–8 символов по обмену при
входе, а по куки, которая идёт открыто, — перехватить сессию. Сообщения тоже
идут незашифрованными.

`connect()` возвращается, когда вход завершён, контакт-лист загружен и сервер
уже считает аккаунт онлайн: сообщения с этого момента приходят сразу, а не в
офлайн.

Если сервер не отвечает (например, подключение без TLS к порту 5193), через
40 секунд будет `TimeoutException`.

`$client->close()` выходит из сети. Его же вызывает деструктор объекта.

## События

`poll(int $timeoutMs = 1000, int $maxEvents = 100): array` возвращает список
событий. Пустой список значит, что ничего не произошло. `poll(0)` не ждёт
вообще.

`events(int $timeoutMs = 1000): Generator` — бесконечный цикл поверх
`poll()`, который заканчивается после `close()`.

Каждое событие — массив с ключом `type`:

| `type` | Поля | Когда |
|---|---|---|
| `connected` | `uin`, `status` | вход выполнен (и после каждого переподключения) |
| `roster_loaded` | `roster` | контакт-лист после входа |
| `roster_changed` | `roster` | контакт-лист изменился |
| `presence_changed` | `uin`, `presence` | контакт сменил статус |
| `message` | `sender`, `text`, `kind`, `sent_at`, `offline`, `id` | пришло сообщение |
| `message_acked` | `to`, `id` | сервер принял наше сообщение |
| `custom` | `sender`, `capability`, `payload`, `id` | другой клиент прислал свои данные через `sendCustom()`; `capability` — 32 шестнадцатеричные цифры, `payload` — base64 |
| `status_requested` | `uin`, `what` | другой клиент прочитал наше `away_message` или описание `x_status`; SDK уже ответил |
| `typing` | `uin`, `state` | контакт печатает: `typing`, `paused`, `stopped` |
| `authorization_requested` | `uin`, `reason` | у нас просят авторизацию |
| `authorization_replied` | `uin`, `granted`, `reason` | ответ на наш запрос |
| `added_by` | `uin` | нас добавили в контакт-лист |
| `warned` | `level` | нам выдали предупреждение |
| `rate_limited` | — | сервер притормаживает нас: шлём слишком часто |
| `disconnected` | `reason`, `message` | соединение пропало |
| `reconnecting` | `attempt`, `delay_ms` | через `delay_ms` будет попытка входа |
| `events_dropped` | `count` | события не успели прочитать: хранится не больше 10 000, самые старые `count` выброшены. Перечитайте контакт-лист |

Поля `message`:

* `kind`: `text` — обычный текст; `auto_reply` — автоответ, на него
  не отвечают; `url` — ссылка, описание и адрес разделены символом U+00FE.
* `sent_at`: Unix-время отправки или `null`, если сообщение только что
  пришло. Для офлайн-сообщений точность до минуты.
* `offline`: `true`, если сообщение пришло, пока мы были не в сети.
* `id`: cookie сообщения в OSCAR, 16 шестнадцатеричных цифр, то, что вернул
  `sendMessage()` у отправителя; `null` для сообщений из офлайн-хранилища ICQ.
  На нём можно строить свои подтверждения прочтения или правку.

Значения `disconnected.reason`:

| `reason` | Что значит | Что делать |
|---|---|---|
| `network`, `server_closed` | сеть или сервер оборвали соединение | ничего: дальше будет `reconnecting` |
| `signed_on_elsewhere` | под этим UIN вошли в другом месте | переподключения не будет |
| `login_refused` | при переподключении пароль не подошёл | переподключения не будет |
| `gave_up` | переподключение исчерпало попытки | создать клиент заново |
| `requested` | мы сами вызвали `close()` | — |

После `signed_on_elsewhere`, `login_refused` и `gave_up` следующий `poll()`
бросит `ClosedException`, а `events()` просто закончится.

Формат `presence`:

```php
[
    'online' => true,
    'status' => 'away',          // null, если не в сети
    'idle_seconds' => 120,       // null, если не простаивает
    'online_since' => 1797269880,
    'avatar' => ['kind' => 1, 'flags' => 0, 'hash' => '0a1b…'], // или null
    'status_text' => 'на море',  // или null
    'x_status' => ['id' => 10, 'label' => 'Listening to music'], // или null
    'client' => ['name' => 'QIP', 'version' => '8095'],         // или null, если не понять
    'capabilities' => ['094613494c7f11d18222444553540000', /* … */], // что объявил клиент, hex
]
```

`roster_cache` — контакт-лист из прошлого запуска: если на сервере он не
менялся, при входе он не скачивается заново. Храните кэш отдельно для каждого
аккаунта; повреждённый кэш игнорируется.

Формат `roster` (его же возвращает `$client->roster()`):

```php
[
    'groups' => [['id' => 1, 'name' => 'Друзья', 'contacts' => [100002, 100003]]],
    'contacts' => [[
        'uin' => 100002,
        'alias' => 'Боб',               // null, если не задан
        'display_name' => 'Боб',        // алиас или UIN
        'group_id' => 1,
        'awaiting_authorization' => false,
        'presence' => [/* как выше */],
    ]],
    'visible' => [], 'invisible' => [], 'ignored' => [],
    'privacy_mode' => 'allow_all',
    'own_avatar' => null,
]
```

## Методы

UIN везде — целое число.

| Метод | Что делает |
|---|---|
| `uin(): int` | свой UIN |
| `setStatus(Status $s)` | сменить статус |
| `setIdle(int $seconds)` | сообщить о простое; `0` убирает |
| `setStatusText(string $text)` | текстовый статус до 251 байта UTF-8; `''` убирает |
| `setXStatus(?int $id)` | x-статус 0–35; `null` убирает |
| `setXStatusText(string $title, string $description)` | заголовок (до 128 байт) и описание (до 1024) x-статуса, их получают клиенты, которые спросят, пока x-статус установлен |
| `setAwayMessage(string $text)` | away-сообщение до 1024 байт, отдаётся в статусах «отошёл», «недоступен», «занят», «не беспокоить»; `''` убирает |
| `fetchAwayMessage(int $uin): ?string` | away-сообщение контакта: с сервера, затем у его клиента; `null`, если нет или нет ответа за 5 с |
| `fetchXStatusText(int $uin): ?array` | `title` и `description` контакта, спрашивается у его клиента; `null`, если нет или нет ответа за 5 с |
| `rosterCache(): string` | контакт-лист в байтах для опции `roster_cache` |
| `traffic(): array` | `['bytes_sent' => int, 'bytes_received' => int]` после connect, все соединения и переподключения, с TLS |
| `Client::clientProfiles(): array` | пресеты клиентов: `key`, `name` (без подключения) |
| `Client::xStatuses(): array` | все x-статусы: `id`, `label` (без подключения) |
| `sendMessage(int $to, string $text): string` | возвращает id сообщения (см. `id` в [событиях](#события)); отправить сообщение: до 8000 байт в кодировке отправки, то есть ~8000 латинских букв или ~4000 символов кириллицы; длиннее — `InvalidArgumentException` |
| `setTyping(int $to, TypingState $s)` | «печатает…» |
| `watchPresence(array $uins)` | статусы людей не из контакт-листа, пока живо соединение: после переподключения вызвать снова на `connected` |
| `roster(): array` | контакт-лист со статусами |
| `addContact(int $uin, int $groupId, ?string $alias = null, string $authMessage = ''): string` | добавить контакт; вернёт `added` или `authorization_requested` |
| `removeContact(int $uin)` | удалить контакт |
| `renameContact(int $uin, ?string $alias)` | задать или убрать алиас |
| `moveContact(int $uin, int $groupId)` | перенести в другую группу |
| `addGroup(string $name): int` | создать группу, вернёт id |
| `renameGroup(int $id, string $name)` | переименовать группу |
| `removeGroup(int $id)` | удалить пустую группу |
| `requestAuthorization(int $uin, string $message = '')` | попросить авторизацию |
| `respondAuthorization(int $uin, bool $grant, string $message = '')` | ответить на запрос |
| `preAuthorize(int $uin)` | разрешить добавить себя без запроса |
| `removeSelfFrom(int $uin)` | удалить себя из чужого контакт-листа |
| `addToList(PrivacyList $l, int $uin)` / `removeFromList(...)` | видимый, невидимый, игнор-список |
| `setPrivacyMode(PrivacyMode $m)` | кто видит нас в сети |
| `setAuthRequired(bool $required, bool $webAware = false)` | нужна ли авторизация, чтобы нас добавить |
| `searchByUin(int $uin): array` | поиск по UIN |
| `searchByEmail(string $email): array` | поиск по e-mail; находит только тех, кто открыл e-mail в анкете |
| `searchByName(string $first = '', string $last = '', string $nick = ''): array` | поиск по имени |
| `searchWhitePages(array $query): array` | несколько условий сразу, как в jimmapp: `uin`, `nickname`, `first_name`, `last_name`, `email`, `city`, `keyword` (сверяется с интересами), `online_only`, `everyone` |
| `profile(int $uin): array` | анкета: `basic`, `more`, `work`, `notes` |
| `updateBasicInfo(array $basic)` | заменить основной раздел своей анкеты |
| `updateMoreInfo(array $more)` | возраст, пол, день рождения, сайт |
| `updateWorkInfo(array $work)` | работа |
| `updateNotes(string $notes)` | «о себе» |
| `changePassword(string $new)` | сменить пароль: 6–8 символов ASCII; иначе `InvalidArgumentException`. Нужен TLS или `allow_password_change_without_tls`, потому что новый пароль идёт открытым текстом. Если ответ не пришёл (таймаут), смена могла пройти: при следующем переподключении SDK попробует новый пароль, если старый не подойдёт |
| `setAvatar(string $imageBytes): array` | загрузить аватар (JPEG/GIF/PNG до 64 КБ) |
| `clearAvatar()` | убрать свой аватар |
| `sendCustom(int $to, string $capability, string $payload): string` | отправить свои данные приложения (звонки, подтверждения прочтения) под 16-байтной меткой; до 8000 байт; ошибка, если `$to` не в сети. См. [GUIDE.md](GUIDE.md#свои-данные) |
| `fetchAvatar(int $uin, array $avatar): string` | скачать чужой аватар, `$avatar` берётся из `presence` |
| `close()` | выйти из сети |
| `call(string $method, array $args): mixed` | вызвать метод библиотеки по имени (низкий уровень) |

Методы `update*Info` заменяют раздел анкеты целиком: поля, которых нет в
массиве, станут пустыми. Возьмите раздел из `profile()`, поменяйте нужное и
отправьте обратно:

```php
$basic = $client->profile($client->uin())['basic'];
$basic['nickname'] = 'Бот погоды';
$client->updateBasicInfo($basic);
```

Результат поиска — список массивов с полями `uin`, `nickname`, `first_name`,
`last_name`, `email`, `auth_required`, `online`, `gender` (0 — не указан,
1 — женский, 2 — мужской), `age`.

## Ошибки

Все ошибки — наследники `Jimm\Oscar\Exception\OscarException`. В свойстве
`$e->kind` хранится тип ошибки строкой.

| Класс | `kind` | Когда | Повторять? |
|---|---|---|---|
| `NetworkException` | `network` | сервер недоступен, сеть оборвалась | да, позже |
| `TimeoutException` | `timeout` | сервер не ответил вовремя; запрос мог всё же выполниться | чтение — да; `sendMessage` — осторожно, сообщение может прийти дважды |
| `NotConnectedException` | `not_connected` | идёт переподключение | да, через пару секунд |
| `LoginRefusedException` | `login_refused` | неверный UIN или пароль; или слишком много входов с одного IP (в тексте: «too many logins») | нет; при лимите — через минуту |
| `RejectedException` | `rejected` | сервер отказал в запросе | нет |
| `NotFoundException` | `not_found` | нет такого контакта, группы, пользователя | нет |
| `AlreadyExistsException` | `already_exists` | контакт или группа уже есть | нет |
| `InvalidArgumentException` | `invalid_argument` | UIN 0, текст не в UTF-8, неизвестный метод | нет, это ошибка в коде |
| `ClosedException` | `closed` | клиент закрыт или использован после `fork()` | создать новый |
| `InternalException` | `internal` | ошибка внутри библиотеки | сообщить разработчикам SDK |

Совет для ботов: ловите `OscarException` вокруг обработки каждого события,
чтобы одна неудачная отправка не роняла весь цикл (см. пример ниже).

## Пример: эхо-бот

Полная версия: [`php/examples/echo_bot.php`](../../php/examples/echo_bot.php).

```php
foreach ($client->events() as $event) {
    try {
        match ($event['type']) {
            'message' => $client->sendMessage($event['sender'], 'echo: ' . $event['text']),
            'authorization_requested' => $client->respondAuthorization($event['uin'], true),
            default => null,
        };
    } catch (OscarException $e) {
        fwrite(STDERR, "{$e->kind}: {$e->getMessage()}\n");
    }
}
```

## Запуск бота на сервере

Бот — обычный долгоживущий процесс, его удобно держать под systemd:

```ini
# /etc/systemd/system/icq-bot.service
[Unit]
Description=ICQ bot
After=network-online.target

[Service]
User=bot
WorkingDirectory=/home/bot/app
Environment=ICQ_UIN=100001
EnvironmentFile=/home/bot/app/.env
ExecStart=/usr/bin/php bot.php
Restart=always
RestartSec=5

[Install]
WantedBy=multi-user.target
```

Пароль держите в `.env` или переменных окружения, а не в коде.

Не пользуйтесь клиентом в процессе, порождённом `pcntl_fork()` после
`Client::connect()`: фоновый поток библиотеки в дочерний процесс не переходит.
В дочернем процессе любой вызов бросает `ClosedException` («client used after
fork()»), родитель продолжает работать. Если нужен форк, делайте его до
подключения и подключайтесь в том процессе, который будет работать с ICQ.

## Веб-чат

PHP-страница под php-fpm живёт доли секунды, поэтому держать ICQ-соединение
сама не может. Рабочая схема: постоянно запущенный PHP-процесс (как бот выше)
держит соединения, а сайт общается с ним через Redis, очередь или
WebSocket-сервер.

## Пересборка библиотек

Готовые библиотеки лежат в `php/lib/<os>-<arch>/`. Собрать заново:

```sh
scripts/build-php.sh host           # под текущую машину
scripts/build-php.sh linux-x86_64   # Linux x86_64, в Docker
scripts/build-php.sh linux-aarch64  # Linux ARM64, в Docker
scripts/build-php.sh all
```

Сборка под Linux идёт в Debian bullseye (glibc 2.31), поэтому библиотека
работает на всех системах с glibc 2.31 и новее.

## Тесты

```sh
# полный тест на локальном тестовом сервере (аккаунты 100001 и 100002)
scripts/test-server.sh start
OSCAR_TEST_HOST=127.0.0.1 OSCAR_TEST_PORT=15190 php php/tests/live_test.php

# проверка только на чтение на настоящем сервере; данные входа берутся из окружения
JIMM_HOST=icq.jimm.online JIMM_PORT=5193 JIMM_TLS=1 \
JIMM_UIN=... JIMM_PASSWORD=... php php/tests/smoke_test.php
```

Не записывайте UIN и пароль в файлы репозитория. Передавайте их через
переменные окружения или `.env`: этот файл уже в `.gitignore`.

## Другие языки

Под пакетом лежит обычная C-библиотека с JSON на входе и выходе
(`crates/oscar-c/include/jimm_oscar.h`). Через неё SDK можно подключить
к любому языку с FFI. Готовые обёртки над той же библиотекой: Go ([GO.md](GO.md)),
Java ([JAVA.md](JAVA.md)), Dart и Flutter ([DART.md](DART.md)).
