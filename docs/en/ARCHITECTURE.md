# Architecture

In short: **the protocol is separate from the network, one task owns the state,
everything else is messages**. Below is what that means and why.

## Layers

```text
┌────────────────────────────────────────────────────────────┐
│ oscar-ffi      Kotlin / Swift / Python (UniFFI)             │  flat types, callback
│ oscar-c        C ABI + JSON → PHP (FFI)                     │  handles, poll
├────────────────────────────────────────────────────────────┤
│ oscar-client                                                │
│   Client ──Command──▶ Session (actor) ◀── FrameReader      │  async, tokio
│     ▲                    │                                  │
│     └──── oneshot ───────┤──Event──▶ Events                 │
│                          ▼                                  │
│   domain:  Uin, Roster, Presence, Message                   │  rules, no I/O
├────────────────────────────────────────────────────────────┤
│ oscar-proto    bytes ⇄ types: FLAP, SNAC, TLV, messages     │  sans-IO, no async
└────────────────────────────────────────────────────────────┘
```

| Crate | Depends on | Async | Knows the network |
|---|---|---|---|
| `oscar-proto` | `bytes`, `md-5`, `encoding_rs` | no | no |
| `oscar-client` | `oscar-proto`, `tokio` | yes | yes |
| `oscar-ffi` | `oscar-client`, `uniffi` | yes | through the client |
| `oscar-c` | `oscar-client`, `serde_json` | inside; blocking to the outside | through the client |

## 1. `oscar-proto`: the protocol without I/O (sans-IO)

The crate only turns bytes into types and back. It opens no sockets, never
waits, and knows nothing about tokio.

```rust
let frame = flap::Frame::decode(&mut buf)?;          // None: not enough data yet
let (header, body) = snac::decode(frame.payload)?;
let msg = messages::decode(&header, body, legacy)?;  // Incoming::Message(...)
```

Why:

- **Tests without a server.** Every format is checked on a byte array.
- **Reuse.** The same code fits a server, a sniffer or another runtime.
- **No hidden dependencies.** The protocol is easy to read: no `await` in the
  middle of parsing.

Outgoing messages implement the `Outgoing` trait with `FAMILY` and `SUBTYPE`
constants, so the SNAC number cannot be mixed up:

```rust
pub trait Outgoing {
    const FAMILY: u16;
    const SUBTYPE: u16;
    fn encode_body(&self, w: &mut Writer);
}
```

Incoming messages are collected in one `enum Incoming`. Unknown SNACs end up in
`Incoming::Unknown` and do not bring the session down.

## 2. Domain (DDD-lite)

`oscar-client/src/domain` holds plain types and rules, with no network.

| Type | DDD role | Guarantees |
|---|---|---|
| `Uin` | value object | not 0, digits only; cannot be confused with a `u32` |
| `Presence`, `OnlineInfo` | value object | "offline" cannot be confused with "online without a status" |
| `Message` | value object | the text is already decoded |
| `Roster` | **aggregate** | every contact list change goes through it |

### Roster: plan → confirmation → apply

The server-side contact list (feedbag) is a set of items with group and item
ids. Mistakes are easy: an id already in use, a contact in a group that does
not exist, the group order. So `Roster` separates deciding from applying:

```text
1. roster.plan_add_contact(uin, group) → FeedbagChange { insert, update, delete }
                                           (checks, new ids; Roster unchanged)
2. the session sends the change to the server and waits for a reply per item
3. server says OK      → roster.apply(&change)   → Event::RosterChanged
   server refuses      → error to the caller, Roster unchanged
```

Benefits:

- the local list **never diverges** from the server;
- every check (`AlreadyExists`, `NotFound`, "group is not empty") is a plain
  function covered by unit tests without a network;
- changes from another device go through the same `apply`.

The aggregate knows nothing about the network, and the network knows nothing
about the rules. The session connects them.

## 3. Session: an actor instead of mutexes

All mutable state — the socket, `Roster`, pending replies — belongs to **one
task** (`session/actor.rs`). It loops, waiting for one of three things:

```rust
loop {
    tokio::select! {
        frame = reader.next() => self.on_frame(frame),     // from the server
        cmd = commands.recv() => self.on_command(cmd),     // from Client
        _ = keepalive.tick() => self.ping(),
    }
}
```

`Client` is only a channel sender (`mpsc::Sender<Command>`), so it is cheap to
clone and safe to use from any thread. Every command carries a
`oneshot::Sender` for the reply:

```rust
pub async fn remove_contact(&self, uin: Uin) -> Result<()> {
    self.call(|reply| Command::Feedbag(FeedbagOp::RemoveContact { uin }, reply)).await
}
```

Why an actor and not `Arc<Mutex<State>>`:

| | Actor | Mutex |
|---|---|---|
| races on state | impossible: one owner | every `lock` needs care |
| deadlocks | none | possible with nested locks |
| order of operations | channel queue | up to the scheduler |
| `await` inside | safe | a `std::Mutex` must not be held across `await` |

### Matching replies

Every request has a `request_id`, and the server echoes it in the reply. The
session keeps a `HashMap<u32, Pending>`, where `Pending` knows what to do with
the reply: hand over avatar bytes, collect search pages, count a contact list
change as confirmed. If no reply comes, `Client` gets `Error::Timeout` and the
entry is removed.

### Contact list changes one at a time

Contact list changes run strictly in order: the next one does not start until
the server answers the previous one. Otherwise two concurrent `add_contact`
calls could take the same item id.

## 4. Supervisor: reconnecting

`session/supervisor.rs` starts the session and watches it:

```text
spawn ──▶ sign_on ──▶ Session::run ──(drop)──▶ may we retry?
                ▲                                     │ yes
                └──────── wait (1 s, 2 s, 4 s…) ◀─────┘
```

- The first sign-on must succeed, otherwise `Client::connect` returns the
  error right away.
- While reconnecting, commands get `NotConnected` instead of hanging.
- `DisconnectReason::allows_reconnect` decides whether to retry: network
  failures and server closes are retried; signing on elsewhere and a wrong
  password are not.
- The password lives in `Arc<Mutex<Credentials>>`. Only `change_password`
  changes it, and after the change reconnects use the new password.

## 5. Events

`Events` is a queue of its own (`event.rs`) that never blocks the sender. The
session never waits for a slow event consumer, otherwise a slow UI would slow
down receiving messages. The queue holds at most `EVENT_QUEUE_LIMIT` (10 000)
events; when it is full the oldest is dropped, and the reader then gets
`EventsDropped { count }` first. So a client nobody reads takes bounded memory,
and an app that falls behind learns that it should reload its state.

## 6. FFI

`oscar-ffi` adds no logic. It translates types into ones Kotlin and Swift
understand:

| Rust | FFI | Why |
|---|---|---|
| `Uin` | `u32` | a plain number is easier in Kotlin/Swift |
| `Event` (with a `Roster` inside) | `SdkEvent` with a flat `RosterInfo` | records without methods |
| `Events` (channel) | `EventListener.on_event` | a callback is more familiar than a channel |
| `Error` | `SdkError` | becomes `SdkException` in Kotlin and `Error` in Swift |
| `async fn` | `suspend fun` / `async` | UniFFI with the tokio runtime |

## 7. C ABI for PHP (`oscar-c`)

PHP has no async and no callbacks from foreign threads, so it gets a separate
thin layer with a different approach than UniFFI:

| Decision | Why |
|---|---|
| All communication is JSON strings | one format for any language; in PHP it is `json_decode` |
| A client is a numeric handle, not a pointer | a bug in PHP code gives `closed`, not a crashed process |
| Events are fetched with `jimm_poll` | instead of a callback: fits a `while (true)` loop naturally |
| `jimm_wait` reports which clients have events | one blocked thread can watch every client; the Go wrapper does this, so idle clients cost no CPU |
| Calls block; the network runs on a background tokio runtime (2 threads) | PHP code stays simple, and the connection lives while PHP is busy |
| Every function catches panics | a Rust bug becomes an `internal` exception, PHP does not crash |
| `unsafe` only in `ffi.rs` | the rest of the crate is checked as safe |

A reply is always `{"ok": ...}` or `{"error": {"kind", "message"}}`, and the
caller frees the string with `jimm_free`. Header:
`crates/oscar-c/include/jimm_oscar.h`. Data shapes are described in
[PHP.md](PHP.md).

## 8. Charsets

One rule for every incoming string: **valid UTF-8 is UTF-8, otherwise the
legacy charset** (Windows-1251 by default). Messages tagged UTF-16 are decoded
as UTF-16. Outgoing: ASCII as is, everything else UTF-16, which is why the SDK
announces Unicode support to the server. Without it the server would convert
incoming text to cp1251 and lose emoji.

## 9. Deliberately not done

| What | Why |
|---|---|
| chat rooms | need a separate service connection; this is the next stage |
| file transfer and direct connections | need rendezvous and P2P; usually broken on mobile by NAT |
| x-statuses | an ICQ extension, not standardized |
| history storage | the app's job, or the jimm HTTP API |
| push | sent by the jimm server; the SDK is not involved |

## Where things live

```text
crates/oscar-proto/src/
  buf.rs           Reader / Writer: BE/LE numbers, length-prefixed strings
  tlv.rs           TLVs and TLV lists
  flap.rs          FLAP frames
  snac.rs          SNAC header
  charset.rs       text charsets
  status.rs        statuses
  messages/        one file per SNAC family: auth, oservice, locate, icbm, feedbag, bart, icq, user_info;
                   relay: messages between clients over the server (away message, Xtraz)
crates/oscar-client/src/
  client.rs        public API
  config.rs        settings, reconnect policy, credentials
  event.rs         events
  error.rs         errors
  domain/          Uin, Roster, Presence, Message, profiles
  transport.rs     TCP/TLS, reading and writing frames
  login.rs         sign-on (BUCP) and the BOS handshake
  session/         actor, commands, supervisor
crates/oscar-ffi/src/lib.rs   UniFFI wrapper
crates/oscar-c/src/           C ABI for PHP: api.rs (logic), json.rs (shapes), ffi.rs (unsafe)
php/src/                      PHP classes on top of the C ABI
```
