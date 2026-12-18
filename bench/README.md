# Benchmarks

jimm-oscar-sdk (the Go binding over the Rust core) against
[JOscarLib](https://sourceforge.net/projects/joscarlib/) (Java), the library the
Jimm bots ran on before they moved to the SDK. Latest results:
[results/RESULTS.md](results/RESULTS.md), and the same numbers for the website in
[results/results.json](results/results.json).

## Running

```sh
bench/run.sh
```

Everything runs on one machine against a throwaway open-oscar-server on
127.0.0.1; no production server is involved. Needs `go`, `cargo`, Java 17+,
`curl`, `perl`, and two repositories next to this one:

- `../open-oscar-server`, the server (`OOS_SRC` to point elsewhere);
- `../jimm-walls`, whose commit `79cacb5` holds JOscarLib exactly as the bots ran
  it (`JOSCAR_SRC` to give a directory with `JOscarLib/*.java` instead).

Settings (environment variables):

| Variable | Default | |
|---|---|---|
| `IDLE_COUNTS` | `1 100 500` | how many clients one process keeps online |
| `LOGIN_RUNS` | `30` | sign-ons in a row for the sign-on time |
| `SENDERS`, `PER_SENDER` | `20`, `20` | messages for the receive test: senders × messages each |
| `IDLE_CPU_SECONDS` | `30` | how long idle CPU is measured |
| `JAVA_OPTS` | `-Xms16m -Xmx128m` | JVM settings; the bots' own |

## What is measured

Both libraries run the same scenarios: `go/main.go` for the SDK,
`java/Bench.java` for JOscarLib. Memory and CPU are read from outside the
process (`ps`, or `/proc` on Linux), the same way for both.

- **Memory with N clients.** One process signs N accounts on, 20 at a time,
  waits 5 s, then resident memory (RSS) and the number of threads are read.
  CPU is then measured while the clients stay online doing nothing, and is
  given per minute.
- **Sign-on.** One account signs on and off `LOGIN_RUNS` times in one process;
  the time is from the start of the call until the library reports the client
  online. The first sign-on warms the process up and is left out. "Process
  start → online → exit" is a whole process that signs on once: what a bot
  pays at every restart.
- **Receiving messages.** `SENDERS` clients (always the SDK, so the load is the
  same) send `PER_SENDER` messages each to one client of the library under
  test. The receiver's CPU time and peak memory are measured.
- **What a server needs.** SDK: the program and the core library. JOscarLib:
  the jar and the Java runtime it needs.

## Fairness

- JOscarLib is used the way the bots used it (see `OscarTransport` in
  jimm-walls): one `OscarConnection` per account, sign-on detected through
  `isLogged()`. It loads its packet classes from `./JOscarLib.jar`, so the
  benchmark runs in the directory that holds the jar, as the bots did.
- The SDK does more at sign-on than JOscarLib: it loads the contact list and
  the profile settings. Offline messages and reconnecting are turned off in
  the benchmark; JOscarLib has neither.
- The server is a clean copy of the committed open-oscar-server with one
  change: its limit of 10 sign-ons per IP address and then one a minute is
  lifted, because every benchmark client signs on from 127.0.0.1. The limit
  applies to both libraries alike; it is lifted only so the scenarios can run.
- Message sending is not raced: the server's rate limits allow a few hundred
  messages per client and then slow everybody down the same way, so a
  "messages per second" number would measure the server, not the library.
- Numbers depend on the machine; the results file names it. Compare the two
  columns of one run, not runs on different machines.
