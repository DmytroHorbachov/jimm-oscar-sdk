# Developer guide

This page covers every client scenario: what to call, what comes back and
which errors can happen. Examples are in Rust; Kotlin and Swift use the same
names in camelCase (`send_message` → `sendMessage`), and a UIN is just a
number.

- [1. The main idea](#1-the-main-idea)
- [2. Connecting](#2-connecting)
- [3. Events](#3-events)
- [4. Status](#4-status)
- [5. Messages](#5-messages)
- [6. Contact list](#6-contact-list)
- [7. Authorization](#7-authorization)
- [8. Privacy and ignore](#8-privacy-and-ignore)
- [9. Search and profiles](#9-search-and-profiles)
- [10. Own profile and password](#10-own-profile-and-password)
- [11. Avatars](#11-avatars)
- [12. Connection drops](#12-connection-drops)
- [13. Errors](#13-errors)
- [14. Kotlin and Swift](#14-kotlin-and-swift)
- [15. FAQ](#15-faq)

## 1. The main idea

The client has two parts:

| What | For |
|---|---|
| `Client` | **commands**: send, add, remove. Each command is an `async` method that waits for the server's answer and returns a `Result`. |
| `Events` | **events**: everything that happens on its own (a message arrived, a contact came online, the connection dropped). |

`Client` can be copied (`clone()`) and handed to different parts of the app:
all copies share one connection. There are no locks: inside, one task owns the
socket and the contact list, and the `Client` copies send it commands.

```text
 UI / ViewModel ──commands──▶ Client ──▶ [session] ◀──▶ OSCAR server
       ▲                                    │
       └──────────── Events ◀───────────────┘
```

The rule: **a command returned `Ok` — the server confirmed the change**. The
SDK's contact list changes only after confirmation, so it always matches the
server.

## 2. Connecting

```rust
use oscar_client::{Client, Config, Credentials, Status};
use std::time::Duration;

let config = Config::new("jimm.online", 5190)
    .with_initial_status(Status::Online)
    .with_request_timeout(Duration::from_secs(20));

let credentials = Credentials::new("100001".parse()?, "secret");
let (client, mut events) = Client::connect(config, credentials).await?;
```

`connect` completes once the client is fully signed on: the contact list is
loaded, the status is set and offline messages are requested. With a wrong
password it returns `Error::LoginRefused`.

`Config` settings:

| Method | Default | What it does |
|---|---|---|
| `with_tls(true)` | off | TLS (needs the `tls` feature) |
| `with_initial_status(s)` | `Online` | status right after sign-on |
| `with_client(ClientIdentity)` | "jimm-oscar-sdk 0.7.4" | client name and version the server sees |
| `with_legacy_charset(c)` | `Windows1251` | charset of old clients (Jimm on J2ME, QIP 2005) |
| `with_request_timeout(d)` | 20 s | how long to wait for a command's answer |
| `with_keepalive_interval(d)` | 60 s | how often to send a ping |
| `with_offline_messages(bool)` | on | fetch offline messages after sign-on |
| `with_reconnect(ReconnectPolicy)` | on, 1 s → 1 min | reconnecting, see [section 12](#12-connection-drops) |
| `with_password_change_without_tls(bool)` | off | allow `change_password` without TLS |
| `with_profile(ClientProfile)` | Jimm | which client to present as, see [section 4](#4-status) |
| `with_status_text(text)` | empty | status text right after sign-on |
| `with_x_status(Option<XStatus>)` | none | extended status (mood) right after sign-on |
| `with_x_status_text(title, description)` | empty | x-status title and description, see [section 4](#4-status) |
| `with_away_message(text)` | empty | away message, see [section 4](#4-status) |
| `with_roster_cache(&[u8])` | none | contact list from an earlier run, see [section 6](#6-contact-list) |

The password in `Credentials` never reaches logs: `Debug` prints `<redacted>`.

**Use TLS outside a test setup.** Without it the password itself is not sent,
but someone who records the traffic can recover a 6–8 character password from
the login exchange offline, and can take over the session with the cookie that
travels in the open. Messages are not encrypted either.

Port and TLS are set separately: `Config::new(host, 5190)` connects in the
clear, `Config::new(host, 5193).with_tls(true)` over TLS (5193 is where an
open-oscar-server behind nginx usually takes TLS). After the password check
the server names the address of the messaging server (BOS), and the SDK goes
there with the same `tls` setting. A server reached over TLS names its TLS
address (`OSCAR_ADVERTISED_LISTENERS_SSL`), so the whole session stays
encrypted; if that address points at a plain port, sign-on fails after the
password check.

Signing off:

```rust
client.disconnect().await?;   // Event::Disconnected { reason: Requested } follows
```

## 3. Events

```rust
use oscar_client::Event;

while let Some(event) = events.recv().await {
    match event {
        Event::Connected { uin, status } => {}
        Event::RosterLoaded(roster) => show_roster(&roster),
        Event::RosterChanged(roster) => show_roster(&roster),
        Event::PresenceChanged { uin, presence } => update_dot(uin, &presence),
        Event::MessageReceived(msg) => show_message(&msg),
        Event::MessageAcked { to, id } => mark_delivered(to, id),
        Event::StatusRequested { uin, what } => note_reader(uin, what),
        Event::CustomReceived { from, capability, payload, id } => on_custom(from, &payload),
        Event::Typing { uin, state } => show_typing(uin, state),
        Event::AuthorizationRequested { uin, reason } => ask_user(uin, &reason),
        Event::AuthorizationReplied { uin, granted, reason } => {}
        Event::AddedBy { uin } => {}
        Event::Warned { level } => {}
        Event::RateLimited => slow_down(),
        Event::Reconnecting { attempt, delay } => show_banner(),
        Event::Disconnected { reason } => {}
        _ => {}  // the enum may grow
    }
}
```

| Event | When it arrives |
|---|---|
| `Connected` | after sign-on and after every reconnect |
| `RosterLoaded` | right after sign-on: the whole contact list |
| `RosterChanged` | the list changed: your own command or a change from another device |
| `PresenceChanged` | a contact signed on, signed off, changed status or avatar |
| `MessageReceived` | a new message; `msg.offline == true` means it arrived while you were offline |
| `MessageAcked` | the server accepted your message |
| `StatusRequested` | another client read your away message or x-status text (`what`); the SDK has answered it |
| `CustomReceived` | another client sent its own data with `send_custom` (see [Your own data](#your-own-data)) |
| `Typing` | the other side is typing, paused or cleared the text |
| `AuthorizationRequested` | someone wants to add you |
| `AuthorizationReplied` | the answer to your request |
| `AddedBy` | someone added you to their list without asking |
| `RateLimited` | you send too often, the server starts throttling |
| `Reconnecting` | the SDK is reconnecting; the next attempt is in `delay` |
| `EventsDropped` | events were not read in time: at most `EVENT_QUEUE_LIMIT` (10 000) wait, the oldest `count` were dropped; reload the roster |
| `Disconnected` | the connection is gone; the cause is in `reason` |

Do not do long work in the event loop: while it is stuck, events pile up in
the queue. Move long calls into `tokio::spawn`.

## 4. Status

```rust
client.set_status(Status::Away).await?;
client.set_status(Status::Invisible).await?;
client.set_idle(Duration::from_secs(300)).await?;   // "idle for 5 minutes"
client.set_idle(Duration::ZERO).await?;             // active again
```

Statuses: `Online`, `Away`, `NotAvailable`, `Occupied`, `DoNotDisturb`,
`FreeForChat`, `Invisible`, and the five from ICQ 6 and QIP: `Lunch`, `Evil`,
`Depression`, `AtHome`, `AtWork`. Clients older than those see lunch as away
and the other four as online. The last chosen status survives a reconnect.

A contact's status:

```rust
use oscar_client::Presence;

match contact.presence {
    Presence::Offline => "offline",
    Presence::Online(info) => match info.status { /* ... */ },
}
```

`OnlineInfo` also has `idle` (how long inactive), `online_since`, `avatar`
and what is described below.

### Status text and x-status

```rust
use oscar_client::XStatus;

client.set_status_text("at the sea 🌊").await?;         // "" clears it
client.set_x_status(XStatus::new(10)).await?;            // "Listening to music"; None clears it
```

The text is up to 251 bytes of UTF-8 (`MAX_STATUS_TEXT_BYTES`); longer gives
`InvalidArgument`. The x-status is one of 36 mood icons, as in Jimm, QIP and
Miranda: `XStatus::new(id)` for ids 0 to 35, `XStatus::all()` for the list,
`label()` for the English name. Both survive reconnects.

For a contact: `info.status_text: Option<String>` and
`info.x_status: Option<XStatus>`.

### X-status title and description

QIP, Miranda and ICQ 5 show a title and a description under the mood icon.
They are not part of presence: a client asks for them when the user opens
the contact, and the other client answers.

```rust
client.set_x_status_text("Listening", "Kino, «Gruppa krovi»").await?;
let text = client.fetch_x_status_text(uin).await?;   // Option<XStatusText>
```

The SDK answers such questions by itself while an x-status is set. Without a
title and description it answers with the mood's name. The title is up to 128
bytes (`MAX_X_STATUS_TITLE_BYTES`), the description up to 1024
(`MAX_X_STATUS_DESCRIPTION_BYTES`). `fetch_x_status_text` returns `None` if
the contact has no text, is offline, or its client did not answer within 5
seconds. Many clients never answer.

### Away message

The text others get when they ask while you are away:

```rust
client.set_away_message("Back at five").await?;   // "" clears it
client.set_status(Status::Away).await?;
let theirs = client.fetch_away_message(uin).await?;   // Option<String>
```

It is given only in Away, N/A, Occupied and DND. In Online, Free for chat
and Invisible the server holds no message, because one would mark you as
away for AIM clients. It is up to 1024 bytes (`MAX_AWAY_MESSAGE_BYTES`).

`fetch_away_message` asks the server first. Old ICQ clients (QIP, Miranda,
Jimm, &RQ) keep the message to themselves. If the contact is away in such a
client, the SDK asks that client and waits up to 5 seconds. The SDK answers
the same questions from them by itself.

`Event::StatusRequested { uin, what }` tells you who read your away message
or x-status text. Jimm calls this the "magic eye".

### The contact's client

`info.client: Option<ClientInfo>` tells which client the contact uses: `name`
(`QIP`, `Miranda`, `Jimm`, `ICQ 6`, `Kopete`, …) and `version` when the client
tells it. It is guessed from capabilities and the "fingerprints" in the
direct-connection info, by the rules of Jimm. Official clients often say too
little; then it is `None`. The raw capabilities are in `info.capabilities`.

### Which client to present as

```rust
use oscar_client::KnownClient;

let config = Config::new("jimm.online", 5190)
    .with_profile(KnownClient::Qip2005.profile());
```

By default the SDK presents itself as Jimm. `KnownClient` presets: Jimm,
Miranda, QIP 2005, QIP Infium, QIP PDA (Symbian and Windows), ICQ 5.1, ICQ 6,
&RQ, R&Q, Kopete, Mac ICQ, StICQ, VmICQ, mChat; `KnownClient::ALL` lists them,
`key()` gives a short name (`qip_2005`) for settings. A custom one is
`ClientProfile { capabilities, dc_info }`.

## 5. Messages

```rust
let bob: Uin = "100002".parse()?;
let id = client.send_message(bob, "Привет 👋").await?;
```

- `Ok(id)` means the server accepted the message. If the recipient is offline,
  the server stores it as an offline message.
- `id` is the message's OSCAR cookie, a `u64` the SDK picks at random. The
  recipient sees the same number as `msg.id`, and `MessageAcked` carries it.
  The SDK gives it no meaning: use it to build your own features on top, such
  as read receipts, edits or deletes. In the C library and the wrappers it is
  a string of 16 hex digits, because PHP, Dart and JavaScript lose digits of
  large JSON numbers.
- The text goes out in the best encoding: ASCII as is, everything else as
  UTF-16, so Cyrillic and emoji arrive intact.
- The SDK does not send text longer than `MAX_MESSAGE_BYTES` (8000 bytes as
  encoded on the wire: ~8000 Latin letters or ~4000 Cyrillic characters) and
  returns `Error::InvalidArgument`. Old clients may not show even less, so
  split long text yourself.

Incoming:

```rust
Event::MessageReceived(msg) => {
    msg.from;      // Uin
    msg.text;      // String, already decoded
    msg.kind;      // Text | AutoReply | Url
    msg.sent_at;   // Some(time) for offline messages
    msg.offline;   // true if the message waited on the server
    msg.id;        // Some(cookie) as the sender chose it; None from the ICQ offline store
}
```

No need to deal with encodings: the SDK understands UTF-16, UTF-8 and cp1251
from old clients.

"Typing…":

```rust
use oscar_client::TypingState;
client.set_typing(bob, TypingState::Typing).await?;
client.set_typing(bob, TypingState::Stopped).await?;
```

### Your own data

Calls, read receipts and other features of your own app travel between
clients as your own data. The SDK carries the bytes and gives them no meaning:
what is inside is up to the app.

```rust
const CALLS: [u8; 16] = *b"JimmVoiceCalls01"; // your app's 16-byte tag
let id = client.send_custom(bob, CALLS, signal_json).await?;

// on the other side
Event::CustomReceived { from, capability, payload, id } if capability == CALLS => {
    handle_call_signal(from, &payload);
}
```

- On the wire it is a channel 2 (rendezvous) message with your capability and
  the payload in TLV `0x2711`: the form jimmapp uses for calls and read
  receipts, byte for byte. Clients that do not know the capability ignore it.
- `Ok(id)` means the server accepted it. The server does not store these: if
  the recipient is offline, `send_custom` fails with `Error::Server`.
- At most `MAX_CUSTOM_BYTES` (8000) bytes, and the SDK does not split. Larger
  data the app splits itself, as jimmapp does with call signals.
- The server relay and Xtraz capabilities belong to the SDK and are refused.
- Announce the capabilities your client understands, so others know whom
  to offer the feature: in Rust push them to `config.profile.capabilities`
  before connecting; in the C library and the wrappers pass the
  `capabilities` connect option (at most `MAX_OWN_CAPABILITIES`, 16). Others
  see them in the contact's presence (`OnlineInfo::capabilities`, in JSON
  `presence.capabilities` as hex). They stay when the status or mood changes.
- Start a capability with your app's name (`Jimm…`, `MyApp…`): two apps with
  the same one would take each other's data for their own.
- A read receipt is then your own data that names a message by its `msg.id`.

In the C library and the wrappers the capability is 32 hex digits and the
payload is base64 in JSON; the wrappers take and return bytes.

## 6. Contact list

```rust
let roster = client.roster().await?;   // a snapshot, no request to the server

for group in roster.groups() {
    println!("{} ({})", group.name, group.id);
    for uin in &group.contacts {
        let c = roster.contact(*uin).unwrap();
        println!("  {} {:?}", c.display_name(), c.presence);
    }
}
```

| Action | Call | Errors |
|---|---|---|
| create a group | `add_group("Work") -> u16` | `AlreadyExists` |
| rename a group | `rename_group(id, "New")` | `NotFound` |
| delete a group | `remove_group(id)` | `NotFound`; `InvalidArgument` if the group has contacts |
| add a contact | `add_contact(uin, group_id, Some("Bob"), "Please add me")` | `AlreadyExists`, `NotFound` (no such group) |
| remove a contact | `remove_contact(uin)` | `NotFound` |
| alias | `rename_contact(uin, Some("Bob"))`; `None` clears it | `NotFound` |
| move | `move_contact(uin, group_id)` | `NotFound` |

`add_contact` handles authorization by itself:

```rust
use oscar_client::AddContactOutcome;

match client.add_contact(bob, group, None, "Hi, please add me").await? {
    AddContactOutcome::Added => {}
    AddContactOutcome::AuthorizationRequested => {
        // the contact is in the list marked "awaiting authorization",
        // and the request with the text has been sent
    }
}
```

Such a contact has `awaiting_authorization == true` until they answer.

### Contact list cache

To skip downloading the whole list at every sign-on (noticeable traffic on
mobile), save it and give it back on the next run:

```rust
// after Event::RosterLoaded, or at any time
let cache: Vec<u8> = client.roster().await?.to_cache();
// ... save it to a file, one per account ...

let config = Config::new("jimm.online", 5190).with_roster_cache(&cache);
```

At sign-on the SDK asks the server whether the list changed since the cache.
If not, it uses the cache; if so, it downloads the list. A damaged cache is
ignored. On reconnect the SDK checks its current list the same way by itself.

### People who are not contacts

To see whether someone outside the contact list is online, for example the
person in an open chat:

```rust
client.watch_presence(&[uin]).await?;
```

`PresenceChanged` comes at once if they are online, then on every change. The
contact list stays as it is. The server forgets the request when the
connection ends, so repeat it on `Event::Connected` after a reconnect. Users
who require authorization (new accounts do) and have not granted it stay hidden.

## 7. Authorization

```rust
// someone asks you to add them
Event::AuthorizationRequested { uin, reason } => {
    client.respond_authorization(uin, true, "Welcome").await?;
    // or false and a reason for refusing
}

// the answer to your request
Event::AuthorizationReplied { uin, granted, reason } => {}
```

Other calls:

| Call | What it does |
|---|---|
| `request_authorization(uin, "text")` | ask again |
| `pre_authorize(uin)` | allow in advance, before they ask |
| `remove_self_from(uin)` | remove yourself from someone else's list |
| `set_auth_required(true, web_aware)` | require authorization for others to add you |

## 8. Privacy and ignore

```rust
use oscar_client::{ListKind, PrivacyMode};

client.ignore(spammer).await?;            // their messages no longer arrive
client.unignore(spammer).await?;

client.add_to_list(ListKind::Visible, friend).await?;
client.add_to_list(ListKind::Invisible, boss).await?;
client.remove_from_list(ListKind::Invisible, boss).await?;

client.set_privacy_mode(PrivacyMode::BlockInvisibleList).await?;
```

| Mode | Who sees you |
|---|---|
| `AllowAll` | everyone |
| `BlockAll` | nobody |
| `AllowVisibleList` | only the visible list |
| `BlockInvisibleList` | everyone except the invisible list |
| `AllowContactList` | only contacts |

Current state: `roster.list(ListKind::Ignore)` and `roster.privacy_mode()`.

## 9. Search and profiles

```rust
use oscar_client::SearchQuery;

let hits = client.search(SearchQuery::Uin(uin)).await?;
let hits = client.search(SearchQuery::Email("bob@mail.ru".into())).await?;
let hits = client.search(SearchQuery::Name {
    first_name: "Bob".into(),
    last_name: String::new(),
    nickname: String::new(),
}).await?;
```

Several criteria at once, as jimmapp searches (White Pages): every set field
must match, empty ones are left out.

```rust
use oscar_client::WhitePagesQuery;

let hits = client.search(SearchQuery::WhitePages(WhitePagesQuery {
    first_name: "Bob".into(),
    city: "Kyiv".into(),
    online_only: true,
    ..WhitePagesQuery::default()
})).await?;
// everyone: no criteria but `everyone: true`
```

Fields: `uin`, `nickname`, `first_name`, `last_name`, `email`, `city`,
`keyword` (this server matches it against users' interests), `online_only`
(not a criterion alone) and `everyone`. A query with nothing set is
`Error::InvalidArgument`. In the C library and the wrappers it is
`search_white_pages` / `SearchWhitePages` / `searchWhitePages`.

An empty result is `Ok(vec![])`, not an error. Search by e-mail finds only
users who allowed showing it (`publish_email: true` in their profile). The
age in a hit is counted by the server from the birth date.
`SearchHit` has the nickname, names, e-mail, gender, age, whether the user is
online and whether authorization is needed.

Profiles:

```rust
let short = client.short_info(uin).await?;     // nickname, name, e-mail
let full = client.full_profile(uin).await?;    // everything at once
full.basic.city; full.more.age; full.work.company; full.notes;
```

## 10. Own profile and password

```rust
use oscar_client::BasicInfo;

let mut basic = client.full_profile(client.uin()).await?.basic;
basic.nickname = "Alice".into();
basic.city = "Kyiv".into();
client.update_basic_info(basic).await?;

client.update_more_info(more).await?;    // age, gender, birthday, homepage
client.update_work_info(work).await?;    // company, position
client.update_notes("I write Rust").await?;
```

Read the profile first and then change fields: an update overwrites the whole
section.

Password:

```rust
client.change_password("newpass").await?;
```

The ICQ server accepts passwords of 6 to 8 ASCII characters. The new password
is used for reconnecting right away.

The new password is sent in clear text, so without TLS `change_password` fails
with `InvalidArgument` unless `with_password_change_without_tls(true)` allows
it. If no reply comes (for example `Timeout`), the server may have changed the
password anyway: the SDK keeps both, and if the old one is refused on a
reconnect, it signs on with the new one.

## 11. Avatars

```rust
let png = std::fs::read("me.png")?;
let id = client.set_avatar(png).await?;          // JPEG, GIF or PNG, up to 64 KB
client.clear_avatar().await?;                    // remove it

// someone else's avatar
if let Presence::Online(info) = &contact.presence {
    if let Some(avatar) = &info.avatar {
        let bytes = client.fetch_avatar(contact.uin, avatar).await?;
        // cache by avatar.hash_hex()
    }
}
```

A contact's avatar change arrives as `PresenceChanged` with the new `avatar`.

## 12. Connection drops

By default the SDK reconnects by itself: after 1 s, 2 s, 4 s and so on up to
1 minute, with no limit on attempts.

```text
Disconnected{Network} → Reconnecting{1, 1s} → Reconnecting{2, 2s} → Connected → RosterLoaded
```

After reconnecting the SDK checks the contact list (downloading it only if it
changed), restores the status, status text, mood and away message, and fetches offline
messages. While there is no connection, including during a
sign-on attempt, commands return `Error::NotConnected` right away: show the
user "no connection" and retry later. If the server answers that there were
too many logins from this IP, the next attempt waits at least 65 seconds.

`Disconnected` arrives on every drop. The `reason` tells whether a reconnect
follows:

| `reason` | What happened | What to do |
|---|---|---|
| `Network(_)`, `ServerClosed` | network or server | nothing, `Reconnecting` follows |
| `Requested` | you called `disconnect()` | nothing |
| `SignedOnElsewhere` | signed on from another device | tell the user |
| `LoginRefused` | the password was changed on another device | ask for the password |
| `GaveUp` | out of attempts | offer "reconnect" |

Custom settings:

```rust
use oscar_client::ReconnectPolicy;

let policy = ReconnectPolicy {
    max_attempts: Some(10),
    ..ReconnectPolicy::default()
};
let config = Config::new(host, port).with_reconnect(policy);
// no reconnecting:
let config = Config::new(host, port).with_reconnect(ReconnectPolicy::disabled());
```

On phones, call `disconnect()` when the app goes to the background and
`connect()` again when it returns. Push notifications about messages come from
the jimm server, not from the SDK.

### Traffic

`client.traffic()` gives the bytes sent and received since `connect`, over
every connection: the login server, the main connection and each reconnect.
TLS is counted as it goes over the network; TCP/IP headers are not. The SDK
only counts: storing totals between runs and showing them is the app's job.
For one session, keep the value read at sign-on and subtract it.

```rust
let t = client.traffic();
println!("sent {} B, received {} B", t.bytes_sent, t.bytes_received);
```

Wrappers: Go `Traffic()`, Dart `traffic()` (a record `bytesSent`,
`bytesReceived`), Java `traffic()`, PHP `traffic()`, C `traffic`.

## 13. Errors

Every method returns `oscar_client::Result<T>`.

| Error | Meaning | What to show |
|---|---|---|
| `LoginRefused(code)` | wrong UIN or password, or the account is blocked | "Wrong password" |
| `NotFound(what)` | no such contact or group | refresh the list |
| `AlreadyExists(what)` | already there | nothing |
| `InvalidArgument(msg)` | invalid data (empty group name and so on) | a hint |
| `Rejected`, `Server{..}`, `FeedbagRejected(_)` | the server refused | "Failed" |
| `Timeout` | the server did not answer in time | "Try again" |
| `NotConnected` | reconnecting | "No connection" |
| `Closed` | the client is closed | — |
| `Io`, `Protocol`, `Tls` | network or corrupted data | "Network error" |

## 14. Kotlin and Swift

It is the same library; UniFFI generates the wrapper. Building is described in
[BINDINGS.md](BINDINGS.md).

Kotlin:

```kotlin
import uniffi.jimm_oscar.*

class Listener(private val scope: CoroutineScope) : EventListener {
    override fun onEvent(event: SdkEvent) {
        scope.launch(Dispatchers.Main) {
            when (event) {
                is SdkEvent.MessageReceived -> chat.add(event.message)
                is SdkEvent.PresenceChanged -> roster.update(event.uin, event.presence)
                is SdkEvent.Disconnected -> showOffline(event.reason)
                else -> {}
            }
        }
    }
}

val client = JimmClient.connect(
    ConnectOptions(host = "jimm.online", port = 5190u, uin = 100001u, password = "secret"),
    Listener(viewModelScope),
)
try {
    client.sendMessage(100002u, "Привет")
} catch (e: SdkException.NotConnected) {
    showOffline()
}
```

Swift:

```swift
import jimm_oscar   // module name from jimm_oscarFFI.modulemap

final class Listener: EventListener {
    func onEvent(event: SdkEvent) {
        Task { @MainActor in
            if case let .messageReceived(message) = event {
                chat.append(message)
            }
        }
    }
}

let client = try await JimmClient.connect(
    options: ConnectOptions(host: "jimm.online", port: 5190, uin: 100001, password: "secret"),
    listener: Listener()
)
try await client.sendMessage(to: 100002, text: "Привет")
```

Differences from the Rust API:

- a UIN is a plain number (`UInt32`), not the `Uin` type;
- `onEvent` is called on a background thread, so update the UI through the
  main thread;
- search is split into four methods: `searchByUin`, `searchByEmail`,
  `searchByName` and `searchWhitePages(WhitePagesQuery(...))`;
- `profile(uin)` returns a flat record with every profile field; your own
  profile is changed with `updateBasicProfile(BasicProfile)` (nickname, names,
  e-mail, city and the other basic fields) and `updateNotes(text)`, the "more"
  and "work" sections are not exposed here;
- ignoring is `addToList(PrivacyList.IGNORE, uin)`;
- the client profile, status text, x-status and list cache are set in
  `ConnectOptions` (`clientProfile = "qip_2005"`, `statusText`, `xStatus` as
  an id 0–35, `xStatusTitle`, `xStatusDescription`, `awayMessage`,
  `rosterCache`); the cache comes from `client.rosterCache()`, the
  preset and x-status lists from `clientProfiles()` and `xStatuses()`;
- `fetchXStatusText(uin)` returns an `XStatusText` record (`title`,
  `description`) or null, `fetchAwayMessage(uin)` a string or null;
  `SdkEvent.StatusRequested` has `uin` and `what` (`AWAY_MESSAGE`,
  `X_STATUS`);
- a contact's `PresenceInfo` has `statusText`, `xStatus` (`id`, `label`) and
  `client` (`name`, `version`).

## 15. FAQ

**Do I need to store the contact list in my own database?**
No, it is stored on the server. You can cache it for a fast first screen, but
after `RosterLoaded` what arrived is the truth.

**Why did `add_contact` return `AuthorizationRequested` when the contact is in the list?**
That is expected: the contact was added marked "awaiting authorization", and a
request was sent to them.

**Can one UIN sign on from two devices?**
The server keeps only the latest connection. The first one gets
`Disconnected { reason: SignedOnElsewhere }`.

**Does the SDK work with other OSCAR servers?**
Yes, with any server running open-oscar-server. jimm features (push, history)
go through the jimm HTTP API and are not part of this SDK.
