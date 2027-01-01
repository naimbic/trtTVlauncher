#!/bin/sh
# Builds TRT Home for Mac (an .app) and Windows (a folder with TRT Home.exe, zipped),
# into dist/. Run from the app folder: sh packaging/package.sh
set -e
cd "$(dirname "$0")/.."
VERSION=$(grep '^version' Cargo.toml | head -1 | cut -d'"' -f2)
rm -rf dist
mkdir -p dist

# ---- macOS
cargo build --release
APP="dist/TRT Home.app"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
cp target/release/trt-home "$APP/Contents/MacOS/trt-home"
cp -R assets "$APP/Contents/Resources/assets"
ICONSET=$(mktemp -d)/AppIcon.iconset
mkdir -p "$ICONSET"
for s in 16 32 128 256 512; do
  sips -z $s $s packaging/icon-1024.png --out "$ICONSET/icon_${s}x${s}.png" >/dev/null
  d=$((s * 2))
  sips -z $d $d packaging/icon-1024.png --out "$ICONSET/icon_${s}x${s}@2x.png" >/dev/null
done
iconutil -c icns "$ICONSET" -o "$APP/Contents/Resources/AppIcon.icns"
cat > "$APP/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>TRT Home</string>
  <key>CFBundleDisplayName</key><string>TRT Home</string>
  <key>CFBundleIdentifier</key><string>ma.trtdigital.tvhome.desktop</string>
  <key>CFBundleVersion</key><string>$VERSION</string>
  <key>CFBundleShortVersionString</key><string>$VERSION</string>
  <key>CFBundleExecutable</key><string>trt-home</string>
  <key>CFBundleIconFile</key><string>AppIcon</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>LSMinimumSystemVersion</key><string>11.0</string>
  <key>NSHighResolutionCapable</key><true/>
  <key>LSApplicationCategoryType</key><string>public.app-category.lifestyle</string>
  <key>NSLocalNetworkUsageDescription</key><string>TRT Home talks to your LG TV on your home network (power, volume, adhan on the TV).</string>
</dict>
</plist>
PLIST
codesign --force --deep -s - "$APP" 2>/dev/null || true
(cd dist && ditto -c -k --keepParent "TRT Home.app" "TRT Home-$VERSION-mac.zip")

# ---- Windows (cross-compiled; needs the x86_64-pc-windows-gnu target and mingw-w64)
if rustup target list --installed | grep -q x86_64-pc-windows-gnu; then
  cargo build --release --target x86_64-pc-windows-gnu
  WIN="dist/TRT Home (Windows)"
  mkdir -p "$WIN"
  cp target/x86_64-pc-windows-gnu/release/trt-home.exe "$WIN/TRT Home.exe"
  cp -R assets "$WIN/assets"
  (cd dist && zip -qr "TRT Home-$VERSION-windows.zip" "TRT Home (Windows)")
fi
ls -la dist
