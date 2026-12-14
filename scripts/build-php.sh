#!/usr/bin/env bash
# Builds the native library of the PHP package into php/lib/<os>-<arch>/.
#
#   scripts/build-php.sh host          # this machine (macOS or Linux)
#   scripts/build-php.sh linux-x86_64  # Linux servers, built in Docker
#   scripts/build-php.sh linux-aarch64 # ARM Linux servers, built in Docker
#   scripts/build-php.sh all           # host + both Linux builds
#
# Linux builds run in Debian bullseye (glibc 2.31), so the library loads on
# Ubuntu 20.04+ and Debian 11+. TLS support is always included.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"
IMAGE="rust:1-bullseye"

host() {
  cargo build --release --locked -p oscar-c --features tls
  local os arch file
  case "$(uname -s)" in
    Darwin) os=macos; file=libjimm_oscar_c.dylib ;;
    Linux) os=linux; file=libjimm_oscar_c.so ;;
    *) echo "unsupported OS: $(uname -s)" >&2; exit 1 ;;
  esac
  case "$(uname -m)" in
    x86_64 | amd64) arch=x86_64 ;;
    arm64 | aarch64) arch=aarch64 ;;
    *) arch="$(uname -m)" ;;
  esac
  install -d "php/lib/$os-$arch"
  install -m 0644 "target/release/$file" "php/lib/$os-$arch/$file"
  echo "built php/lib/$os-$arch/$file"
}

linux() {
  local arch="$1" platform
  case "$arch" in
    x86_64) platform=linux/amd64 ;;
    aarch64) platform=linux/arm64 ;;
  esac
  # A separate target dir per platform keeps builds from clobbering each other.
  docker run --rm --platform "$platform" \
    -v "$ROOT":/src -w /src \
    -v jimm-oscar-cargo-registry:/usr/local/cargo/registry \
    -e CARGO_TARGET_DIR="/src/target/docker-$arch" \
    "$IMAGE" \
    cargo build --release --locked -p oscar-c --features tls
  install -d "php/lib/linux-$arch"
  install -m 0644 "target/docker-$arch/release/libjimm_oscar_c.so" "php/lib/linux-$arch/libjimm_oscar_c.so"
  echo "built php/lib/linux-$arch/libjimm_oscar_c.so"
}

case "${1:-host}" in
  host) host ;;
  linux-x86_64) linux x86_64 ;;
  linux-aarch64) linux aarch64 ;;
  all) host; linux x86_64; linux aarch64 ;;
  *) echo "usage: $0 host|linux-x86_64|linux-aarch64|all" >&2; exit 2 ;;
esac
