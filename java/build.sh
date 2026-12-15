#!/usr/bin/env bash
# Builds the Java package without Maven and runs its tests.
#
#   java/build.sh            # build/jimm-oscar-<version>.jar (with native libraries)
#   java/build.sh test       # also runs LiveTest; the live part needs
#                            # OSCAR_TEST_HOST and OSCAR_TEST_PORT
#
# Needs a JDK 11+. JNA is taken from the Maven cache (~/.m2) and downloaded
# there from Maven Central if missing, with its checksum verified.
set -euo pipefail

DIR="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(cd "$DIR/.." && pwd)"
OUT="$DIR/build"
JNA_VERSION=5.17.0
JNA_SHA1=33d12735bef894440780fce64f9758d420c7bae2
JNA_JAR="${JNA_JAR:-$HOME/.m2/repository/net/java/dev/jna/jna/$JNA_VERSION/jna-$JNA_VERSION.jar}"
VERSION="$(sed -n "s:.*<version>\(.*\)</version>.*:\1:p" "$DIR/pom.xml" | sed -n 1p)"

if [ ! -f "$JNA_JAR" ]; then
  mkdir -p "$(dirname "$JNA_JAR")"
  # Maven Central answers 429 to busy CI runners; Google's mirror serves the
  # same files, and the checksum below checks whichever one answered.
  for repo in https://repo1.maven.org/maven2 https://maven-central.storage-download.googleapis.com/maven2; do
    curl -fsSL --retry 3 --retry-delay 5 -o "$JNA_JAR.part" \
      "$repo/net/java/dev/jna/jna/$JNA_VERSION/jna-$JNA_VERSION.jar" && break
  done
  mv "$JNA_JAR.part" "$JNA_JAR"
fi
if [ "$(shasum -a 1 "$JNA_JAR" | cut -d' ' -f1)" != "$JNA_SHA1" ]; then
  echo "checksum mismatch: $JNA_JAR" >&2
  exit 1
fi

rm -rf "$OUT" && mkdir -p "$OUT/classes" "$OUT/test-classes"
javac --release 11 -Xlint:all -Werror -encoding UTF-8 -cp "$JNA_JAR" -d "$OUT/classes" \
  $(find "$DIR/src/main/java" -name '*.java')

# Native libraries under JNA's platform folder names, as in pom.xml.
for pair in linux-x86_64:linux-x86-64 linux-aarch64:linux-aarch64 macos-aarch64:darwin-aarch64; do
  src="$ROOT/php/lib/${pair%%:*}"
  if [ -d "$src" ]; then
    mkdir -p "$OUT/classes/${pair#*:}"
    cp "$src"/libjimm_oscar_c.* "$OUT/classes/${pair#*:}/"
  fi
done
jar --create --file "$OUT/jimm-oscar-$VERSION.jar" -C "$OUT/classes" .
echo "built $OUT/jimm-oscar-$VERSION.jar"

if [ "${1:-}" = test ]; then
  javac --release 11 -encoding UTF-8 -cp "$JNA_JAR:$OUT/classes" -d "$OUT/test-classes" \
    $(find "$DIR/src/test/java" -name '*.java')
  java -cp "$JNA_JAR:$OUT/classes:$OUT/test-classes" io.github.dmytrohorbachov.jimmoscar.LiveTest
fi
