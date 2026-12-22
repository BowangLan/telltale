#!/bin/sh
# Package the host architecture without changing the user's Applications or PATH.
set -eu
cd "$(dirname "$0")/.."
if [ "$(uname -s)" != Darwin ]; then
    echo "Build on macOS with Xcode command line tools installed." >&2
    exit 1
fi
out="$PWD/target/packages"
mkdir -p "$out"
stage=$(mktemp -d "$out/bundle.XXXXXXXX")
trap 'rm -rf "$stage"' EXIT
app="$stage/Telltale.app"
mkdir -p "$app/Contents/MacOS"
version=$(awk -F '"' '/^version = / {print $2; exit}' Cargo.toml)
arch=$(uname -m)
CARGO_TARGET_DIR="$PWD/target" cargo build --locked --release
install -m 755 target/release/telltale "$app/Contents/MacOS/telltale"
cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0">
<dict>
    <key>CFBundleExecutable</key><string>telltale</string>
    <key>CFBundleIdentifier</key><string>com.github.BowangLan.telltale</string>
    <key>CFBundleName</key><string>Telltale</string>
    <key>CFBundlePackageType</key><string>APPL</string>
    <key>CFBundleShortVersionString</key><string>$version</string>
    <key>CFBundleVersion</key><string>$version</string>
    <key>NSHighResolutionCapable</key><true/>
</dict>
</plist>
PLIST
plutil -lint "$app/Contents/Info.plist"
ts=--timestamp=none
[ -n "${TELLTALE_SIGN_IDENTITY:-}" ] && ts=--timestamp # notarization requires a secure timestamp
codesign --force --sign "${TELLTALE_SIGN_IDENTITY:--}" --options runtime "$ts" "$app"
codesign --verify --strict "$app"
archive="$out/Telltale-$version-$arch.zip"
ditto -c -k --keepParent "$app" "$stage/app.zip"
mv "$stage/app.zip" "$archive"
(cd "$out" && shasum -a 256 "$(basename "$archive")" > "$archive.sha256")
printf 'Built %s\n' "$archive"
