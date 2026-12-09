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
  rm -f "$OUT"/*.apk   # never pick up a stale APK from an earlier build
  if [ "$MODE" = release ]; then
    npx tauri android build --apk --target aarch64
  else
    npx tauri android build --debug --apk --target aarch64
  fi
fi
APK="$OUT/app-universal-$MODE.apk"
if [ ! -f "$APK" ]; then
  UNSIGNED="$OUT/app-universal-$MODE-unsigned.apk"
  if [ -f "$UNSIGNED" ]; then
    echo "ERROR: only an UNSIGNED APK was produced: $UNSIGNED" >&2
    echo "Create ~/.tessel-signing/keystore.properties (or set TESSEL_KEYSTORE_PROPS); see docs/dev/android-release.md." >&2
  else
    echo "ERROR: APK not found: $APK" >&2
  fi
  exit 1
fi
echo "APK: $APK ($(du -h "$APK" | cut -f1))"
if [ -z "$(adb devices | sed 1d | grep -w device || true)" ]; then
  echo "No device attached; skipping install."; exit 0
fi
if ! OUTMSG=$(adb install -r "$APK" 2>&1); then
  echo "$OUTMSG" >&2
  if echo "$OUTMSG" | grep -q INSTALL_FAILED_UPDATE_INCOMPATIBLE; then
    echo "WARNING: signature differs from the installed app. Uninstalling dev.tessel.deck WIPES its data; you must re-pair." >&2
    adb uninstall dev.tessel.deck
    adb install "$APK"
  else
    exit 1
  fi
else
  echo "$OUTMSG"
fi
adb reverse tcp:7420 tcp:7420
adb shell monkey -p dev.tessel.deck -c android.intent.category.LAUNCHER 1 >/dev/null
echo "Tessel installed and launched. USB mode: tap USB on the connect screen."
