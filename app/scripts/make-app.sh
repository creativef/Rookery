#!/bin/sh
# Build Rookery.app into dist/ next to this app folder: a proper Mac app with
# a bundle id, an icon and a local signature, so macOS lets it post real
# notifications that open the right chat when clicked.
#
# Local only: nothing is notarized or uploaded, no Apple account is used, and
# nothing in /Applications is touched. Run it again to rebuild.
#
#   sh scripts/make-app.sh
#   open dist/Rookery.app
set -eu

cd "$(dirname "$0")/.."
ID="local.rookery.app"
VERSION="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)"
# ROOKERY_OUT=dist-next/Rookery.app builds beside an app that is still open
OUT="${ROOKERY_OUT:-dist/Rookery.app}"

echo "Building the release binary..."
cargo build --release

echo "Making $OUT..."
rm -rf "$OUT"
mkdir -p "$OUT/Contents/MacOS" "$OUT/Contents/Resources"
cp target/release/rookery "$OUT/Contents/MacOS/rookery"

# the icon: the brand mark at every size macOS asks for
ICONSET="$(mktemp -d)/Rookery.iconset"
mkdir -p "$ICONSET"
for s in 16 32 128 256 512; do
  target/release/rookery --write-icon "$ICONSET/icon_${s}x${s}.png" "$s"
  target/release/rookery --write-icon "$ICONSET/icon_${s}x${s}@2x.png" "$((s * 2))"
done
iconutil -c icns "$ICONSET" -o "$OUT/Contents/Resources/Rookery.icns"
rm -rf "$(dirname "$ICONSET")"

cat > "$OUT/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>Rookery</string>
  <key>CFBundleDisplayName</key><string>Rookery</string>
  <key>CFBundleIdentifier</key><string>$ID</string>
  <key>CFBundleExecutable</key><string>rookery</string>
  <key>CFBundleIconFile</key><string>Rookery</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>$VERSION</string>
  <key>CFBundleVersion</key><string>$VERSION</string>
  <key>LSMinimumSystemVersion</key><string>11.0</string>
  <key>NSHighResolutionCapable</key><true/>
  <key>NSPrincipalClass</key><string>NSApplication</string>
  <key>LSApplicationCategoryType</key><string>public.app-category.developer-tools</string>
</dict>
</plist>
PLIST

# Sign with "Rookery Local" when that certificate is on this Mac (made once in
# Keychain Access, see docs/signing.md): then every rebuild is the same app to
# macOS and the Keychain keeps trusting it. Otherwise ad-hoc, which macOS sees
# as a new app each time, so it asks again before handing over saved keys.
# Override the name with ROOKERY_SIGN_ID=... sh scripts/make-app.sh
SIGN_ID="${ROOKERY_SIGN_ID:-Rookery Local}"
if security find-identity -p codesigning 2>/dev/null | grep -qF "\"$SIGN_ID\""; then
  codesign --force --sign "$SIGN_ID" --identifier "$ID" "$OUT"
  HOW="signed as $SIGN_ID"
else
  codesign --force --sign - --identifier "$ID" "$OUT"
  HOW="ad-hoc signed; macOS will ask again before Rookery reads saved keys"
fi
codesign --verify --strict "$OUT"

echo "Done: $OUT ($ID, version $VERSION, $HOW)"
echo "Open it with:  open \"$OUT\""
