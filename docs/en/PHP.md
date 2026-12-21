# PHP: bots and scripts

The `jimm/oscar` package gives PHP the same ICQ client as the other platforms.
The protocol runs in a Rust library, and PHP calls it through the built-in FFI
extension. Nothing needs compiling: the package ships prebuilt libraries.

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

## Requirements

| What | How to check |
|---|---|
| PHP 8.1 or newer | `php -v` |
| The FFI extension | `php -m \| grep FFI` |
| Linux x86_64 or ARM64 (glibc 2.31+, i.e. Ubuntu 20.04+ and Debian 11+), or macOS on Apple Silicon | `uname -m`, `ldd --version` |

FFI has been part of PHP since 7.4. If it is missing, on Ubuntu it comes with
the `php8.x-ffi` package.

By default FFI is allowed only in console scripts (`php bot.php`), which is how
bots run anyway. The package does not suit web requests under php-fpm: a PHP
request lives for seconds, while an ICQ connection must live permanently. A web
chat needs a permanently running intermediary process (see "Web chat").

The same library works with any PHP version from 8.1 on: there is no need to
rebuild it for 8.3, 8.4 and so on.

## Installation

The package lives in the SDK's git repository. In your project's
`composer.json`:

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

Composer downloads only the PHP part and the prebuilt libraries: the Rust code
is excluded through `.gitattributes`.

To use your own build of the library, set its path in the `JIMM_OSCAR_LIB`
environment variable:

```sh
JIMM_OSCAR_LIB=/opt/jimm/libjimm_oscar_c.so php bot.php
```

## How it works

```
PHP script ──FFI──▶ libjimm_oscar_c.so ──▶ Rust background thread ──TCP/TLS──▶ server
     ▲                                            │
     └──────── poll(): events from the queue ◀────┘
```

* The connection lives in a background thread of the library. While PHP is
  busy (querying a database, calling an API, sleeping), the library answers
  the server, keeps the connection up and queues incoming events.
* `poll()` takes the queued events. If there are none, it waits up to
  `$timeoutMs`.
* Calls such as `sendMessage()` block the script until the server answers
  (usually milliseconds, at most `request_timeout_ms`).
* If the network drops, the library reconnects by itself and reports it with
  `disconnected` and `reconnecting` events. There is no need to restart the
  script.

If you do not call `poll()` for a long time, events pile up in memory. In a
bot, call `poll()` or `events()` all the time.

## Connecting

```php
$client = Client::connect($host, $port, $uin, $password, [
    'tls' => true,                       // for port 5193
    'initial_status' => Status::Online,  // or 'away', 'invisible', ...
    'client_name' => 'my bot',           // shown in server logs
    'auto_reconnect' => true,            // true by default
    'request_timeout_ms' => 20000,       // 20 s by default
    'fetch_offline_messages' => true,    // fetch messages that arrived while away
    'legacy_charset' => 'windows1251',   // charset of old clients: windows1251 | latin1
    'allow_password_change_without_tls' => false, // changePassword() without TLS sends it in clear text
    'client_profile' => 'jimm',          // which client to present as: a key from Client::clientProfiles()
    'capabilities' => ['MyAppCalls00001'], // your app's own 16-byte tags, at most 16 (see sendCustom)
    'status_text' => 'at the sea',       // status text right after sign-on
    'x_status' => 10,                    // mood 0–35, see Client::xStatuses()
    'x_status_title' => 'Listening',     // x-status title and description, for clients that ask
    'x_status_description' => 'Kino',
    'away_message' => 'Back at five',    // given to those who ask while away
    'roster_cache' => $cache,            // $client->rosterCache() from an earlier run
]);
```

| icq.jimm.online port | Option |
|---|---|
| 5190 | no TLS |
| 5193 | `'tls' => true` |

**Use TLS outside a test setup.** Without it the password itself is not sent,
but someone who records the traffic can recover a 6–8 character password from
the login exchange offline, and can take over the session with the cookie that
travels in the open. Messages are not encrypted either.

`connect()` returns when sign-on is complete, the contact list is loaded and
the server already counts the account as online: from that moment messages
arrive right away rather than as offline messages.

If the server does not answer (for example, a plain connection to port 5193),
you get a `TimeoutException` after 40 seconds.

`$client->close()` signs off. The object's destructor calls it too.

## Events

`poll(int $timeoutMs = 1000, int $maxEvents = 100): array` returns a list of
events. An empty list means nothing happened. `poll(0)` does not wait at all.

`events(int $timeoutMs = 1000): Generator` is an endless loop over `poll()`
that ends after `close()`.

Each event is an array with a `type` key:

| `type` | Fields | When |
|---|---|---|
| `connected` | `uin`, `status` | signed on (and after every reconnect) |
| `roster_loaded` | `roster` | the contact list after sign-on |
| `roster_changed` | `roster` | the contact list changed |
| `presence_changed` | `uin`, `presence` | a contact changed status |
| `message` | `sender`, `text`, `kind`, `sent_at`, `offline`, `id` | a message arrived |
| `message_acked` | `to`, `id` | the server accepted our message |
| `custom` | `sender`, `capability`, `payload`, `id` | another client sent its own data with `sendCustom()`; `capability` is 32 hex digits, `payload` base64 |
| `status_requested` | `uin`, `what` | another client read our `away_message` or `x_status` text; the SDK answered it |
| `typing` | `uin`, `state` | a contact is typing: `typing`, `paused`, `stopped` |
| `authorization_requested` | `uin`, `reason` | someone asks us for authorization |
| `authorization_replied` | `uin`, `granted`, `reason` | the answer to our request |
| `added_by` | `uin` | someone added us to their contact list |
| `warned` | `level` | we received a warning |
| `rate_limited` | — | the server is throttling us: we send too often |
| `disconnected` | `reason`, `message` | the connection was lost |
| `reconnecting` | `attempt`, `delay_ms` | a sign-on attempt follows in `delay_ms` |
| `events_dropped` | `count` | events were not read in time: at most 10 000 wait, the oldest `count` were dropped. Reload the roster |

`message` fields:

* `kind`: `text` is plain text; `auto_reply` is an automatic reply, do not
  answer it; `url` is a link, with description and address separated by
  U+00FE.
* `sent_at`: the Unix send time, or `null` if the message just arrived. For
  offline messages it is accurate to the minute.
* `offline`: `true` if the message arrived while we were offline.
* `id`: the message's OSCAR cookie as 16 hex digits, what the sender's
  `sendMessage()` returned; `null` for messages from the ICQ offline store.
  Use it for your own read receipts or edits.

Values of `disconnected.reason`:

| `reason` | Meaning | What to do |
|---|---|---|
| `network`, `server_closed` | the network or the server dropped the connection | nothing: `reconnecting` follows |
| `signed_on_elsewhere` | someone signed on with this UIN elsewhere | no reconnect will follow |
| `login_refused` | the password did not work on reconnect | no reconnect will follow |
| `gave_up` | reconnecting ran out of attempts | create a new client |
| `requested` | we called `close()` ourselves | — |

After `signed_on_elsewhere`, `login_refused` and `gave_up` the next `poll()`
throws `ClosedException`, and `events()` simply ends.

The `presence` shape:

```php
[
    'online' => true,
    'status' => 'away',          // null when offline
    'idle_seconds' => 120,       // null when not idle
    'online_since' => 1797269880,
    'avatar' => ['kind' => 1, 'flags' => 0, 'hash' => '0a1b…'], // or null
    'status_text' => 'at the sea', // or null
    'x_status' => ['id' => 10, 'label' => 'Listening to music'], // or null
    'client' => ['name' => 'QIP', 'version' => '8095'],         // or null if unknown
    'capabilities' => ['094613494c7f11d18222444553540000', /* … */], // what the client announced, hex
]
```

`roster_cache` is the contact list from an earlier run: if it has not changed
on the server, sign-on does not download it again. Keep one cache per
account; a damaged one is ignored.

The `roster` shape (also returned by `$client->roster()`):

```php
[
    'groups' => [['id' => 1, 'name' => 'Friends', 'contacts' => [100002, 100003]]],
    'contacts' => [[
        'uin' => 100002,
        'alias' => 'Bob',               // null if not set
        'display_name' => 'Bob',        // alias or UIN
        'group_id' => 1,
        'awaiting_authorization' => false,
        'presence' => [/* as above */],
    ]],
    'visible' => [], 'invisible' => [], 'ignored' => [],
    'privacy_mode' => 'allow_all',
    'own_avatar' => null,
]
```

## Methods

A UIN is always an integer.

| Method | What it does |
|---|---|
| `uin(): int` | own UIN |
| `setStatus(Status $s)` | change status |
| `setIdle(int $seconds)` | report idle time; `0` clears it |
| `setStatusText(string $text)` | status text up to 251 bytes of UTF-8; `''` clears it |
| `setXStatus(?int $id)` | mood 0–35; `null` clears it |
| `setXStatusText(string $title, string $description)` | x-status title (up to 128 bytes) and description (up to 1024), given to clients that ask while a mood is set |
| `setAwayMessage(string $text)` | away message up to 1024 bytes, given while away, N/A, occupied or DND; `''` clears it |
| `fetchAwayMessage(int $uin): ?string` | a contact's away message: from the server, then from their client; `null` if none or no answer in 5 s |
| `fetchXStatusText(int $uin): ?array` | a contact's `title` and `description`, asked from their client; `null` if none or no answer in 5 s |
| `rosterCache(): string` | the contact list as bytes for the `roster_cache` option |
| `traffic(): array` | `['bytes_sent' => int, 'bytes_received' => int]` since connect, every connection and reconnect, TLS included |
| `Client::clientProfiles(): array` | client presets: `key`, `name` (no connection needed) |
| `Client::xStatuses(): array` | every mood: `id`, `label` (no connection needed) |
| `sendMessage(int $to, string $text): string` | returns the message id (see `id` in [events](#events)); send a message: up to 8000 bytes as encoded on the wire, that is ~8000 Latin letters or ~4000 Cyrillic characters; longer gives `InvalidArgumentException` |
| `setTyping(int $to, TypingState $s)` | "typing…" |
| `watchPresence(array $uins)` | presence of people who are not contacts, until the connection ends: call it again on `connected` |
| `roster(): array` | contact list with statuses |
| `addContact(int $uin, int $groupId, ?string $alias = null, string $authMessage = ''): string` | add a contact; returns `added` or `authorization_requested` |
| `removeContact(int $uin)` | remove a contact |
| `renameContact(int $uin, ?string $alias)` | set or clear an alias |
| `moveContact(int $uin, int $groupId)` | move to another group |
| `addGroup(string $name): int` | create a group, returns its id |
| `renameGroup(int $id, string $name)` | rename a group |
| `removeGroup(int $id)` | delete an empty group |
| `requestAuthorization(int $uin, string $message = '')` | ask for authorization |
| `respondAuthorization(int $uin, bool $grant, string $message = '')` | answer a request |
| `preAuthorize(int $uin)` | let a user add us without asking |
| `removeSelfFrom(int $uin)` | remove ourselves from someone else's contact list |
| `addToList(PrivacyList $l, int $uin)` / `removeFromList(...)` | visible, invisible, ignore list |
| `setPrivacyMode(PrivacyMode $m)` | who sees us online |
| `setAuthRequired(bool $required, bool $webAware = false)` | whether adding us needs authorization |
| `searchByUin(int $uin): array` | search by UIN |
| `searchByEmail(string $email): array` | search by e-mail; finds only those who published their e-mail |
| `searchByName(string $first = '', string $last = '', string $nick = ''): array` | search by name |
| `searchWhitePages(array $query): array` | several criteria at once, as jimmapp searches: `uin`, `nickname`, `first_name`, `last_name`, `email`, `city`, `keyword` (matched against interests), `online_only`, `everyone` |
| `profile(int $uin): array` | profile: `basic`, `more`, `work`, `notes` |
| `updateBasicInfo(array $basic)` | replace the basic section of own profile |
| `updateMoreInfo(array $more)` | age, gender, birthday, homepage |
| `updateWorkInfo(array $work)` | work |
| `updateNotes(string $notes)` | "about me" |
| `changePassword(string $new)` | change the password: 6–8 ASCII characters; otherwise `InvalidArgumentException`. Needs TLS or `allow_password_change_without_tls`, because the new password is sent in clear text. If the reply times out, the change may have happened: on the next reconnect the SDK tries the new password when the old one is refused |
| `setAvatar(string $imageBytes): array` | upload an avatar (JPEG/GIF/PNG up to 64 KB) |
| `clearAvatar()` | remove your avatar |
| `sendCustom(int $to, string $capability, string $payload): string` | send your app's own data (calls, read receipts) under a 16-byte capability; up to 8000 bytes; fails if `$to` is offline. See [GUIDE.md](GUIDE.md#your-own-data) |
| `fetchAvatar(int $uin, array $avatar): string` | download someone's avatar; take `$avatar` from `presence` |
| `close()` | sign off |
| `call(string $method, array $args): mixed` | call a library method by name (low level) |

The `update*Info` methods replace a profile section entirely: fields missing
from the array become empty. Take the section from `profile()`, change what you
need and send it back:

```php
$basic = $client->profile($client->uin())['basic'];
$basic['nickname'] = 'Weather bot';
$client->updateBasicInfo($basic);
```

A search result is a list of arrays with the fields `uin`, `nickname`,
`first_name`, `last_name`, `email`, `auth_required`, `online`, `gender` (0 not
set, 1 female, 2 male), `age`.

## Errors

Every error extends `Jimm\Oscar\Exception\OscarException`. The `$e->kind`
property holds the error kind as a string.

| Class | `kind` | When | Retry? |
|---|---|---|---|
| `NetworkException` | `network` | server unreachable, network dropped | yes, later |
| `TimeoutException` | `timeout` | the server did not answer in time; the request may still have been carried out | reads: yes; `sendMessage`: careful, the message may arrive twice |
| `NotConnectedException` | `not_connected` | reconnecting | yes, in a couple of seconds |
| `LoginRefusedException` | `login_refused` | wrong UIN or password; or too many logins from one IP (the message says "too many logins") | no; for the limit, in a minute |
| `RejectedException` | `rejected` | the server refused the request | no |
| `NotFoundException` | `not_found` | no such contact, group or user | no |
| `AlreadyExistsException` | `already_exists` | the contact or group already exists | no |
| `InvalidArgumentException` | `invalid_argument` | UIN 0, text not in UTF-8, unknown method | no, it is a bug in the code |
| `ClosedException` | `closed` | the client is closed or used after `fork()` | create a new one |
| `InternalException` | `internal` | a fault inside the library | report it to the SDK developers |

Tip for bots: catch `OscarException` around the handling of each event, so one
failed send does not break the whole loop (see the example below).

## Example: echo bot

Full version: [`php/examples/echo_bot.php`](../../php/examples/echo_bot.php).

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

## Running a bot on a server

A bot is an ordinary long-running process; systemd is a convenient way to keep
it running:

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

Keep the password in `.env` or environment variables, not in the code.

Do not use the client in a process created by `pcntl_fork()` after
`Client::connect()`: the library's background thread does not carry over into
the child. In the child every call throws `ClosedException` ("client used after
fork()"); the parent keeps working. If you need to fork, do it before
connecting, and connect in the process that will talk to ICQ.

## Web chat

A PHP page under php-fpm lives for a fraction of a second, so it cannot hold an
ICQ connection itself. A working setup: a permanently running PHP process (like
the bot above) holds the connections, and the website talks to it through
Redis, a queue or a WebSocket server.

## Rebuilding the libraries

The prebuilt libraries live in `php/lib/<os>-<arch>/`. To rebuild:

```sh
scripts/build-php.sh host           # for this machine
scripts/build-php.sh linux-x86_64   # Linux x86_64, in Docker
scripts/build-php.sh linux-aarch64  # Linux ARM64, in Docker
scripts/build-php.sh all
```

Linux builds run in Debian bullseye (glibc 2.31), so the library works on every
system with glibc 2.31 or newer.

## Tests

```sh
# full test on the local test server (accounts 100001 and 100002)
scripts/test-server.sh start
OSCAR_TEST_HOST=127.0.0.1 OSCAR_TEST_PORT=15190 php php/tests/live_test.php

# read-only check on the real server; sign-on data comes from the environment
JIMM_HOST=icq.jimm.online JIMM_PORT=5193 JIMM_TLS=1 \
JIMM_UIN=... JIMM_PASSWORD=... php php/tests/smoke_test.php
```

Do not write the UIN and password into repository files. Pass them through
environment variables or `.env`: that file is already in `.gitignore`.

## Other languages

Underneath the package is a plain C library with JSON in and out
(`crates/oscar-c/include/jimm_oscar.h`). Through it the SDK can be used from any
language with an FFI. Ready wrappers on the same library: Go ([GO.md](GO.md)),
Java ([JAVA.md](JAVA.md)), Dart and Flutter ([DART.md](DART.md)).
