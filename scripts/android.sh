#!/usr/bin/env bash
# Build the Tessel Android app (debug, arm64), install it on the USB-connected device, map the
# host port over USB and launch it.  Usage: scripts/android.sh [--no-build]
set -euo pipefail
cd "$(dirname "$0")/../app"
source ./android-env.sh
if [ "${1:-}" != "--no-build" ]; then
  npx tauri android build --debug --apk --target aarch64
fi
adb install -r src-tauri/gen/android/app/build/outputs/apk/universal/debug/app-universal-debug.apk
adb reverse tcp:7420 tcp:7420
adb shell monkey -p dev.tessel.deck -c android.intent.category.LAUNCHER 1 >/dev/null
echo "Tessel installed and launched. USB mode: tap USB on the connect screen."
