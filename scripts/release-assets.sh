#!/usr/bin/env bash
# Builds one download per language for a GitHub release into dist/<version>/,
# plus SHA256SUMS.
#
#   scripts/release-assets.sh            # build everything, then pack
#   SKIP_BUILD=1 scripts/release-assets.sh  # only pack (the release workflow)
#
# Releases are made by .github/workflows/release.yml; it builds the libraries
# on GitHub runners, puts them where the builds below would, and packs with
# SKIP_BUILD=1. Building locally needs Docker (Linux), Xcode (Apple), the
# Android NDK with cargo-ndk, and a JDK.
#
# Expected build output when packing:
#   target/release/libjimm_oscar_c.dylib, target/release/libjimm_oscar.dylib  (macOS arm64)
#   target/docker-<arch>/release/libjimm_oscar_c.so, libjimm_oscar.so         (Linux x86_64, aarch64)
#   out/android/jniLibs, out/kotlin, out/apple/JimmOscar.xcframework, out/swift, out/python
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"
VERSION="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)"
DIST="$ROOT/dist/$VERSION"
WORK="$(mktemp -d "${TMPDIR:-/tmp}/jimm-release.XXXXXX")"
IMAGE="rust:1-bullseye"
NAME="jimm-oscar"
trap 'rm -rf "$WORK"' EXIT

rm -rf "$DIST" && mkdir -p "$DIST"
build() { [[ -n "${SKIP_BUILD:-}" ]] || "$@"; }

# Packs folder $2 (inside $WORK) into $DIST/$1.
pack_zip() { (cd "$WORK" && zip -qr "$DIST/$1" "$2"); }
pack_tgz() { tar -C "$WORK" -czf "$DIST/$1" "$2"; }
# Copies tracked files under paths $3... into $WORK/$1, dropping $2 leading
# path parts. Not git archive: .gitattributes keeps these out of archives.
export_tree() {
  local dest="$WORK/$1" strip="$2"
  shift 2
  mkdir -p "$dest"
  git ls-files -z -- "$@" | tar --null -cf - -T - | tar -x -C "$dest" --strip-components="$strip"
}

# Builds crate $1 for Linux $2 (x86_64|aarch64) in Docker.
linux_build() {
  local crate="$1" arch="$2" platform
  case "$arch" in
    x86_64) platform=linux/amd64 ;;
    aarch64) platform=linux/arm64 ;;
  esac
  docker run --rm --platform "$platform" \
    -v "$ROOT":/src -w /src \
    -v jimm-oscar-cargo-registry:/usr/local/cargo/registry \
    -e CARGO_TARGET_DIR="/src/target/docker-$arch" \
    "$IMAGE" cargo build --release --locked -p "$crate" --features tls >&2
}

echo "== C library (base of PHP, Go, Java, Dart)"
build cargo build --release --locked -p oscar-c --features tls
for arch in x86_64 aarch64; do build linux_build oscar-c "$arch"; done
for spec in linux-x86_64:target/docker-x86_64/release/libjimm_oscar_c.so \
            linux-aarch64:target/docker-aarch64/release/libjimm_oscar_c.so \
            macos-aarch64:target/release/libjimm_oscar_c.dylib; do
  dir="$NAME-c-$VERSION-${spec%%:*}"
  mkdir -p "$WORK/$dir"
  cp "${spec#*:}" crates/oscar-c/include/jimm_oscar.h LICENSE "$WORK/$dir/"
  pack_tgz "$dir.tar.gz" "$dir"
done

echo "== PHP (Composer package with the libraries)"
dir="$NAME-php-$VERSION"
mkdir -p "$WORK/$dir"
git archive HEAD | tar -x -C "$WORK/$dir"   # .gitattributes keeps only PHP
pack_zip "$dir.zip" "$dir"

echo "== Java (jar with the libraries; needs JNA 5.17 next to it)"
java/build.sh
cp "java/build/$NAME-$VERSION.jar" "$DIST/"

echo "== Go, Dart, Flutter, Rust sources"
export_tree "$NAME-go-$VERSION" 1 go && pack_tgz "$NAME-go-$VERSION.tar.gz" "$NAME-go-$VERSION"
export_tree "$NAME-dart-$VERSION" 1 dart && pack_tgz "$NAME-dart-$VERSION.tar.gz" "$NAME-dart-$VERSION"
export_tree "$NAME-flutter-$VERSION" 1 flutter && pack_zip "$NAME-flutter-$VERSION.zip" "$NAME-flutter-$VERSION"
export_tree "$NAME-rust-$VERSION" 0 crates Cargo.toml Cargo.lock LICENSE README.md
pack_tgz "$NAME-rust-$VERSION.tar.gz" "$NAME-rust-$VERSION"

echo "== Kotlin / Android (UniFFI)"
if [[ -z "${SKIP_BUILD:-}" ]]; then
  if [ -z "${ANDROID_NDK_HOME:-}" ]; then
    ANDROID_NDK_HOME="$(ls -d "$HOME"/Library/Android/sdk/ndk/* "$HOME"/Android/Sdk/ndk/* 2>/dev/null | sort -V | tail -1 || true)"
    export ANDROID_NDK_HOME
  fi
  rm -rf out
  scripts/build-bindings.sh android
fi
dir="$NAME-android-$VERSION"
mkdir -p "$WORK/$dir"
cp -R out/android/jniLibs "$WORK/$dir/jniLibs"
cp -R out/kotlin "$WORK/$dir/kotlin"
cp LICENSE "$WORK/$dir/"
pack_zip "$dir.zip" "$dir"

echo "== Swift / Apple (UniFFI)"
build scripts/build-bindings.sh apple
dir="$NAME-apple-$VERSION"
mkdir -p "$WORK/$dir"
cp -R out/apple/JimmOscar.xcframework "$WORK/$dir/"
cp out/swift/jimm_oscar.swift LICENSE "$WORK/$dir/"
pack_zip "$dir.zip" "$dir"

echo "== Python (UniFFI)"
for arch in x86_64 aarch64; do build linux_build oscar-ffi "$arch"; done
for spec in macos-aarch64:target/release/libjimm_oscar.dylib \
            linux-x86_64:target/docker-x86_64/release/libjimm_oscar.so \
            linux-aarch64:target/docker-aarch64/release/libjimm_oscar.so; do
  dir="$NAME-python-$VERSION-${spec%%:*}"
  mkdir -p "$WORK/$dir"
  cp out/python/jimm_oscar.py "${spec#*:}" LICENSE "$WORK/$dir/"
  pack_zip "$dir.zip" "$dir"
done

(cd "$DIST" && shasum -a 256 -- * > SHA256SUMS)
echo "== done: $DIST"
ls -lh "$DIST"
