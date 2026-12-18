# Benchmark results

2026-12-18T12:52:29Z, Darwin arm64, Apple M1 Pro. go1.26.3, openjdk version 17.0.19 2026-04-21, `JAVA_OPTS=-Xms16m -Xmx128m`. SDK 3988041, JOscarLib from jimm-walls@79cacb5.

Lower is better everywhere. "×" is how many times JOscarLib needs more than the SDK.

## Memory with N clients online in one process

| Clients | SDK, MB | JOscarLib, MB | × | SDK threads | JOscarLib threads | SDK CPU idle, ms/min | JOscarLib CPU idle, ms/min |
|---:|---:|---:|---:|---:|---:|---:|---:|
| 1 | 10 | 43.4 | 4.3× | 8 | 25 | 80 | 60 |
| 100 | 22.2 | 88.5 | 4.0× | 107 | 329 | 1160 | 60 |
| 500 | 59.8 | 214.2 | 3.6× | 514 | 1530 | 5400 | 60 |

## Sign-on

| | SDK | JOscarLib | × |
|---|---:|---:|---:|
| sign-on, median ms | 4.9 | 17.1 | 3.5× |
| sign-on, p95 ms | 7.7 | 23.2 | 3.0× |
| process start → online → exit, median ms | 23 | 158 | 6.9× |

## Receiving messages (1000 sent; the server's rate limits let 460 through)

| | SDK | JOscarLib | × |
|---|---:|---:|---:|
| received | 460 | 460 | |
| CPU time, ms | 160 | 220 | 1.4× |
| peak memory, MB | 11 | 49.7 | 4.5× |

## What a server needs

| | SDK | JOscarLib |
|---|---:|---:|
| MB on disk | 3.5 (program + core library) | 304.9 (Java runtime + jar) |

How it was measured: [README.md](../README.md).
