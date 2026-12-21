# Java

Пакет `io.github.dmytrohorbachov:jimm-oscar` (Java 11+). Это обёртка над
C-библиотекой `libjimm_oscar_c` (`crates/oscar-c`) через
[JNA](https://github.com/java-native-access/jna). Единственная зависимость —
JNA; JSON разбирается внутри пакета.

В jar уже лежит нативная библиотека для Linux x86_64, Linux aarch64 и macOS
arm64, так что на этих системах больше ничего ставить не нужно.

На Android используйте привязки для Kotlin ([BINDINGS.md](BINDINGS.md)).

## Установка

Jar прикреплён к каждому релизу на GitHub (`jimm-oscar-<версия>.jar`).
Добавьте его вместе с JNA в class path:

```sh
java -cp jimm-oscar-0.7.4.jar:jna-5.17.0.jar:. MyBot
```

С Maven установите jar в локальный репозиторий и подключите зависимость:

```sh
mvn install:install-file -Dfile=jimm-oscar-0.7.4.jar -DpomFile=java/pom.xml
```

```xml
<dependency>
  <groupId>io.github.dmytrohorbachov</groupId>
  <artifactId>jimm-oscar</artifactId>
  <version>0.7.4</version>
</dependency>
```

Собрать из исходников: `java/build.sh` (Maven не нужен) или
`mvn -f java/pom.xml package`.

Нативная библиотека берётся по порядку: системное свойство `jimm.oscar.lib`,
переменная окружения `JIMM_OSCAR_LIB`, jar, затем `jna.library.path` и
системные пути загрузчика.

## Пример: эхо-бот

```java
try (JimmClient client = JimmClient.connect("127.0.0.1", 5190, 100001,
        System.getenv("JIMM_PASSWORD"), new Options().tls(false))) {
    while (true) {
        for (Event e : client.poll(Duration.ofSeconds(1))) {
            if (Event.TYPE_MESSAGE.equals(e.type()) && !"auto_reply".equals(e.kind())) {
                client.sendMessage(e.sender(), "echo: " + e.text());
            }
        }
    }
}
```

Полная программа: `java/examples/EchoBot.java`.

## Как это работает

`connect` входит в сеть и возвращается, когда загружен контакт-лист.
Соединение живёт в фоновом потоке нативной библиотеки: события копятся там,
пока их не заберёт `poll`. После сбоя сети клиент сам переподключается и
сообщает об этом событиями `disconnected` и `reconnecting`.

`JimmClient` потокобезопасен: один поток читает события, другие отправляют.
Вызовы блокируют поток до ответа сервера. Класс реализует `AutoCloseable`:
используйте try-with-resources. Клиент, брошенный без `close()`, выйдет из
сети через `Cleaner`, когда его найдёт сборщик мусора, а это может быть сильно
позже или никогда; до тех пор он онлайн и хранит до 10 000 непрочитанных
событий (дальше самые старые выбрасываются, и `events_dropped` сообщает,
сколько).

## Настройки

`new Options()` с цепочкой сеттеров: `tls`, `initialStatus`, `clientName`,
`legacyCharset` (`windows1251` или `latin1`), `autoReconnect`,
`requestTimeoutMs`, `fetchOfflineMessages`, `allowPasswordChangeWithoutTls`,
`clientProfile` (`key` из `JimmClient.clientProfiles()`),
`capabilities(byte[]...)` (свои 16-байтные метки приложения, до 16; другие
видят их в `capabilities` присутствия в hex), `statusText`,
`xStatus` (0–35, список — `JimmClient.xStatuses()`), `xStatusText(title,
description)`, `awayMessage`, `rosterCache(byte[])`.
Незаданные значения берутся по умолчанию из библиотеки (см.
[GO.md](GO.md#настройки)). Вне тестового стенда включайте TLS.

## События

`poll(Duration timeout)` возвращает `List<Event>`; пустой список значит, что
ничего не произошло. `Event.type()` — одна из констант `Event.TYPE_*`.
Короткие геттеры: `sender()`, `text()`, `kind()`, `offline()`, `id()`, `capability()`, `payload()`, `uin()`,
`reason()`; любое другое поле — через `getString`, `getLong`, `getBoolean`,
`getObject` или `data()`. Поля каждого типа — в [PHP.md](PHP.md#события).

## Методы

Тот же набор, что в PHP, с именами в стиле Java: `setStatus(Status)`,
`setIdle`, `sendMessage(long to, String text)`, `setTyping`,
`watchPresence(long...)`, `roster()`,
`addContact`, `removeContact`, `renameContact`, `moveContact`, `addGroup`,
`renameGroup`, `removeGroup`, `requestAuthorization`, `respondAuthorization`,
`preAuthorize`, `removeSelfFrom`, `addToList`, `removeFromList`,
`setPrivacyMode`, `setAuthRequired`, `searchByUin`, `searchByEmail`,
`searchByName`, `searchWhitePages(new WhitePagesQuery().city(…).onlineOnly(true))`,
`profile`, `updateBasicInfo`, `updateMoreInfo`,
`updateWorkInfo`, `updateNotes`, `changePassword`, `setAvatar(byte[])`,
`clearAvatar()`, `fetchAvatar`, `sendCustom(long, byte[], byte[])`, `setStatusText`, `setXStatus(Integer)`, `setXStatusText`,
`setAwayMessage`, `fetchAwayMessage(long)` (String или null),
`fetchXStatusText(long)` (Map или null), `rosterCache()`, `traffic()`,
`call(method, args)`, `close()`. Описания и ограничения — в
[PHP.md](PHP.md#методы).

## Ошибки

Каждый метод бросает `OscarException` (unchecked) с `kind()` типа
`ErrorKind`. `isRetryable()` даёт `true` для `NETWORK`, `TIMEOUT` и
`NOT_CONNECTED`. Что значит каждый вид — в [PHP.md](PHP.md#ошибки).

## В продакшне

- Держите один клиент на аккаунт всё время работы сервиса и отдельный поток,
  который читает события; отправлять можно из любого потока.
- Если `sendMessage` бросил `TIMEOUT`, сообщение всё равно может дойти.
- После `disconnected` с причиной `signed_on_elsewhere`, `login_refused` или
  `gave_up` вызов `poll` бросает `CLOSED`: при необходимости создайте новый
  клиент.

## Тесты

```sh
java/build.sh test                                   # unit-проверки
scripts/test-server.sh start
OSCAR_TEST_HOST=127.0.0.1 OSCAR_TEST_PORT=15190 java/build.sh test
```
