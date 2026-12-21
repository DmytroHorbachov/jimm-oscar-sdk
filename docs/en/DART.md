# Dart and Flutter

Two packages:

| Package | Folder | For |
|---|---|---|
| `jimm_oscar` | `dart/` | the client, on `dart:ffi`; Dart on macOS and Linux servers, and the base of the plugin |
| `jimm_oscar_flutter` | `flutter/` | Flutter plugin that bundles the native library for Android (arm64-v8a, armeabi-v7a, x86_64) and iOS (device and simulator), and re-exports `jimm_oscar` |

Every call runs on a helper isolate (`Isolate.run`), so the native library's
blocking calls never freeze the UI.

## Installation

Flutter app (Android, iOS):

```yaml
dependencies:
  jimm_oscar_flutter:
    git:
      url: https://github.com/DmytroHorbachov/jimm-oscar-sdk
      path: flutter
      ref: v0.7.4
```

Android needs the `INTERNET` permission; the plugin's manifest adds it.
iOS 13+.

Dart program (server, CLI):

```yaml
dependencies:
  jimm_oscar:
    git:
      url: https://github.com/DmytroHorbachov/jimm-oscar-sdk
      path: dart
      ref: v0.7.4
```

and point it to `libjimm_oscar_c` (from the GitHub release or `php/lib/`):
set `JimmOscar.libraryPath` or the `JIMM_OSCAR_LIB` environment variable.

## Example

```dart
import 'package:jimm_oscar_flutter/jimm_oscar_flutter.dart'; // or package:jimm_oscar/jimm_oscar.dart

final client = await JimmClient.connect('icq.example.org', 5190, 100001, password,
    const ConnectOptions(tls: false));

final sub = client.events().listen((e) async {
  if (e.type == EventType.message && e.kind != 'auto_reply') {
    await client.sendMessage(e.sender, 'echo: ${e.text}');
  }
});

// later
await sub.cancel();
await client.close();
```

A small chat app: `flutter/example` (run `flutter create --platforms=android,ios .`
in that folder once, then `flutter run`).

## How it works

`connect` completes after sign-on and the contact list. The connection lives
in a background thread of the native library: events queue there until
`poll` or `events()` reads them. After a network failure the client
reconnects by itself and reports `disconnected` and `reconnecting`.

`poll` and `events()` run on one helper isolate per client, started on first
use; other calls each run on a short-lived isolate. Always `close` a client:
one dropped without it is signed off by a `Finalizer` when the garbage
collector finds it, which may be much later or never. Until then it stays
online and keeps up to 10 000 unread events (then the oldest are dropped and
`events_dropped` says how many).

## Options

`ConnectOptions(tls:, initialStatus:, clientName:, legacyCharset:,
autoReconnect:, requestTimeout:, fetchOfflineMessages:,
allowPasswordChangeWithoutTls:, clientProfile:, capabilities:, statusText:, xStatus:,
xStatusTitle:, xStatusDescription:, awayMessage:, rosterCache:)`; null keeps the library default (as in
[GO.md](GO.md#options)). Use TLS outside a test setup. `clientProfile` is a
`key` from `JimmOscar.clientProfiles()`, `xStatus` an id 0–35 from
`JimmOscar.xStatuses()`, `rosterCache` what `client.rosterCache()` returned
in an earlier run. `capabilities` are your app's own 16-byte tags (at most
16), such as `ascii.encode('MyAppCalls00001')`: others see them in the
presence `capabilities` as hex and know what your client understands.

## Events

`events()` is a `Stream<OscarEvent>` that ends when the client stops;
cancelling the subscription returns within the poll timeout (500 ms) even
when no events come, and the client keeps working;
`poll(timeout:)` returns one batch. `OscarEvent.type` is an `EventType`
constant. Getters: `sender`, `text`, `kind`, `offline`, `sentAt`, `id`, `capability`, `payload`, `uin`,
`status`, `typingState`, `reason`; everything else in `data`. Fields per
type: [PHP.md](PHP.md#events).

## Methods

`Future`-returning versions of the PHP methods: `setStatus`, `setIdle`,
`sendMessage`, `setTyping`, `watchPresence`, `roster`, `addContact`, `removeContact`,
`renameContact`, `moveContact`, `addGroup`, `renameGroup`, `removeGroup`,
`requestAuthorization`, `respondAuthorization`, `preAuthorize`,
`removeSelfFrom`, `addToList`, `removeFromList`, `setPrivacyMode`,
`setAuthRequired`, `searchByUin`, `searchByEmail`, `searchByName`,
`searchWhitePages(firstName:, city:, keyword:, onlineOnly:, everyone:, …)`,
`profile`, `updateBasicInfo`, `updateMoreInfo`, `updateWorkInfo`,
`updateNotes`, `changePassword`, `setAvatar`, `clearAvatar`, `fetchAvatar`, `sendCustom`,
`setStatusText`, `setXStatus`, `setXStatusText`, `setAwayMessage`,
`fetchAwayMessage` (`String?`), `fetchXStatusText` (map or null),
`rosterCache`, `traffic` (bytes sent and received since connect), `call`, `close`. Descriptions and limits: [PHP.md](PHP.md#methods).

## Errors

Every method throws `OscarException` with `kind` of type `ErrorKind`;
`isRetryable` is true for `network`, `timeout` and `notConnected`. What each
kind means: [PHP.md](PHP.md#errors).

## Mobile apps in production

- The OS suspends apps in the background; the connection drops and the
  client reconnects when the app comes back. For delivery while the app is
  closed you need push notifications from your own backend.
- Keep one client per account, for example in a provider or a singleton,
  and close it on sign-out.
- On `timeout` from `sendMessage` the message may still arrive.

## Rebuilding the native libraries

```sh
scripts/build-flutter.sh android   # needs the NDK and cargo-ndk
scripts/build-flutter.sh ios       # needs Xcode
```

## Tests

```sh
cd dart && dart test                                 # unit tests
scripts/test-server.sh start
JIMM_OSCAR_LIB=$PWD/../target/release/libjimm_oscar_c.dylib \
  OSCAR_TEST_HOST=127.0.0.1 OSCAR_TEST_PORT=15190 dart test
```
