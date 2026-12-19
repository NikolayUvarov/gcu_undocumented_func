#!/usr/bin/env bash
set -euo pipefail
umask 077
src=$(cd "$(dirname "$0")" && pwd)
sdk=${ANDROID_HOME:-"$HOME/Android/Sdk"}
tools="$sdk/build-tools/34.0.0"
platform="$sdk/platforms/android-34/android.jar"
: "${ONCE_KEYSTORE:?Set the path to a private lab signing key}"
: "${ONCE_KEY_PASSWORD:?Supply its password in the environment}"
out=$(realpath -m "${1:?Supply a new APK path}")
test ! -e "$out"
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
cd "$work"
mkdir classes
javac --release 8 -encoding UTF-8 -classpath "$platform" -d classes "$src"/*.java
"$tools/d8" --lib "$platform" --min-api 29 --output . classes/os/mindcore/nitrogen/once/*.class
"$tools/aapt2" link -I "$platform" --manifest "$src/AndroidManifest.xml" -o unsigned.apk
zip -q -0 unsigned.apk classes.dex
"$tools/zipalign" -p 4 unsigned.apk aligned.apk
"$tools/apksigner" sign --ks "$ONCE_KEYSTORE" --ks-pass env:ONCE_KEY_PASSWORD --v4-signing-enabled false --out signed.apk aligned.apk
"$tools/apksigner" verify signed.apk
install -m 600 signed.apk "$out"
sha256sum "$out"
