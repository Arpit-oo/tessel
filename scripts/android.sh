#!/usr/bin/env bash
# Build the Tessel Android app (arm64), install it on the USB-connected device, map the
# host port over USB and launch it.
# Usage: scripts/android.sh [--no-build] [--release]
set -euo pipefail
cd "$(dirname "$0")/../app"
source ./android-env.sh
BUILD=1; MODE=debug
for a in "$@"; do
  case "$a" in
    --no-build) BUILD=0 ;;
    --release) MODE=release ;;
    *) echo "unknown arg: $a" >&2; exit 2 ;;
  esac
done
OUT=src-tauri/gen/android/app/build/outputs/apk/universal/$MODE
if [ "$BUILD" = 1 ]; then
  if [ "$MODE" = release ]; then
    npx tauri android build --apk --target aarch64
  else
    npx tauri android build --debug --apk --target aarch64
  fi
fi
APK=$(ls "$OUT"/app-universal-$MODE*.apk | head -n1)
echo "APK: $APK ($(du -h "$APK" | cut -f1))"
if [ -z "$(adb devices | sed 1d | grep -w device || true)" ]; then
  echo "No device attached; skipping install."; exit 0
fi
if ! adb install -r "$APK"; then
  echo "Install failed (signature mismatch?). Uninstalling dev.tessel.deck and retrying; you will need to re-pair." >&2
  adb uninstall dev.tessel.deck || true
  adb install "$APK"
fi
adb reverse tcp:7420 tcp:7420
adb shell monkey -p dev.tessel.deck -c android.intent.category.LAUNCHER 1 >/dev/null
echo "Tessel installed and launched. USB mode: tap USB on the connect screen."
