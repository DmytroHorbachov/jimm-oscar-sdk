#!/usr/bin/env bash
# Starts a throwaway open-oscar-server for the live tests and creates the test
# accounts. Leaves it running in the background; stop it with `stop`.
#
#   scripts/test-server.sh start [path/to/open-oscar-server]
#   OSCAR_TEST_HOST=127.0.0.1 OSCAR_TEST_PORT=15190 cargo test -p oscar-client --test live
#   scripts/test-server.sh stop
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
WORK="$ROOT/.oscar-test"
SERVER_SRC="${2:-$ROOT/../open-oscar-server}"
PORT=15190
API=127.0.0.1:18080

start() {
  mkdir -p "$WORK"
  echo "building server from $SERVER_SRC"
  (cd "$SERVER_SRC" && go build -o "$WORK/server" ./cmd/server)
  rm -f "$WORK/oscar.sqlite"

  OSCAR_LISTENERS="LOCAL://127.0.0.1:$PORT" \
  OSCAR_ADVERTISED_LISTENERS_PLAIN="LOCAL://127.0.0.1:$PORT" \
  KERBEROS_LISTENERS="LOCAL://127.0.0.1:11088" \
  TOC_LISTENERS="127.0.0.1:19898" \
  API_LISTENER="$API" \
  WEBAPI_ENABLED=false \
  ICQ_LEGACY_ENABLED=false \
  RELAY_ENABLED=false \
  DB_PATH="$WORK/oscar.sqlite" \
  DISABLE_AUTH=false \
  LOG_LEVEL=info \
  ICBM_LEGACY_CHARSET=Windows1251 \
    nohup "$WORK/server" -config /dev/null >"$WORK/server.log" 2>&1 &
  echo $! >"$WORK/server.pid"

  for _ in $(seq 1 50); do
    curl -fsS "http://$API/user" >/dev/null 2>&1 && break
    sleep 0.2
  done

  for uin in 100001 100002 100003; do
    curl -fsS -X POST "http://$API/user" \
      -H 'Content-Type: application/json' \
      --data "{\"screen_name\":\"$uin\",\"password\":\"pw$uin\"}" >/dev/null
  done
  echo "server running on 127.0.0.1:$PORT (log: $WORK/server.log)"
}

stop() {
  if [[ -f "$WORK/server.pid" ]]; then
    kill "$(cat "$WORK/server.pid")" 2>/dev/null || true
    rm -f "$WORK/server.pid"
  fi
}

case "${1:-}" in
  start) stop; start ;;
  stop) stop ;;
  *) echo "usage: $0 start|stop [server-source-dir]" >&2; exit 2 ;;
esac
