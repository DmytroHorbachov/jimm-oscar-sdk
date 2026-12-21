# Go

Package `github.com/DmytroHorbachov/jimm-oscar-sdk/go` (Go 1.23+, cgo). It
wraps the C library `libjimm_oscar_c` (`crates/oscar-c`) and loads it at run
time with `dlopen`, so building a Go program does not need the library.

## Requirements

- Go 1.23 or newer, with cgo: `CGO_ENABLED=1` and a C compiler.
- macOS or Linux (x86_64, aarch64).
- `libjimm_oscar_c.so` / `.dylib`: take it from the GitHub release, from
  `php/lib/<os>-<arch>/`, or build it:
  `cargo build --release -p oscar-c --features tls`.

## Installation

```sh
go get github.com/DmytroHorbachov/jimm-oscar-sdk/go@v0.7.4
```

The library is looked for in this order:

1. `jimmoscar.Load(path)` called before `Connect`;
2. the `JIMM_OSCAR_LIB` environment variable;
3. the folder of the executable;
4. the system loader path (`LD_LIBRARY_PATH`, `DYLD_LIBRARY_PATH`,
   `/usr/local/lib`, ...).

## Example: echo bot

```go
import jimmoscar "github.com/DmytroHorbachov/jimm-oscar-sdk/go"

client, err := jimmoscar.Connect("127.0.0.1", 5190, 100001, os.Getenv("JIMM_PASSWORD"),
    &jimmoscar.Options{TLS: false})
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

A complete program with signal handling: `go/examples/echobot`.

## How it works

`Connect` signs on and returns after the contact list is loaded. The
connection lives in a background thread of the native library: events queue
there until `Poll` or `Events` picks them up. After a network failure the
client reconnects by itself and reports `disconnected` and `reconnecting`.

A `Client` is safe for concurrent use: one goroutine may poll while others
send. Every call blocks its goroutine until the server answers.

Waiting for events costs nothing. One goroutine of the package watches every
client of the process in a single native call (`jimm_wait`) and wakes only
when some client has events, so a process with hundreds of idle clients
sleeps: no thread per client, no periodic wake-ups.

Always `Close` a client. One that is dropped without `Close` is signed off
when the garbage collector finds it, which may be much later. Until then it
stays online and keeps up to 10 000 unread events (then the oldest are
dropped and an `events_dropped` event says how many).

`Load(path)` must come before the first `Connect`; once the library is
loaded, `Load` with another path returns `ErrInvalidArgument`.

## Options

| Field | Default | Meaning |
|---|---|---|
| `TLS` | `false` | connect over TLS |
| `InitialStatus` | `online` | status after sign-on |
| `ClientName` | `jimm-oscar-sdk` and the library version | client name the server sees |
| `LegacyCharset` | `windows1251` | charset of old clients: `windows1251` or `latin1` |
| `AutoReconnect` | `true` | reconnect after network failures; set with `jimmoscar.Bool(false)` |
| `RequestTimeoutMs` | `20000` | how long to wait for a server answer; at least 100 |
| `FetchOfflineMessages` | `true` | download offline messages after sign-on |
| `AllowPasswordChangeWithoutTLS` | `false` | let `ChangePassword` run without TLS, sending the new password in clear text |
| `ClientProfile` | Jimm | which client to present as: a `Key` from `jimmoscar.ClientProfiles()`, e.g. `qip_2005` |
| `Capabilities` | none | your app's own 16-byte tags (`[][16]byte`, at most 16), announced so others know what your client understands; they see them in `Presence.Capabilities` as hex |
| `StatusText` | empty | status text after sign-on |
| `XStatus` | none | mood id 0–35 after sign-on; set with `jimmoscar.Int(10)`; list: `jimmoscar.XStatuses()` |
| `XStatusTitle`, `XStatusDescription` | empty | x-status title and description, for clients that ask |
| `AwayMessage` | empty | given to those who ask while away |
| `RosterCache` | none | `Client.RosterCache()` from an earlier run: an unchanged contact list is not downloaded again |

Use TLS outside a test setup: without it a recorded login can be cracked
offline and the session taken over ([PHP.md](PHP.md#connecting)).

## Events

`Poll(timeout, max)` returns `[]Event`; `Events(ctx)` yields them until the
context ends or the client stops (Go 1.23 range-over-func). `Event.Type` is
one of the `Event*` constants. The fields per type are the same as in
[PHP.md](PHP.md#events): `connected` (`UIN`, `Status`), `message` (`Sender`,
`Text`, `Kind`, `SentAt`, `Offline`), `typing` (`UIN`, `State`),
`disconnected` (`Reason`, `Message`), `reconnecting` (`Attempt`, `DelayMs`),
`events_dropped` (`Count`),
`roster_loaded`/`roster_changed` (`Roster`), `presence_changed` (`UIN`,
`Presence`) and so on. `Event.Raw` keeps the whole JSON object.

## Methods

| Method | What it does |
|---|---|
| `UIN() uint32` | own UIN |
| `SetStatus(Status)`, `SetIdle(seconds)` | presence |
| `SetStatusText(text)`, `SetXStatus(id *int)` | status text (up to 251 bytes) and mood; `""` and `nil` clear them |
| `SetXStatusText(title, description)`, `SetAwayMessage(text)` | x-status text and away message, see [PHP.md](PHP.md#methods) |
| `FetchAwayMessage(uin) (*string, error)`, `FetchXStatusText(uin) (*XStatusText, error)` | a contact's away message and x-status text; `nil` if none or no answer in 5 s. Event `EventStatusRequested` (`UIN`, `What`) tells who read yours |
| `RosterCache() ([]byte, error)` | the contact list for `Options.RosterCache` |
| `Traffic() (Traffic, error)` | bytes sent and received since `Connect` (`BytesSent`, `BytesReceived`), every connection and reconnect, TLS included |
| `SendMessage(to, text)` | send a message; up to 8000 bytes on the wire |
| `SendCustom(to, capability [16]byte, payload) (string, error)` | send your app's own data (calls, read receipts); the recipient gets `EventCustom` with `Capability` (hex) and `Payload` ([GUIDE.md](GUIDE.md#your-own-data)) |
| `SendMessageWithID(to, text) (string, error)` | the same, and returns the message id (16 hex digits) that the recipient sees as `Event.ID` |
| `SetTyping(to, TypingState)` | "typing…" |
| `WatchPresence(uins...)` | presence of people who are not contacts, until the connection ends: call it again on `EventConnected` |
| `Roster() (*Roster, error)` | contact list with presence |
| `AddContact(uin, groupID, alias, authMessage) (string, error)` | returns `added` or `authorization_requested` |
| `RemoveContact`, `RenameContact`, `MoveContact` | contacts |
| `AddGroup(name) (int, error)`, `RenameGroup`, `RemoveGroup` | groups |
| `RequestAuthorization`, `RespondAuthorization`, `PreAuthorize`, `RemoveSelfFrom` | authorization |
| `AddToList`, `RemoveFromList`, `SetPrivacyMode`, `SetAuthRequired` | privacy |
| `SearchByUIN`, `SearchByEmail`, `SearchByName` | directory |
| `SearchWhitePages(WhitePagesQuery{FirstName: "Bob", City: "Kyiv", OnlineOnly: true})` | several criteria at once, as jimmapp searches; `Everyone: true` for everyone; `Keyword` is matched against interests |
| `Profile(uin) (*Profile, error)` | `Basic`, `More`, `Work`, `Notes` |
| `UpdateBasicInfo`, `UpdateMoreInfo`, `UpdateWorkInfo`, `UpdateNotes` | own profile |
| `ChangePassword(password)` | 6–8 ASCII characters; needs TLS or `AllowPasswordChangeWithoutTLS` |
| `SetAvatar(image) (*AvatarRef, error)`, `ClearAvatar()`, `FetchAvatar(uin, ref)` | avatars |
| `Call(method, args, out)` | any native method by name (see [PHP.md](PHP.md#methods)) |
| `Close()` | sign off; safe to call twice |

## Errors

Every method returns `*jimmoscar.Error` with a `Kind`. Test it with
`errors.Is(err, jimmoscar.ErrNotFound)` and the other `Err*` sentinels.
`jimmoscar.Retryable(err)` is true for `network`, `timeout` and
`not_connected`. The kinds and what to do about each are listed in
[PHP.md](PHP.md#errors).

## Running in production

- Run one `Client` per account for the whole life of the process; do not
  reconnect per request.
- Read events all the time (a goroutine with `Events`), otherwise they pile
  up in memory.
- On `ErrTimeout` from `SendMessage` the message may still arrive; do not
  resend blindly.
- After `disconnected` with reason `signed_on_elsewhere`, `login_refused` or
  `gave_up`, the client stops: `Events` ends. Create a new client if needed.
- The server limits sign-ons per IP; a crash loop that reconnects every
  second gets refused with `login_refused` ("too many logins").

## Tests

```sh
cd go && CGO_ENABLED=1 go test ./...                 # unit tests
scripts/test-server.sh start
CGO_ENABLED=1 JIMM_OSCAR_LIB=$PWD/../target/release/libjimm_oscar_c.dylib \
  OSCAR_TEST_HOST=127.0.0.1 OSCAR_TEST_PORT=15190 go test -run TestLive ./...
```
