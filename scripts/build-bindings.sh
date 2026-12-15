#!/usr/bin/env bash
# Builds the native library and its bindings.
#
#   scripts/build-bindings.sh host      # this machine + Kotlin/Swift/Python sources
#   scripts/build-bindings.sh android   # jniLibs for arm64-v8a, armeabi-v7a, x86_64
#   scripts/build-bindings.sh apple     # JimmOscar.xcframework for iOS, simulator, macOS
#
# Output goes to out/.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
OUT="$ROOT/out"
LIB=jimm_oscar
PROFILE=release
FEATURES="${FEATURES:-tls}"

cd "$ROOT"

host_lib() {
    case "$(uname -s)" in
        Darwin) echo "target/$PROFILE/lib$LIB.dylib" ;;
        *) echo "target/$PROFILE/lib$LIB.so" ;;
    esac
}

bindgen() {
    local lib="$1"
    for lang in kotlin swift python; do
        cargo run -q -p oscar-ffi --features bindgen --bin uniffi-bindgen -- \
            generate --no-format --library "$lib" --language "$lang" --out-dir "$OUT/$lang"
    done
}

build_host() {
    # bindgen reads the API description from the library's symbol table; a
    # full strip removes it on Linux, so keep symbols and drop only debug info
    CARGO_PROFILE_RELEASE_STRIP=debuginfo cargo build -p oscar-ffi --release --features "$FEATURES"
    bindgen "$(host_lib)"
    cp "$(host_lib)" "$OUT/python/"
    echo "bindings: $OUT/{kotlin,swift,python}"
}

build_android() {
    command -v cargo-ndk >/dev/null || { echo "install: cargo install cargo-ndk"; exit 1; }
    : "${ANDROID_NDK_HOME:?set ANDROID_NDK_HOME to the NDK folder}"
    rustup target add aarch64-linux-android armv7-linux-androideabi x86_64-linux-android
    cargo ndk -t arm64-v8a -t armeabi-v7a -t x86_64 -o "$OUT/android/jniLibs" \
        build -p oscar-ffi --release --features "$FEATURES"
    build_host >/dev/null
    echo "Android: copy $OUT/android/jniLibs to app/src/main/ and $OUT/kotlin to app/src/main/java/"
}

build_apple() {
    local targets=(aarch64-apple-ios aarch64-apple-ios-sim x86_64-apple-ios aarch64-apple-darwin x86_64-apple-darwin)
    rustup target add "${targets[@]}"
    for t in "${targets[@]}"; do
        cargo build -p oscar-ffi --release --features "$FEATURES" --target "$t"
    done
    build_host >/dev/null

    local fat="$OUT/apple/fat"
    rm -rf "$OUT/apple" && mkdir -p "$fat/ios-sim" "$fat/macos" "$OUT/apple/headers"
    lipo -create "target/aarch64-apple-ios-sim/$PROFILE/lib$LIB.a" "target/x86_64-apple-ios/$PROFILE/lib$LIB.a" \
        -output "$fat/ios-sim/lib$LIB.a"
    lipo -create "target/aarch64-apple-darwin/$PROFILE/lib$LIB.a" "target/x86_64-apple-darwin/$PROFILE/lib$LIB.a" \
        -output "$fat/macos/lib$LIB.a"

    cp "$OUT/swift/${LIB}FFI.h" "$OUT/apple/headers/"
    # Xcode expects the module map to be called module.modulemap
    cp "$OUT/swift/${LIB}FFI.modulemap" "$OUT/apple/headers/module.modulemap"

    xcodebuild -create-xcframework \
        -library "target/aarch64-apple-ios/$PROFILE/lib$LIB.a" -headers "$OUT/apple/headers" \
        -library "$fat/ios-sim/lib$LIB.a" -headers "$OUT/apple/headers" \
        -library "$fat/macos/lib$LIB.a" -headers "$OUT/apple/headers" \
        -output "$OUT/apple/JimmOscar.xcframework"
    rm -rf "$fat"
    echo "Apple: add $OUT/apple/JimmOscar.xcframework and $OUT/swift/$LIB.swift to the Xcode project"
}

mkdir -p "$OUT"
case "${1:-host}" in
    host) build_host ;;
    android) build_android ;;
    apple) build_apple ;;
    *) echo "usage: $0 host|android|apple"; exit 2 ;;
esac
