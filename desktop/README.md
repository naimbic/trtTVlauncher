# TRT Home for Mac, Windows and Android

The TV home screen (prayer times with official Habous times, Jumu'ah, adhan, Quran read-along with the
surah list, mosque photos, Hijri events, today's aya) as a desktop app, plus:
- **LG TV remote** in the desktop app (TV button): Find my TV, pair, power, volume, inputs, adhan on the TV, PS5 limit;
- **Android app** (`android/`): *TRT Home* (the full home screen) and *TRT Remote* (controls the TV directly on
  the home Wi-Fi, or from anywhere through the remote API);
- **Remote API** (`relay/`, for Coolify) and the **TV add-on** (`tv-addon/trt-remote.js`): see `REMOTE.md`.

## Build
1. `./setup-media.sh` copies the photos, Quran files, offline recitations and adhan from the TV app (`../app`).
2. Desktop (Rust + egui): `cargo build --release`, or `sh packaging/package.sh` for `TRT Home.app` and the Windows folder.
3. Android: `sh android/build.sh` (Android SDK platform 35, build-tools 35.0.0, JDK 17). The signing key is made
   in `android/keystore/` the first time: keep it safe, updates must be signed with the same key.

Rules and numbers, with where they come from in the TV app: `MECHANICS.md`.
