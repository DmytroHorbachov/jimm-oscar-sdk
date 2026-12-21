# Dart и Flutter

Два пакета:

| Пакет | Папка | Для чего |
|---|---|---|
| `jimm_oscar` | `dart/` | клиент на `dart:ffi`: Dart на серверах с macOS и Linux, а также основа плагина |
| `jimm_oscar_flutter` | `flutter/` | Flutter-плагин: кладёт нативную библиотеку в приложение для Android (arm64-v8a, armeabi-v7a, x86_64) и iOS (устройство и симулятор) и реэкспортирует `jimm_oscar` |

Каждый вызов выполняется во вспомогательном isolate (`Isolate.run`), поэтому
блокирующие вызовы нативной библиотеки не замораживают интерфейс.

## Установка

Flutter-приложение (Android, iOS):

```yaml
dependencies:
  jimm_oscar_flutter:
    git:
      url: https://github.com/DmytroHorbachov/jimm-oscar-sdk
      path: flutter
      ref: v0.7.4
```

На Android нужно разрешение `INTERNET`, его добавляет манифест плагина.
iOS 13+.

Программа на Dart (сервер, CLI):

```yaml
dependencies:
  jimm_oscar:
    git:
      url: https://github.com/DmytroHorbachov/jimm-oscar-sdk
      path: dart
      ref: v0.7.4
```

и укажите путь к `libjimm_oscar_c` (из релиза на GitHub или из `php/lib/`):
через `JimmOscar.libraryPath` или переменную окружения `JIMM_OSCAR_LIB`.

## Пример

```dart
import 'package:jimm_oscar_flutter/jimm_oscar_flutter.dart'; // или package:jimm_oscar/jimm_oscar.dart

final client = await JimmClient.connect('icq.example.org', 5190, 100001, password,
    const ConnectOptions(tls: false));

final sub = client.events().listen((e) async {
  if (e.type == EventType.message && e.kind != 'auto_reply') {
    await client.sendMessage(e.sender, 'echo: ${e.text}');
  }
});

// потом
await sub.cancel();
await client.close();
```

Небольшое приложение-чат: `flutter/example` (один раз выполните в этой папке
`flutter create --platforms=android,ios .`, затем `flutter run`).

## Как это работает

`connect` завершается после входа и загрузки контакт-листа. Соединение живёт
в фоновом потоке нативной библиотеки: события копятся там, пока их не заберут
`poll` или `events()`. После сбоя сети клиент сам переподключается и сообщает
об этом событиями `disconnected` и `reconnecting`.

`poll` и `events()` работают в одном вспомогательном isolate на клиента,
который запускается при первом вызове; остальные вызовы идут каждый в своём
коротком isolate. Всегда вызывайте `close`: клиент, брошенный без него,
выйдет из сети через `Finalizer`, когда его найдёт сборщик мусора, а это может
быть сильно позже или никогда. До тех пор он онлайн и хранит до 10 000
непрочитанных событий (дальше самые старые выбрасываются, и `events_dropped`
сообщает, сколько).

## Настройки

`ConnectOptions(tls:, initialStatus:, clientName:, legacyCharset:,
autoReconnect:, requestTimeout:, fetchOfflineMessages:,
allowPasswordChangeWithoutTls:, clientProfile:, capabilities:, statusText:, xStatus:,
xStatusTitle:, xStatusDescription:, awayMessage:, rosterCache:)`; `null` оставляет значение библиотеки по умолчанию (см.
[GO.md](GO.md#настройки)). Вне тестового стенда включайте TLS.
`clientProfile` — `key` из `JimmOscar.clientProfiles()`, `xStatus` — номер
0–35 из `JimmOscar.xStatuses()`, `rosterCache` — то, что вернул
`client.rosterCache()` в прошлый запуск. `capabilities` — свои 16-байтные
метки приложения (до 16), например `ascii.encode('MyAppCalls00001')`: другие
видят их в `capabilities` присутствия в hex и знают, что понимает ваш клиент.

## События

`events()` — это `Stream<OscarEvent>`, который завершается, когда клиент
останавливается;
отмена подписки возвращается в пределах таймаута опроса (500 мс), даже если
событий нет, и клиент продолжает работать; `poll(timeout:)` возвращает одну пачку. `OscarEvent.type` —
константа из `EventType`. Геттеры: `sender`, `text`, `kind`, `offline`,
`sentAt`, `id`, `capability`, `payload`, `uin`, `status`, `typingState`, `reason`; всё остальное — в `data`.
Поля каждого типа — в [PHP.md](PHP.md#события).

## Методы

Те же методы, что в PHP, но возвращают `Future`: `setStatus`, `setIdle`,
`sendMessage`, `setTyping`, `watchPresence`, `roster`, `addContact`, `removeContact`,
`renameContact`, `moveContact`, `addGroup`, `renameGroup`, `removeGroup`,
`requestAuthorization`, `respondAuthorization`, `preAuthorize`,
`removeSelfFrom`, `addToList`, `removeFromList`, `setPrivacyMode`,
`setAuthRequired`, `searchByUin`, `searchByEmail`, `searchByName`,
`searchWhitePages(firstName:, city:, keyword:, onlineOnly:, everyone:, …)`,
`profile`, `updateBasicInfo`, `updateMoreInfo`, `updateWorkInfo`,
`updateNotes`, `changePassword`, `setAvatar`, `clearAvatar`, `fetchAvatar`, `sendCustom`,
`setStatusText`, `setXStatus`, `setXStatusText`, `setAwayMessage`,
`fetchAwayMessage` (`String?`), `fetchXStatusText` (Map или null),
`rosterCache`, `traffic` (сколько байт отправлено и принято после connect), `call`, `close`. Описания и ограничения — в [PHP.md](PHP.md#методы).

## Ошибки

Каждый метод бросает `OscarException` с полем `kind` типа `ErrorKind`;
`isRetryable` даёт `true` для `network`, `timeout` и `notConnected`. Что
значит каждый вид — в [PHP.md](PHP.md#ошибки).

## Мобильные приложения в продакшне

- В фоне система приостанавливает приложение: соединение рвётся, и клиент
  переподключается, когда приложение возвращается. Чтобы сообщения доходили,
  пока приложение закрыто, нужны push-уведомления от вашего бэкенда.
- Держите один клиент на аккаунт, например в provider или синглтоне, и
  закрывайте его при выходе из аккаунта.
- Если `sendMessage` бросил `timeout`, сообщение всё равно может дойти.

## Пересборка нативных библиотек

```sh
scripts/build-flutter.sh android   # нужны NDK и cargo-ndk
scripts/build-flutter.sh ios       # нужен Xcode
```

## Тесты

```sh
cd dart && dart test                                 # unit-тесты
scripts/test-server.sh start
JIMM_OSCAR_LIB=$PWD/../target/release/libjimm_oscar_c.dylib \
  OSCAR_TEST_HOST=127.0.0.1 OSCAR_TEST_PORT=15190 dart test
```
