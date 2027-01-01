#!/bin/sh
# Copies the TV app's files (photos, Quran text and timings, offline recitations, reciter photos,
# adhan) into the desktop app's assets and the Android app's TV home screen.
# Usage: ./setup-media.sh [path to the TV app folder]   (default: ../app, the repository's TV app)
set -e
cd "$(dirname "$0")"
TV="${1:-../app}"
[ -f "$TV/index.html" ] || { echo "No TV app at $TV (give its folder)"; exit 1; }
mkdir -p assets/photos assets/quran assets/audio assets/faces
cp "$TV"/photos/*.jpg assets/photos/
cp "$TV"/quran/*.js assets/quran/
cp "$TV"/audio/alafasy/*.mp3 assets/audio/ 2>/dev/null || echo "no offline recitations (tools/fetch_offline_audio.py)"
cp "$TV"/faces/* assets/faces/ 2>/dev/null || true
cp "$TV"/adhan.mp3 assets/ 2>/dev/null || echo "no adhan.mp3: add your own recording"
cp "$TV"/mosques.js "$TV"/daily.js "$TV"/hijri.js "$TV"/surahs.js assets/
# Android: the TV app itself is the phone's trtTV home screen.
rm -rf android/assets/tv && mkdir -p android/assets/tv/audio
cp -R "$TV"/index.html "$TV"/photos "$TV"/quran "$TV"/fonts "$TV"/hijri.js "$TV"/daily.js "$TV"/mosques.js "$TV"/surahs.js "$TV"/logo.png android/assets/tv/
cp -R "$TV"/faces android/assets/tv/ 2>/dev/null || true
cp "$TV"/adhan.mp3 android/assets/tv/ 2>/dev/null || true
cp -R "$TV"/audio/alafasy android/assets/tv/audio/ 2>/dev/null || true
echo "Media copied. Build: cargo build --release  ·  sh packaging/package.sh  ·  sh android/build.sh"
