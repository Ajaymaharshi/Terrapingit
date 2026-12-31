#!/bin/bash
# Build TerrapinGit.app for Apple Silicon (arm64) and optionally install it.
#
#   ./build-macos.sh               build dist/TerrapinGit.app and dist/TerrapinGit.dmg
#   ./build-macos.sh --install     also copy to /Applications and set up Finder integration
#   ./build-macos.sh --universal   arm64 + x86_64 binaries
#   ./build-macos.sh --no-swift    Rust only (Finder integration falls back to Quick Actions)
#
#   SIGN_IDENTITY="Developer ID Application: Name (TEAMID)" ./build-macos.sh
#                                  sign with a real certificate instead of ad-hoc
#
# Parts of the bundle:
#   Contents/MacOS/TerrapinGit       Swift launcher (URL scheme, Dock drops)  -> swift/Launcher
#   Contents/MacOS/terrapingit-core  Rust app: all dialogs + status agent     -> src/
#   Contents/PlugIns/TerrapinFinderSync.appex
#                                    Swift Finder Sync extension (overlay icons,
#                                    context menu)                            -> swift/FinderSync
set -euo pipefail
cd "$(dirname "$0")"

APP_NAME="TerrapinGit"
BUNDLE_ID="com.terrapingit.app"
VERSION="$(grep -m1 '^version' Cargo.toml | cut -d'"' -f2)"
SIGN_ID="${SIGN_IDENTITY:--}"
MIN_MACOS="11.0"
INSTALL=0
UNIVERSAL=0
SWIFT=1
for a in "$@"; do
  case "$a" in
    --install) INSTALL=1 ;;
    --universal) UNIVERSAL=1 ;;
    --no-swift) SWIFT=0 ;;
    *) echo "unknown option $a" >&2; exit 2 ;;
  esac
done

if [[ "$(uname -s)" != "Darwin" ]]; then
  echo "This script must run on macOS." >&2
  exit 1
fi
command -v cargo >/dev/null || { echo "Rust is not installed. Get it from https://rustup.rs" >&2; exit 1; }
if [[ $SWIFT == 1 ]] && ! command -v swiftc >/dev/null; then
  echo "swiftc not found. Install the Xcode Command Line Tools (xcode-select --install)," >&2
  echo "or build without the Finder extension: ./build-macos.sh --no-swift" >&2
  exit 1
fi

ARCHS=(arm64)
[[ $UNIVERSAL == 1 ]] && ARCHS=(arm64 x86_64)

# ------------------------------------------------------------------ Rust
echo "==> Building Rust app ($APP_NAME $VERSION) for ${ARCHS[*]}"
RUST_BINS=()
for arch in "${ARCHS[@]}"; do
  triple="${arch/arm64/aarch64}-apple-darwin"
  rustup target add "$triple" >/dev/null 2>&1 || true
  cargo build --release --target "$triple"
  RUST_BINS+=("target/$triple/release/terrapingit")
done

APP="dist/$APP_NAME.app"
rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
# The Rust binary is named terrapingit-core inside the bundle: macOS disks are
# usually case-insensitive, so "terrapingit" would be the same file as the
# Swift launcher "TerrapinGit". It is signed on its own before bundling.
SIGN_ID_EARLY="${SIGN_IDENTITY:--}"
RUNTIME_EARLY=()
[[ "$SIGN_ID_EARLY" != "-" ]] && RUNTIME_EARLY=(--options runtime --timestamp)
mkdir -p target/bundle-bin
lipo -create -output target/bundle-bin/terrapingit "${RUST_BINS[@]}"
codesign --force --sign "$SIGN_ID_EARLY" --identifier "$BUNDLE_ID.core" ${RUNTIME_EARLY[@]+"${RUNTIME_EARLY[@]}"} target/bundle-bin/terrapingit
cp target/bundle-bin/terrapingit "$APP/Contents/MacOS/terrapingit-core"

# ------------------------------------------------------------------ Swift
# swift_build <output> <extra swiftc flags...> -- <sources...>
swift_build() {
  local out="$1"; shift
  local flags=() srcs=() seen=0
  for x in "$@"; do
    if [[ "$x" == "--" ]]; then seen=1; continue; fi
    if [[ $seen == 0 ]]; then flags+=("$x"); else srcs+=("$x"); fi
  done
  local parts=()
  for arch in "${ARCHS[@]}"; do
    local o="target/swift/$(basename "$out").$arch"
    mkdir -p target/swift
    swiftc -O -target "$arch-apple-macos$MIN_MACOS" "${flags[@]}" "${srcs[@]}" -o "$o"
    parts+=("$o")
  done
  lipo -create -output "$out" "${parts[@]}"
}

if [[ $SWIFT == 1 ]]; then
  echo "==> Building Swift launcher"
  swift_build "$APP/Contents/MacOS/TerrapinGit" -framework Cocoa -- swift/Launcher/main.swift
  sed -e "s/@VERSION@/$VERSION/g" -e "s/@BUNDLE_ID@/$BUNDLE_ID/g" macos/Info.plist > "$APP/Contents/Info.plist"

  echo "==> Building Finder Sync extension"
  APPEX="$APP/Contents/PlugIns/TerrapinFinderSync.appex"
  mkdir -p "$APPEX/Contents/MacOS"
  swift_build "$APPEX/Contents/MacOS/TerrapinFinderSync" \
    -parse-as-library -application-extension -module-name TerrapinFinderSync \
    -framework Cocoa -framework FinderSync \
    -Xlinker -e -Xlinker _NSExtensionMain \
    -- swift/FinderSync/*.swift
  sed -e "s/@VERSION@/$VERSION/g" -e "s/@BUNDLE_ID@/$BUNDLE_ID/g" macos/FinderSync-Info.plist > "$APPEX/Contents/Info.plist"
else
  # Rust binary is the entry point; no URL scheme / extension
  sed -e "s/@VERSION@/$VERSION/g" -e "s/@BUNDLE_ID@/$BUNDLE_ID/g" macos/Info.plist > "$APP/Contents/Info.plist"
  /usr/libexec/PlistBuddy -c "Set :CFBundleExecutable terrapingit-core" "$APP/Contents/Info.plist"
fi

# ------------------------------------------------------------------ icon
ICONSET="target/AppIcon.iconset"
rm -rf "$ICONSET" && mkdir -p "$ICONSET"
for s in 16 32 128 256 512; do
  sips -z $s $s assets/icon.png --out "$ICONSET/icon_${s}x${s}.png" >/dev/null
  sips -z $((s*2)) $((s*2)) assets/icon.png --out "$ICONSET/icon_${s}x${s}@2x.png" >/dev/null
done
iconutil -c icns "$ICONSET" -o "$APP/Contents/Resources/AppIcon.icns"

# ------------------------------------------------------------------ signing
# Inside-out: nested code first. The extension must keep its sandbox
# entitlements, so don't use --deep on the outer bundle.
echo "==> Signing (identity: $SIGN_ID)"
RUNTIME=()
[[ "$SIGN_ID" != "-" ]] && RUNTIME=(--options runtime --timestamp)
if [[ $SWIFT == 1 ]]; then
  codesign --force --sign "$SIGN_ID" ${RUNTIME[@]+"${RUNTIME[@]}"} --entitlements macos/FinderSync.entitlements "$APP/Contents/PlugIns/TerrapinFinderSync.appex"
fi
codesign --force --sign "$SIGN_ID" ${RUNTIME[@]+"${RUNTIME[@]}"} "$APP"
codesign --verify --strict --verbose=1 "$APP"
echo "==> Built $APP"

# ------------------------------------------------------------------ dmg
echo "==> Creating dist/$APP_NAME.dmg"
rm -f "dist/$APP_NAME.dmg"
STAGE="target/dmg"
rm -rf "$STAGE" && mkdir -p "$STAGE"
cp -R "$APP" "$STAGE/"
ln -s /Applications "$STAGE/Applications"
hdiutil create -volname "$APP_NAME" -srcfolder "$STAGE" -ov -format UDZO "dist/$APP_NAME.dmg" >/dev/null
echo "==> Built dist/$APP_NAME.dmg"

# ------------------------------------------------------------------ install
if [[ $INSTALL == 1 ]]; then
  echo "==> Installing to /Applications"
  # stop an older agent so the new binary takes over
  launchctl bootout "gui/$(id -u)/com.terrapingit.agent" 2>/dev/null || true
  rm -rf "/Applications/$APP_NAME.app"
  cp -R "$APP" /Applications/
  xattr -dr com.apple.quarantine "/Applications/$APP_NAME.app" 2>/dev/null || true
  # register the URL scheme and the extension with LaunchServices
  /System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister -f "/Applications/$APP_NAME.app" || true
  "/Applications/$APP_NAME.app/Contents/MacOS/terrapingit-core" install-finder
  if [[ -d /usr/local/bin && -w /usr/local/bin ]]; then
    ln -sf "/Applications/$APP_NAME.app/Contents/MacOS/terrapingit-core" /usr/local/bin/terrapingit
    echo "    Command-line tool linked at /usr/local/bin/terrapingit"
  fi
  echo
  echo "==> Done."
  if [[ $SWIFT == 1 ]]; then
    echo "    If the Finder extension is not active yet, enable \"TerrapinGit\" in"
    echo "    System Settings > General > Login Items & Extensions > Extensions,"
    echo "    then restart Finder:  killall Finder"
  else
    echo "    Right-click any file or folder in Finder > Quick Actions."
  fi
fi
