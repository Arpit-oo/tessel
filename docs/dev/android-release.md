# Android release build

[Back to the README](../../README.md) · [Building](building.md)

Signed, minified, arm64-only APK (about 11 MB instead of the 270 MB debug build).

## Keystore (one time, never in the repo)
`%USERPROFILE%\.tessel-signing\tessel-release.jks` plus `keystore.properties`
(`storeFile`, `storePassword`, `keyAlias`, `keyPassword`). Generate with `keytool -genkeypair`
from the JDK in `app/android-env.sh`. Override the properties path with env `TESSEL_KEYSTORE_PROPS`.
If the file is missing, Gradle warns and the release APK is unsigned (not installable).
Back the keystore up: losing it means users must uninstall and re-pair to update.

## Build and install
    scripts/android.sh --release        # build, print APK path/size, install if a device is attached
    scripts/android.sh --release --no-build

Output: `app/src-tauri/gen/android/app/build/outputs/apk/universal/release/app-universal-release.apk`.

## Switching from the debug build
Release and debug are signed with different keys, so Android refuses to install over it. The script
uninstalls `dev.tessel.deck` and retries. App data is lost: **re-pair the tablet with the host.**

## Verify
    apksigner verify --verbose <apk>     # in $ANDROID_HOME/build-tools/<ver>/
