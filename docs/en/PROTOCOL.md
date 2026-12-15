# Protocol notes

For whoever changes `oscar-proto`. A general description of OSCAR is in the
[specification](https://devinsmith.net/backups/OSCAR/). This page collects what
the specification does not cover, or where open-oscar-server behaves its own
way. Everything here was checked against the server's source and with live
tests.

## Frames

| Layer | Format |
|---|---|
| FLAP | `0x2A`, channel (u8), seq (u16), length (u16), data |
| SNAC | family (u16), subtype (u16), flags (u16), request_id (u32), body |
| TLV | type (u16), length (u16), value |

All numbers are big-endian. The exception is the ICQ envelope inside `0x15`:
it is little-endian.

**SNAC flag `0x8000`** means that a "u16 length + bytes" block precedes the
body. `snac::decode` skips it by itself. The server sets this flag on the
authorization request (`0x13/0x19`), the reply (`0x13/0x1B`) and "you were
added" (`0x13/0x1C`). Skipping the block a second time while parsing the body
breaks the request text.

**request_id.** The server echoes the request id in its reply. Messages the
server sends on its own have the high bit of the id set.

## Sign-on

1. FLAP channel 1: `00 00 00 01`.
2. `0x17/0x06` asks for a key; the reply `0x17/0x07` carries it.
3. `0x17/0x02` logs in with the hash
   `md5(key + md5(password) + "AOL Instant Messenger (SM)")` and TLV `0x4C`.
4. Reply `0x17/0x03`: TLV `0x05` is the BOS address, `0x06` the cookie, `0x08`
   the error code.
5. A new connection to BOS, channel 1: `00 00 00 01` + TLV `0x06` with the
   cookie.

The BOS handshake, in order:

```text
← 0x01/0x03 HostOnline (list of families)
→ 0x01/0x17 ClientVersions        ← 0x01/0x18
→ 0x01/0x06 RateParamsQuery       ← 0x01/0x07
→ 0x01/0x08 RateParamsSubAdd
→ 0x04/0x02 ICBM AddParameters
→ 0x02/0x04 Locate SetInfo (UTF-8 capability)
→ 0x01/0x1E SetStatus (TLV 0x06)
→ 0x13/0x04 Feedbag Query         ← 0x13/0x06
→ 0x13/0x07 Feedbag Use
→ 0x01/0x02 ClientOnline
→ 0x01/0x0E UserInfoQuery         ← 0x01/0x0F
```

**The last request matters.** The server counts the account as online only
after it has processed ClientOnline. A message sent to the account before that
is stored as offline and converted to cp1251 on delivery: emoji turn into `??`.
The server handles one connection's packets in order, so the reply to
UserInfoQuery means ClientOnline is done. `connect` returns only after that
reply.

**Sign-on limit.** The server accepts at most 10 connections in a row from one
IP, then one per minute. Right after the hello it sends an extra connection
`0x17/0x03` with code `0x1D` and **request id 0** (or a signoff frame with
TLV 8 if the client never used BUCP) and closes it. So during sign-on the SDK
accepts `0x17/0x03` with any id and reads TLV 8 from a signoff frame. The
result is `LoginRefused(RateLimited)`; while reconnecting it is a temporary
error with a 65-second pause.

**One session per account.** The login request carries TLV `0x4A` = `0x03`
("supports multiple sessions but wants one"). A new login then ends the old
session with a signoff frame holding TLV 9 = `0x01` (one byte; the SDK also
reads two) and TLV `0x0B` (a link). Without TLV `0x4A` the server treats the
client as ancient and sends a 4-byte signoff without a length field, which
looks like a network drop: two copies of a bot would kick each other forever.
The SDK recognises that frame too if it is left in the buffer at end of
stream.

**Sign-on timeout.** If the server stays silent (for example, a plain
connection to the TLS port 5193), sign-on stops with `Timeout` after two
connect timeouts plus the request timeout: 40 seconds by default.

**The UTF-8 capability** (`0946134E-4C7F-11D1-8222-444553540000`) is required:
without it the server converts incoming Unicode to a single-byte charset, and
emoji turn into `??`.

## Passwords and accounts

- An ICQ password on the server is 6 to 8 characters.
- A UIN is digits only. The SDK does not handle AIM screen names.

## Messages (ICBM)

- Channel 1: fragments `0x05 0x01` (capabilities) and `0x01 0x01` (text:
  charset u16, subset u16, bytes).
- Charset `0` (ASCII) and `3` (Latin-1) in practice often hold UTF-8 or
  cp1251. The SDK's rule: valid UTF-8 is UTF-8, anything else uses the
  configured charset.
- Charset `2` is UTF-16BE.
- Channel 4 is the old ICQ format (message type, NUL-terminated text).
  Authorization requests and "you were added" from old clients arrive this way.

## Feedbag (contact list)

| Class | What |
|---|---|
| `0x00` | contact |
| `0x01` | group (group `0` is the root and stores the group order) |
| `0x02` / `0x03` | visible / invisible list |
| `0x04` | privacy settings |
| `0x0E` | ignore |
| `0x14` | own avatar (BART) |

| Attribute | What |
|---|---|
| `0xC8` | order: a list of u16 ids |
| `0xCA` | privacy mode |
| `0xCB` | privacy mask |
| `0xD5` | avatar BART id |
| `0x66` | "awaiting authorization" |
| `0x131` | alias |

Changes go out as a batch: `StartCluster`, `Delete`/`Insert`/`Update`,
`EndCluster`. Every operation gets a `0x13/0x0E` reply with a status per item:

| Status | What |
|---|---|
| `0x00` | OK |
| `0x0A` | invalid data |
| `0x0E` | authorization required: the contact is **not added**; retry with `0x66` and send `0x13/0x18` |

## ICQ requests (`0x15`)

TLV `0x01` with a little-endian envelope: length u16, own UIN u32, request
type u16, seq u16, then for meta requests a subtype u16 and the body.

- Strings: length u16 LE **including** the trailing NUL, then the bytes and
  `0x00`.
- A meta reply: subtype, then a status byte: `0x0A` OK, `0x32` not found,
  `0x14` error.
- Search results and profiles arrive as several replies: the last one is marked
  with its own subtype.
- The authorization flag in the settings: `0` means "authorization required".
- Offline messages: request `0x3C`, each message `0x41`, end `0x42`, delete
  `0x3E`.

`0x13/0x05` (query if modified) carries the time of the client's copy and its
item count. open-oscar-server answers "not modified" (`0x13/0x0F`, with its
own time and count) only if its time is strictly before the given one, so
the SDK asks with one second added and then checks that the time and count
in the answer match the cache.

## Avatars (BART)

open-oscar-server accepts avatar uploads and downloads over the main BOS
connection; no separate service is needed. Upload is `0x10/0x02`, download
`0x10/0x04`. After an upload the SDK stores the hash in the feedbag (class
`0x14`, name `"1"`), and the server sends it to contacts.

## Status text, x-status and client

- Status text is a BART id of type `0x0002`, flags `0x04`, whose data is a
  u16-length UTF-8 text and an empty u16-length list; it goes in TLV `0x1D`
  of `0x01/0x1E`. The server keeps up to 251 bytes and passes it to contacts
  in user info TLV `0x1D`.
- An x-status is one of 36 capability UUIDs (Locate `0x02/0x04`, TLV `0x05`);
  the server passes capabilities on in TLV `0x0D`.
- Clients are told apart by capabilities (TLV `0x0D`, short ones in TLV
  `0x19`) and by the fingerprints in direct-connection info (TLV `0x0C`:
  protocol version at bytes 9–10, three u32 at bytes 23, 27 and 31). The SDK
  sends its preset's DC info in `0x01/0x1E` at sign-on.

## Away message and x-status text

- **Away message on the server.** It is set by Locate `0x02/0x04` with TLV
  `0x03` (MIME type) and TLV `0x04` (text). A non-empty text also sets the
  "unavailable" user flag, which AIM clients show as away, so the SDK keeps
  it on the server only while the status is away-like.
- **Reading it from the server.** `0x02/0x15` with flag `0x02` asks for it,
  and the answer is `0x02/0x06`: user info plus TLV `0x04`. The server sends
  the text only if the user is away. If the user is offline, it returns a
  Locate error.
- **Old ICQ clients keep the away message to themselves.** They answer on
  channel 2:
  - The request is `0x04/0x06`. Its rendezvous carries the server-relay
    capability `09461349-…`. TLV `0x2711` holds two little-endian headers
    (27 and 14 bytes, ending with a sequence number), then message type
    `0xE8`–`0xEC` for the status asked about, flags `0x03`, status,
    priority and an empty NUL-terminated text.
  - The answer is a client error `0x04/0x0B` with code `0x0003`. Its data
    repeats that layout with the text.
  - Jimm and Miranda send it in cp1251. The SDK answers in the legacy
    charset when the text fits it, otherwise in UTF-8.
- **X-status title and description (Xtraz).** They travel the same way,
  with message type `0x1A` (plugin).
  - The plugin data names the Xtraz script plugin `3B60B3EF-…` and the
    function "Script Plug-in: Remote Notification Arrive".
  - Then comes XML. A request is `<N>…</N>`. An answer is `<NR><RES>…</RES></NR>`
    with `<title>` and `<desc>`.
  - Every level is escaped again: the title is escaped twice.
- **jimmapp's short form of Xtraz.** The rendezvous capability is the plugin
  GUID itself, and TLV `0x2711` holds only the escaped XML. The answer is a
  new `0x04/0x06` message in the same form. The SDK reads both forms and
  answers in the form it was asked in.
- **Text through the server relay.** Old clients may also send ordinary text
  over channel 2 (message type `0x01`) when they want a delivery receipt.
  The SDK delivers it as a message and answers with the receipt.
- **What the SDK announces.** It sends the server-relay and Xtraz
  (`1A093C6C-…`) capabilities, so these clients know they can ask.
