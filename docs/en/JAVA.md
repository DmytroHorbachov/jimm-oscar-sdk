# Java

Package `io.github.dmytrohorbachov:jimm-oscar` (Java 11+). It wraps the C
library `libjimm_oscar_c` (`crates/oscar-c`) through
[JNA](https://github.com/java-native-access/jna). The only dependency is JNA;
JSON is handled inside the package.

The jar carries the native library for Linux x86_64, Linux aarch64 and macOS
arm64, so nothing else needs installing on those systems.

On Android use the Kotlin bindings instead ([BINDINGS.md](BINDINGS.md)).

## Installation

The jar is attached to each GitHub release (`jimm-oscar-<version>.jar`). Add
it with JNA to the class path:

```sh
java -cp jimm-oscar-0.7.4.jar:jna-5.17.0.jar:. MyBot
```

With Maven, install the jar into the local repository and depend on it:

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

To build it from source: `java/build.sh` (no Maven needed) or
`mvn -f java/pom.xml package`.

The native library is taken from, in order: the `jimm.oscar.lib` system
property, the `JIMM_OSCAR_LIB` environment variable, the jar, then
`jna.library.path` and the system loader path.

## Example: echo bot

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

A complete program: `java/examples/EchoBot.java`.

## How it works

`connect` signs on and returns after the contact list is loaded. The
connection lives in a background thread of the native library: events queue
there until `poll` picks them up. After a network failure the client
reconnects by itself and reports `disconnected` and `reconnecting`.

`JimmClient` is thread-safe: one thread may poll while others send. Calls
block the calling thread until the server answers. It implements
`AutoCloseable`: use try-with-resources. A client dropped without `close()`
is signed off by a `Cleaner` when the garbage collector finds it, which may be
much later or never; until then it stays online and keeps up to 10 000 unread
events (then the oldest are dropped and `events_dropped` says how many).

## Options

`new Options()` with chained setters: `tls`, `initialStatus`, `clientName`,
`legacyCharset` (`windows1251` or `latin1`), `autoReconnect`,
`requestTimeoutMs`, `fetchOfflineMessages`, `allowPasswordChangeWithoutTls`,
`clientProfile` (a `key` from `JimmClient.clientProfiles()`),
`capabilities(byte[]...)` (your app's own 16-byte tags, at most 16; others
see them in the presence `capabilities` as hex), `statusText`,
`xStatus` (0–35, list: `JimmClient.xStatuses()`), `xStatusText(title,
description)`, `awayMessage`, `rosterCache(byte[])`.
Unset values keep the library defaults (as in [GO.md](GO.md#options)). Use
TLS outside a test setup.

## Events

`poll(Duration timeout)` returns `List<Event>`; an empty list means nothing
happened. `Event.type()` is one of the `Event.TYPE_*` constants. Shortcuts:
`sender()`, `text()`, `kind()`, `offline()`, `id()`, `capability()`, `payload()`, `uin()`, `reason()`; any other
field through `getString`, `getLong`, `getBoolean`, `getObject` or `data()`.
The fields per type are listed in [PHP.md](PHP.md#events).

## Methods

The same set as PHP, with Java names: `setStatus(Status)`, `setIdle`,
`sendMessage(long to, String text)`, `setTyping`,
`watchPresence(long...)`, `roster()`, `addContact`,
`removeContact`, `renameContact`, `moveContact`, `addGroup`, `renameGroup`,
`removeGroup`, `requestAuthorization`, `respondAuthorization`,
`preAuthorize`, `removeSelfFrom`, `addToList`, `removeFromList`,
`setPrivacyMode`, `setAuthRequired`, `searchByUin`, `searchByEmail`,
`searchByName`, `searchWhitePages(new WhitePagesQuery().city(…).onlineOnly(true))`,
`profile`, `updateBasicInfo`, `updateMoreInfo`,
`updateWorkInfo`, `updateNotes`, `changePassword`, `setAvatar(byte[])`,
`clearAvatar()`, `fetchAvatar`, `sendCustom(long, byte[], byte[])`, `setStatusText`, `setXStatus(Integer)`, `setXStatusText`,
`setAwayMessage`, `fetchAwayMessage(long)` (String or null),
`fetchXStatusText(long)` (map or null), `rosterCache()`, `traffic()`,
`call(method, args)`, `close()`. Descriptions and limits:
[PHP.md](PHP.md#methods).

## Errors

Every method throws `OscarException` (unchecked) with `kind()` of type
`ErrorKind`. `isRetryable()` is true for `NETWORK`, `TIMEOUT` and
`NOT_CONNECTED`. What each kind means: [PHP.md](PHP.md#errors).

## Running in production

- Keep one client per account for the life of the service and a dedicated
  thread that polls; send from any thread.
- On `TIMEOUT` from `sendMessage` the message may still arrive.
- After `disconnected` with reason `signed_on_elsewhere`, `login_refused` or
  `gave_up`, `poll` throws `CLOSED`: create a new client if needed.

## Tests

```sh
java/build.sh test                                   # unit checks
scripts/test-server.sh start
OSCAR_TEST_HOST=127.0.0.1 OSCAR_TEST_PORT=15190 java/build.sh test
```
