#!/usr/bin/env bash
# Builds the C library (crates/oscar-c) for the Flutter plugin in flutter/.
#
#   scripts/build-flutter.sh android   # flutter/android/src/main/jniLibs/<abi>/libjimm_oscar_c.so
#   scripts/build-flutter.sh ios       # flutter/ios/Frameworks/JimmOscarC.xcframework
#   scripts/build-flutter.sh all
#
# Android needs the NDK (ANDROID_NDK_HOME) and `cargo install cargo-ndk`;
# iOS needs Xcode. TLS support is always included.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
PLUGIN="$ROOT/flutter"
cd "$ROOT"

android() {
  command -v cargo-ndk >/dev/null || { echo "install: cargo install cargo-ndk" >&2; exit 1; }
  if [ -z "${ANDROID_NDK_HOME:-}" ]; then
    ANDROID_NDK_HOME="$(ls -d "$HOME"/Library/Android/sdk/ndk/* "$HOME"/Android/Sdk/ndk/* 2>/dev/null | sort -V | tail -1 || true)"
    export ANDROID_NDK_HOME
  fi
  : "${ANDROID_NDK_HOME:?set ANDROID_NDK_HOME to the NDK folder}"
  rustup target add aarch64-linux-android armv7-linux-androideabi x86_64-linux-android
  rm -rf "$PLUGIN/android/src/main/jniLibs"
  cargo ndk -t arm64-v8a -t armeabi-v7a -t x86_64 -o "$PLUGIN/android/src/main/jniLibs" \
    build -p oscar-c --release --locked --features tls
  echo "built $PLUGIN/android/src/main/jniLibs"
}

# Wraps a dylib into JimmOscarC.framework for one platform slice.
framework() {
  local dylib="$1" out="$2" platform="$3"
  local fw="$out/JimmOscarC.framework"
  rm -rf "$fw" && mkdir -p "$fw"
  cp "$dylib" "$fw/JimmOscarC"
  install_name_tool -id "@rpath/JimmOscarC.framework/JimmOscarC" "$fw/JimmOscarC"
  cat > "$fw/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleDevelopmentRegion</key><string>en</string>
  <key>CFBundleExecutable</key><string>JimmOscarC</string>
  <key>CFBundleIdentifier</key><string>io.github.dmytrohorbachov.JimmOscarC</string>
  <key>CFBundleInfoDictionaryVersion</key><string>6.0</string>
  <key>CFBundleName</key><string>JimmOscarC</string>
  <key>CFBundlePackageType</key><string>FMWK</string>
  <key>CFBundleShortVersionString</key><string>${VERSION}</string>
  <key>CFBundleVersion</key><string>${VERSION}</string>
  <key>CFBundleSupportedPlatforms</key><array><string>${platform}</string></array>
  <key>MinimumOSVersion</key><string>13.0</string>
</dict>
</plist>
EOF
}

ios() {
  VERSION="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml)"
  local targets=(aarch64-apple-ios aarch64-apple-ios-sim x86_64-apple-ios)
  rustup target add "${targets[@]}"
  for t in "${targets[@]}"; do
    IPHONEOS_DEPLOYMENT_TARGET=13.0 cargo build -p oscar-c --release --locked --features tls --target "$t"
  done
  local work
  work="$(mktemp -d)"
  lipo -create target/aarch64-apple-ios-sim/release/libjimm_oscar_c.dylib \
    target/x86_64-apple-ios/release/libjimm_oscar_c.dylib -output "$work/sim.dylib"
  framework target/aarch64-apple-ios/release/libjimm_oscar_c.dylib "$work/device" iPhoneOS
  framework "$work/sim.dylib" "$work/sim" iPhoneSimulator

  local out="$PLUGIN/ios/Frameworks/JimmOscarC.xcframework"
  rm -rf "$out"
  xcodebuild -create-xcframework \
    -framework "$work/device/JimmOscarC.framework" \
    -framework "$work/sim/JimmOscarC.framework" \
    -output "$out"
  rm -rf "$work"
  echo "built $out"
}

case "${1:-all}" in
  android) android ;;
  ios) ios ;;
  all) android && ios ;;
  *) echo "usage: $0 android|ios|all" >&2; exit 2 ;;
esac
