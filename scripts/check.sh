#!/usr/bin/env bash
# Runs the project's checks and prints a summary.
#
#   scripts/check.sh quick   # no server: fmt, clippy, tests, docs, PHP lint, consistency
#   scripts/check.sh live    # local open-oscar-server: Rust, PHP, Go, Java and Dart live tests
#   scripts/check.sh full    # quick + live
#   scripts/check.sh smoke   # read-only check on a real server; needs JIMM_* variables
#
# OSCAR_SERVER_SRC points to the open-oscar-server sources (default:
# ../open-oscar-server).
#
# Every step runs even if an earlier one fails; the exit code is non-zero if
# any step failed. Logs of failed steps are printed in full.
set -uo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"

LOG_DIR="$(mktemp -d "${TMPDIR:-/tmp}/jimm-check.XXXXXX")"
PASSED=()
FAILED=()
SKIPPED=()

step() {
  local name="$1"
  shift
  local log="$LOG_DIR/$(printf '%s' "$name" | tr -c 'a-zA-Z0-9' '_').log"
  printf '%-48s' "$name"
  if "$@" >"$log" 2>&1; then
    echo "ok"
    PASSED+=("$name")
  else
    echo "FAILED"
    FAILED+=("$name")
    sed 's/^/    /' "$log" | tail -60
  fi
}

skip() {
  printf '%-48s%s\n' "$1" "skipped ($2)"
  SKIPPED+=("$1: $2")
}

# ---- quick ---------------------------------------------------------------

header_matches_php() {
  local pattern='(const )?(char|void) \*?jimm_[a-z_]+\([^)]*\);'
  diff <(grep -oE "$pattern" crates/oscar-c/include/jimm_oscar.h | sort) \
       <(grep -oE "$pattern" php/src/Native.php | sort)
}

docs_have_both_languages() {
  diff <(ls docs/ru) <(ls docs/en)
}

php_lint() {
  local f rc=0
  while IFS= read -r f; do
    php -l "$f" >/dev/null || { echo "syntax error: $f"; rc=1; }
  done < <(git ls-files '*.php')
  return $rc
}

php_strict_types() {
  local f rc=0
  while IFS= read -r f; do
    grep -q 'declare(strict_types=1);' "$f" || { echo "missing strict_types: $f"; rc=1; }
  done < <(git ls-files 'php/*.php')
  return $rc
}

git_hygiene() {
  local bad
  bad="$(git ls-files | grep -E '(^|/)target/|(^|/)\.env$|\.sqlite$|(^|/)\.oscar-test/|(^|/)out/|(^|/)bindings/' || true)"
  if [[ -n "$bad" ]]; then
    echo "tracked files that must not be in git:"
    echo "$bad"
    return 1
  fi
}

no_live_credentials_in_tree() {
  # Test accounts (pw1000xx) are fine; real JIMM_* values must come from the environment.
  ! git grep -nE 'JIMM_(UIN|PASSWORD)=[^ .$"`]' -- . ':!scripts/check.sh'
}

versions_match() {
  # Every package manifest carries the version of Cargo.toml.
  local v bad=0 f found
  v="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)"
  for f in dart/pubspec.yaml flutter/pubspec.yaml java/pom.xml \
           flutter/android/build.gradle flutter/ios/jimm_oscar_flutter.podspec; do
    case "$f" in
      *pubspec.yaml) found="$(sed -n 's/^version: //p' "$f")" ;;
      *pom.xml) found="$(sed -n 's:.*<version>\(.*\)</version>.*:\1:p' "$f" | head -1)" ;;
      *build.gradle) found="$(sed -n "s/^version '\(.*\)'/\1/p" "$f")" ;;
      *.podspec) found="$(sed -n "s/.*s.version *= *'\(.*\)'/\1/p" "$f")" ;;
    esac
    [ "$found" = "$v" ] || { echo "$f: $found, Cargo.toml: $v"; bad=1; }
  done
  return "$bad"
}

msrv_check() {
  local msrv
  msrv="$(sed -n 's/^rust-version = "\(.*\)"/\1/p' Cargo.toml)"
  cargo +"$msrv" check --workspace --all-targets
}

# ---- Go, Java, Dart ------------------------------------------------------

NATIVE_LIB="$ROOT/target/release/libjimm_oscar_c.$([[ "$(uname -s)" == Darwin ]] && echo dylib || echo so)"

build_native() {
  cargo build --release --locked -p oscar-c --features tls
}

go_checks() {
  (cd go && test -z "$(gofmt -l .)" && CGO_ENABLED=1 go vet ./... \
    && env -u OSCAR_TEST_HOST -u OSCAR_TEST_PORT CGO_ENABLED=1 go test -count=1 ./...)
}

dart_checks() {
  (cd dart && dart pub get >/dev/null && dart analyze --fatal-infos \
    && env -u OSCAR_TEST_HOST -u OSCAR_TEST_PORT dart test)
}

flutter_checks() {
  (cd flutter && flutter pub get >/dev/null && flutter analyze --no-pub lib)
}

go_live() {
  (cd go && CGO_ENABLED=1 JIMM_OSCAR_LIB="$NATIVE_LIB" OSCAR_TEST_HOST=127.0.0.1 OSCAR_TEST_PORT=15190 \
    go test -count=1 -run TestLive -v ./...)
}

dart_live() {
  (cd dart && JIMM_OSCAR_LIB="$NATIVE_LIB" OSCAR_TEST_HOST=127.0.0.1 OSCAR_TEST_PORT=15190 dart test)
}

quick() {
  echo "== quick checks (logs: $LOG_DIR)"
  step "cargo fmt --check" cargo fmt --all --check
  step "clippy" cargo clippy --workspace --all-targets -- -D warnings
  step "clippy --features tls" cargo clippy --workspace --all-targets --features oscar-client/tls -- -D warnings
  step "cargo test (unit + doc)" env -u OSCAR_TEST_HOST -u OSCAR_TEST_PORT cargo test --workspace
  step "cargo doc (warnings are errors)" env RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps

  local msrv
  msrv="$(sed -n 's/^rust-version = "\(.*\)"/\1/p' Cargo.toml)"
  if rustup toolchain list 2>/dev/null | grep -q "^$msrv"; then
    step "MSRV $msrv" msrv_check
  else
    skip "MSRV $msrv" "toolchain not installed: rustup toolchain install $msrv"
  fi

  if command -v cargo-audit >/dev/null; then
    step "cargo audit" cargo audit
  else
    skip "cargo audit" "cargo install cargo-audit"
  fi

  if command -v php >/dev/null; then
    step "php -l" php_lint
    step "php strict_types" php_strict_types
  else
    skip "php -l" "php not found"
  fi

  step "C header == Native.php declarations" header_matches_php
  step "docs/ru and docs/en have the same files" docs_have_both_languages
  step "package versions match Cargo.toml" versions_match
  step "git: no build output or secrets tracked" git_hygiene
  step "git: no real credentials in files" no_live_credentials_in_tree

  if command -v go >/dev/null; then
    step "Go: gofmt, vet, unit tests" go_checks
  else
    skip "Go checks" "go not installed"
  fi
  if command -v javac >/dev/null; then
    step "Java: build (warnings are errors), unit tests" env -u OSCAR_TEST_HOST -u OSCAR_TEST_PORT java/build.sh test
  else
    skip "Java checks" "JDK not installed"
  fi
  if command -v dart >/dev/null; then
    step "Dart: analyze, unit tests" dart_checks
  else
    skip "Dart checks" "dart not installed"
  fi
  if command -v flutter >/dev/null; then
    step "Flutter plugin: analyze" flutter_checks
  else
    skip "Flutter checks" "flutter not installed"
  fi
}

# ---- live ----------------------------------------------------------------

port_open() {
  (exec 3<>"/dev/tcp/127.0.0.1/$1") 2>/dev/null
}

# test-server.sh `stop` does not wait for the old server to exit. If the new one
# starts too early it cannot bind, and the tests talk to the old server, whose
# sign-on limit is already used up. So: stop, wait for the ports, then start.
fresh_server() {
  local src="$1" i
  scripts/test-server.sh stop
  for i in $(seq 1 50); do
    port_open 15190 || port_open 18080 || break
    sleep 0.2
  done
  if port_open 15190 || port_open 18080; then
    echo "ports 15190/18080 are still busy; stop whatever holds them"
    return 1
  fi
  scripts/test-server.sh start "$src" || return 1
  port_open 15190 || { echo "server did not start"; tail -20 .oscar-test/server.log; return 1; }
}

live() {
  echo "== live checks against a local open-oscar-server"
  local src="${OSCAR_SERVER_SRC:-$ROOT/../open-oscar-server}"
  if [[ ! -d "$src" ]]; then
    skip "live tests" "$src not found; set OSCAR_SERVER_SRC"
    return
  fi
  if ! command -v go >/dev/null; then
    skip "live tests" "go not installed"
    return
  fi
  trap 'scripts/test-server.sh stop >/dev/null 2>&1' EXIT

  # The server allows 10 sign-ons per IP; a fresh start resets the limit and
  # the database, so every suite gets its own server.
  step "start test server" fresh_server "$src"
  step "Rust live tests" env OSCAR_TEST_HOST=127.0.0.1 OSCAR_TEST_PORT=15190 \
    cargo test -p oscar-client --test live -- --skip roster_cache
  cp .oscar-test/server.log "$LOG_DIR/server-rust.log" 2>/dev/null || true
  step "restart test server" fresh_server "$src"
  step "Rust live test: roster cache" env OSCAR_TEST_HOST=127.0.0.1 OSCAR_TEST_PORT=15190 \
    cargo test -p oscar-client --test live roster_cache
  cp .oscar-test/server.log "$LOG_DIR/server-rust-cache.log" 2>/dev/null || true

  # Every wrapper tests the library built from this checkout, not the
  # prebuilt ones in php/lib, which are only refreshed at a release.
  step "build native library" build_native
  if command -v php >/dev/null && grep -qix ffi <<<"$(php -m 2>/dev/null)"; then
    step "restart test server" fresh_server "$src"
    step "PHP live test" env OSCAR_TEST_HOST=127.0.0.1 OSCAR_TEST_PORT=15190 JIMM_OSCAR_LIB="$NATIVE_LIB" \
      php php/tests/live_test.php
    cp .oscar-test/server.log "$LOG_DIR/server-php.log" 2>/dev/null || true
  else
    skip "PHP live test" "php with FFI not found"
  fi

  # Go, Java and Dart use 3 sign-ons each: one fresh server covers all three.
  step "restart test server" fresh_server "$src"
  step "Go live test" go_live
  if command -v javac >/dev/null; then
    step "Java live test" env OSCAR_TEST_HOST=127.0.0.1 OSCAR_TEST_PORT=15190 JIMM_OSCAR_LIB="$NATIVE_LIB" java/build.sh test
  else
    skip "Java live test" "JDK not installed"
  fi
  if command -v dart >/dev/null; then
    step "Dart live test" dart_live
  else
    skip "Dart live test" "dart not installed"
  fi
  cp .oscar-test/server.log "$LOG_DIR/server-bindings.log" 2>/dev/null || true

  if ls "$LOG_DIR"/server-*.log >/dev/null 2>&1; then
    step "server logged no errors" bash -c "! grep -hE 'level=(ERROR|WARN)' '$LOG_DIR'/server-*.log"
  fi
  scripts/test-server.sh stop >/dev/null 2>&1
  trap - EXIT
}

# ---- smoke ---------------------------------------------------------------

smoke() {
  echo "== read-only smoke test on a real server"
  local missing=()
  for v in JIMM_HOST JIMM_PORT JIMM_UIN JIMM_PASSWORD; do
    [[ -n "${!v:-}" ]] || missing+=("$v")
  done
  if (( ${#missing[@]} )); then
    skip "smoke test" "set ${missing[*]} in the environment"
    return
  fi
  step "PHP smoke test" php php/tests/smoke_test.php
}

# ---- main ----------------------------------------------------------------

case "${1:-quick}" in
  quick) quick ;;
  live) live ;;
  full) quick; live ;;
  smoke) smoke ;;
  *) echo "usage: $0 quick|live|full|smoke" >&2; exit 2 ;;
esac

echo
echo "passed: ${#PASSED[@]}, failed: ${#FAILED[@]}, skipped: ${#SKIPPED[@]}"
for s in "${SKIPPED[@]+"${SKIPPED[@]}"}"; do echo "  skipped: $s"; done
for f in "${FAILED[@]+"${FAILED[@]}"}"; do echo "  FAILED:  $f"; done
echo "logs: $LOG_DIR"
(( ${#FAILED[@]} == 0 ))
