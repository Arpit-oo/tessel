# Building from source

[Back to the README](../../README.md) · [Architecture](architecture.md) · [Android release](android-release.md)

## Get the code

```sh
git clone --recurse-submodules https://github.com/Arpit-oo/tessel.git
cd tessel
git submodule update --init --recursive   # needed if you cloned without --recurse-submodules
```

The lyrics come from the [Bountiful Lyrics](https://github.com/Arpit-oo/bountiful-lyrics)
submodule in `vendor/bountiful-lyrics`. The client build fails without it.

## PC host (Windows)

You need Rust (stable) and Node 22+.

```sh
cd client
npm ci
npm run build          # writes client/dist, which is embedded into tessel.exe
cd ..
cargo build --release  # target/release/tessel.exe and target/release/tessel-hook.exe
```

`cargo build` stops with "client/dist missing" if you skip the client build. Keep `tessel.exe` and
`tessel-hook.exe` in the same folder.

## Tests

```sh
cargo test             # host, core, hook and relay
cd client
npm test               # vitest
npm run check          # svelte-check
```

## Working on the client

- Set `TESSEL_CLIENT_DIR=client\dist` to make the host serve the client from disk instead of the
  embedded copy.
- Or run `npm run dev` in `client/`. Vite proxies `/api` and `/ws` to a running host.

## Android app

You need JDK 17, the Android SDK and NDK 27, and the Rust target `aarch64-linux-android`
(`rustup target add aarch64-linux-android`). Edit `app/android-env.sh` so `JAVA_HOME`,
`ANDROID_HOME` and `NDK_HOME` point at your installs, then from Git Bash:

```sh
cd app && npm ci && cd ..
scripts/android.sh               # debug build, install over USB, adb reverse, launch
scripts/android.sh --release     # signed release APK (see android-release.md)
scripts/android.sh --no-build    # install and launch the last build
```

The debug APK is large (it carries debug symbols). The release APK is arm64-only, shrunk and about
11 MB. Signing is described in [android-release.md](android-release.md).
