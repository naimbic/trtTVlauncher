#!/bin/sh
# Builds TRT Remote (Android) without Gradle: aapt2, javac, d8, zipalign and apksigner from the
# Android SDK (platform 35, build-tools 35.0.0) and a JDK 17. Output: android/dist/TRT-Home.apk
set -e
cd "$(dirname "$0")"
SDK="${ANDROID_HOME:-$HOME/Library/Android/sdk}"
BT="$SDK/build-tools/35.0.0"
JAR="$SDK/platforms/android-35/android.jar"
export JAVA_HOME="${JAVA_HOME:-/opt/homebrew/opt/openjdk@17}"
export PATH="$JAVA_HOME/bin:$PATH"
rm -rf build && mkdir -p build/gen build/classes build/dex dist
"$BT/aapt2" compile --dir res -o build/res.zip
"$BT/aapt2" link -o build/base.apk -I "$JAR" --manifest AndroidManifest.xml -R build/res.zip -A assets \
  --java build/gen --min-sdk-version 24 --target-sdk-version 34 --version-code 5 --version-name 1.4.0 --auto-add-overlay -0 mp3 -0 mp4 -0 jpg -0 png
javac -source 11 -target 11 -encoding UTF-8 -Xlint:-options -classpath "$JAR" -d build/classes \
  $(find src build/gen -name '*.java')
"$BT/d8" --release --min-api 24 --lib "$JAR" --output build/dex $(find build/classes -name '*.class')
cp build/base.apk build/unsigned.apk
(cd build/dex && zip -q -u ../unsigned.apk classes.dex)
"$BT/zipalign" -f -p 4 build/unsigned.apk build/aligned.apk
# Your own signing key, made once and kept here: later versions must be signed with the same one.
if [ ! -f keystore/trt-remote.keystore ]; then
  mkdir -p keystore
  keytool -genkeypair -keystore keystore/trt-remote.keystore -storepass trtremote -keypass trtremote \
    -alias trt-remote -keyalg RSA -keysize 2048 -validity 10000 -dname "CN=TRT Remote, O=trtdigital.ma" >/dev/null 2>&1
fi
"$BT/apksigner" sign --ks keystore/trt-remote.keystore --ks-pass pass:trtremote --key-pass pass:trtremote \
  --out dist/TRT-Home.apk build/aligned.apk
"$BT/apksigner" verify dist/TRT-Home.apk
ls -la dist/TRT-Home.apk
