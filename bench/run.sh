#!/usr/bin/env bash
# Compares jimm-oscar-sdk (Go binding over the Rust core) with JOscarLib (Java),
# the library the Jimm bots used before. Everything runs on this machine
# against a throwaway open-oscar-server; nothing touches a production server.
#
#   bench/run.sh                    # all scenarios, results in bench/results/
#   IDLE_COUNTS="1 100" bench/run.sh
#
# Needs: go, cargo, java 17+, curl, and next to this repository
#   ../open-oscar-server  (the server; OOS_SRC to override)
#   ../jimm-walls         (JOscarLib source as the bots used it; JOSCAR_SRC to
#                          give a directory that contains JOscarLib/*.java instead)
#
# Memory and CPU are read from outside each process (ps, or /proc on Linux),
# the same way for both libraries.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
BENCH="$ROOT/bench"
WORK="$ROOT/.oscar-test/bench"
OUT="${OUT:-$BENCH/results}"
OOS_SRC="${OOS_SRC:-$ROOT/../open-oscar-server}"
WALLS_REPO="${WALLS_REPO:-$ROOT/../jimm-walls}"
WALLS_REF="${WALLS_REF:-79cacb5}" # the last Java version of jimm-walls
JAVA_OPTS="${JAVA_OPTS:--Xms16m -Xmx128m}" # as the Java bots ran
IDLE_COUNTS="${IDLE_COUNTS:-1 100 500}"
LOGIN_RUNS="${LOGIN_RUNS:-30}"
SENDERS="${SENDERS:-20}"
PER_SENDER="${PER_SENDER:-20}" # 20 × 20 stays under the server's message rate limits
IDLE_CPU_SECONDS="${IDLE_CPU_SECONDS:-30}"

export BENCH_HOST=127.0.0.1 BENCH_PORT=15290
API=127.0.0.1:18190

RECV_UIN=300000
SEND_FIRST=300001
LOGIN_UIN=300100
IDLE_FIRST=310000

mkdir -p "$WORK" "$OUT"
RAW="$WORK/raw.jsonl"
: >"$RAW"
: >"$WORK/go.log"; : >"$WORK/java.log"; : >"$WORK/senders.out"

# now_ms: wall clock in milliseconds.
now_ms() { perl -MTime::HiRes=time -e 'printf "%d\n", time * 1000'; }

log() { printf '\033[1m==> %s\033[0m\n' "$*" >&2; }

# ---- measuring ---------------------------------------------------------------

# rss_kb PID: resident memory in KiB.
rss_kb() { ps -o rss= -p "$1" | tr -d ' '; }

# cpu_ms PID: user+system CPU time in milliseconds.
cpu_ms() {
  if [[ -r /proc/$1/stat ]]; then
    local tck f
    tck=$(getconf CLK_TCK)
    read -ra f <"/proc/$1/stat"
    echo $(((f[13] + f[14]) * 1000 / tck))
  else
    # macOS: [hh:]mm:ss.cc
    ps -o time= -p "$1" | awk -F'[:.]' '{ if (NF==4) print (($1*60+$2)*60+$3)*1000+$4*10; else print ($1*60+$2)*1000+$3*10 }'
  fi
}

threads() {
  if [[ -r /proc/$1/status ]]; then
    awk '/^Threads:/ {print $2}' "/proc/$1/status"
  else
    echo $(($(ps -M -p "$1" | wc -l) - 1))
  fi
}

# ---- server ------------------------------------------------------------------

start_server() {
  # A clean copy of the committed server. The one change: the limit of 10
  # sign-ons per IP address and then one a minute is lifted, because every
  # benchmark client signs on from 127.0.0.1.
  log "building open-oscar-server $(git -C "$OOS_SRC" rev-parse --short HEAD) from $OOS_SRC"
  rm -rf "$WORK/oos"; mkdir -p "$WORK/oos"
  git -C "$OOS_SRC" archive HEAD | tar -x -C "$WORK/oos"
  local limiter='oscar.NewIPRateLimiter(rate.Every(1*time.Minute), 10)'
  grep -qF "$limiter" "$WORK/oos/cmd/server/factory.go" || { echo "sign-on limiter not found in factory.go" >&2; exit 1; }
  perl -pi -e 's/\Qoscar.NewIPRateLimiter(rate.Every(1*time.Minute), 10)\E/oscar.NewIPRateLimiter(rate.Inf, 1)/' "$WORK/oos/cmd/server/factory.go"
  (cd "$WORK/oos" && go build -o "$WORK/server" ./cmd/server)
  rm -f "$WORK/oscar.sqlite"
  OSCAR_LISTENERS="LOCAL://127.0.0.1:$BENCH_PORT" \
  OSCAR_ADVERTISED_LISTENERS_PLAIN="LOCAL://127.0.0.1:$BENCH_PORT" \
  KERBEROS_LISTENERS="LOCAL://127.0.0.1:11188" \
  TOC_LISTENERS="127.0.0.1:19998" \
  API_LISTENER="$API" \
  WEBAPI_ENABLED=false ICQ_LEGACY_ENABLED=false RELAY_ENABLED=false \
  DB_PATH="$WORK/oscar.sqlite" DISABLE_AUTH=false LOG_LEVEL="${SERVER_LOG_LEVEL:-warn}" \
  ICBM_LEGACY_CHARSET=Windows1251 \
    nohup "$WORK/server" -config /dev/null >"$WORK/server.log" 2>&1 &
  SERVER_PID=$!
  for _ in $(seq 1 100); do
    curl -fsS "http://$API/user" >/dev/null 2>&1 && break
    sleep 0.1
  done
  local max_idle=0 n
  for n in $IDLE_COUNTS; do ((n > max_idle)) && max_idle=$n; done
  log "creating accounts"
  local uins=("$RECV_UIN" "$LOGIN_UIN")
  for ((i = 0; i < SENDERS; i++)); do uins+=($((SEND_FIRST + i))); done
  for ((i = 0; i < max_idle; i++)); do uins+=($((IDLE_FIRST + i))); done
  for u in "${uins[@]}"; do
    curl -fsS -X POST "http://$API/user" -H 'Content-Type: application/json' \
      --data "{\"screen_name\":\"$u\",\"password\":\"pw$u\"}" >/dev/null
  done
}

stop_server() { [[ -n "${SERVER_PID:-}" ]] && kill "$SERVER_PID" 2>/dev/null || true; }
trap stop_server EXIT

# ---- building both sides -----------------------------------------------------

build() {
  log "building the Rust core (release)"
  (cd "$ROOT" && cargo build --release -p oscar-c >&2)
  local ext=so
  [[ "$(uname)" == Darwin ]] && ext=dylib
  export JIMM_OSCAR_LIB="$ROOT/target/release/libjimm_oscar_c.$ext"

  log "building the Go benchmark"
  (cd "$BENCH/go" && CGO_ENABLED=1 go build -trimpath -ldflags='-s -w' -o "$WORK/bench-go" .)

  log "building JOscarLib and the Java benchmark"
  local src="$WORK/joscar-src"
  rm -rf "$src" "$WORK/java"
  mkdir -p "$src" "$WORK/java"
  if [[ -n "${JOSCAR_SRC:-}" ]]; then
    cp -R "$JOSCAR_SRC"/. "$src/"
  else
    git -C "$WALLS_REPO" archive "$WALLS_REF" vendor/JOscarLib/src | tar -x -C "$src" --strip-components=3
  fi
  javac -nowarn -Xlint:none -encoding ISO-8859-1 -d "$WORK/java" $(find "$src" -name '*.java') 2>/dev/null
  (cd "$WORK/java" && jar cf "$WORK/JOscarLib.jar" JOscarLib)
  javac -encoding UTF-8 -cp "$WORK/java" -d "$WORK/java" "$BENCH/java/Bench.java"
}

# cmd_for LIB: sets CMD to the command line of LIB's benchmark program. The
# program is started directly (not through a shell function), so that $! is
# its own process and not a subshell.
cmd_for() {
  if [[ $1 == go ]]; then
    CMD=("$WORK/bench-go")
  else
    # shellcheck disable=SC2206
    CMD=(java $JAVA_OPTS -cp "$WORK/java" Bench)
  fi
}

# ---- scenarios ---------------------------------------------------------------

# run_login LIB: sign-on time inside one process, then the cold start of a
# whole process (start, sign on once, exit).
run_login() {
  local lib=$1
  log "$lib: $LOGIN_RUNS sign-ons"
  cmd_for "$lib"
  "${CMD[@]}" login "$LOGIN_UIN" "$LOGIN_RUNS" 2>>"$WORK/$lib.log" | grep '^{' >>"$RAW"
  local cold=() s e
  for _ in 1 2 3 4 5; do
    s=$(now_ms)
    "${CMD[@]}" login "$LOGIN_UIN" 1 >/dev/null 2>>"$WORK/$lib.log"
    e=$(now_ms)
    cold+=($((e - s)))
  done
  printf '{"scenario":"cold_start","lib":"%s","ms":[%s]}\n' "$lib" "$(IFS=,; echo "${cold[*]}")" >>"$RAW"
}

# run_idle LIB N: N clients online in one process; memory, threads and the
# CPU they use while doing nothing for IDLE_CPU_SECONDS.
run_idle() {
  local lib=$1 n=$2 fifo="$WORK/stdin.$$"
  log "$lib: $n clients online"
  rm -f "$fifo" "$WORK/out"; mkfifo "$fifo"
  cmd_for "$lib"
  "${CMD[@]}" idle "$IDLE_FIRST" "$n" >"$WORK/out" 2>>"$WORK/$lib.log" <"$fifo" &
  local pid=$!
  exec 7>"$fifo"
  until grep -q READY "$WORK/out" 2>/dev/null; do
    kill -0 $pid 2>/dev/null || { echo "$lib idle $n died" >&2; exit 1; }
    sleep 0.2
  done
  if grep -q '"failed":[1-9]' "$WORK/out"; then
    echo "$lib: some of $n clients did not sign on; see $WORK/$lib.log" >&2; exit 1
  fi
  sleep 5 # let start-up garbage settle
  local rss1 thr cpu1 cpu2 peak=0 r
  rss1=$(rss_kb $pid); thr=$(threads $pid); cpu1=$(cpu_ms $pid)
  for ((t = 0; t < IDLE_CPU_SECONDS * 2; t++)); do
    r=$(rss_kb $pid); ((r > peak)) && peak=$r
    sleep 0.5
  done
  cpu2=$(cpu_ms $pid)
  exec 7>&-
  wait $pid || true
  rm -f "$fifo"
  grep '^{' "$WORK/out" >>"$RAW"
  printf '{"scenario":"idle_measured","lib":"%s","clients":%d,"rss_kb":%d,"rss_peak_kb":%d,"threads":%d,"idle_cpu_ms":%d,"idle_seconds":%d}\n' \
    "$lib" "$n" "$rss1" "$peak" "$thr" $((cpu2 - cpu1)) "$IDLE_CPU_SECONDS" >>"$RAW"
}

# run_recv LIB: SENDERS Go clients send PER_SENDER messages each to one
# client of LIB; the receiver's CPU time and memory are measured. The senders
# are the same program for both libraries.
run_recv() {
  local lib=$1 total=$((SENDERS * PER_SENDER))
  log "$lib: receiving $total messages"
  rm -f "$WORK/out"
  cmd_for "$lib"
  "${CMD[@]}" recv "$RECV_UIN" "$total" >"$WORK/out" 2>>"$WORK/$lib.log" &
  local pid=$!
  until grep -q READY "$WORK/out" 2>/dev/null; do
    kill -0 $pid 2>/dev/null || { echo "$lib recv died" >&2; exit 1; }
    sleep 0.1
  done
  local cpu1 peak=0 r last
  cpu1=$(cpu_ms $pid)
  "$WORK/bench-go" send "$SEND_FIRST" "$SENDERS" "$RECV_UIN" "$PER_SENDER" >>"$WORK/senders.out" 2>>"$WORK/go.log" &
  local spid=$!
  last=$cpu1
  while kill -0 $pid 2>/dev/null; do
    r=$(rss_kb $pid 2>/dev/null || echo 0); ((r > peak)) && peak=$r
    last=$(cpu_ms $pid 2>/dev/null || echo "$last")
    sleep 0.2
  done
  wait $spid || true
  grep '^{' "$WORK/out" >>"$RAW"
  printf '{"scenario":"recv_measured","lib":"%s","messages":%d,"cpu_ms":%d,"rss_peak_kb":%d}\n' \
    "$lib" "$total" $((last - cpu1)) "$peak" >>"$RAW"
}

# sizes: what has to be on a server to run each.
run_sizes() {
  local go_bin go_lib jar jre
  go_bin=$(wc -c <"$WORK/bench-go")
  go_lib=$(wc -c <"$JIMM_OSCAR_LIB")
  jar=$(wc -c <"$WORK/JOscarLib.jar")
  jre=$(du -sk "$(java -XshowSettings:properties -version 2>&1 | awk -F'= ' '/java.home/ {print $2}')" | cut -f1)
  printf '{"scenario":"size","go_binary_bytes":%d,"core_library_bytes":%d,"joscarlib_jar_bytes":%d,"java_runtime_kb":%d}\n' \
    "$go_bin" "$go_lib" "$jar" "$jre" >>"$RAW"
}

# ---- main --------------------------------------------------------------------

build
start_server
# JOscarLib loads its packet classes from ./JOscarLib.jar, so the benchmarks run
# where the jar is, as the Java bots did.
cd "$WORK"
run_sizes
for lib in go java; do
  run_login $lib
  for n in $IDLE_COUNTS; do run_idle $lib "$n"; done
  run_recv $lib
done

{
  printf '{"date":"%s","os":"%s","arch":"%s","cpu":"%s","java":"%s","go":"%s","java_opts":"%s","sdk_commit":"%s","joscarlib":"jimm-walls@%s","server":"open-oscar-server@%s"}\n' \
    "$(date -u +%Y-%m-%dT%H:%M:%SZ)" "$(uname -s)" "$(uname -m)" \
    "$(sysctl -n machdep.cpu.brand_string 2>/dev/null || awk -F': ' '/model name/ {print $2; exit}' /proc/cpuinfo)" \
    "$(java -version 2>&1 | head -1 | tr -d '"')" "$(go version | awk '{print $3}')" "$JAVA_OPTS" \
    "$(git -C "$ROOT" rev-parse --short HEAD)" "$WALLS_REF" "$(git -C "$OOS_SRC" rev-parse --short HEAD)"
  cat "$RAW"
} >"$OUT/raw.jsonl"

log "summarising"
(cd "$BENCH/go" && go run ./summarize "$OUT/raw.jsonl" "$OUT")
log "done: $OUT/results.json and $OUT/RESULTS.md"
