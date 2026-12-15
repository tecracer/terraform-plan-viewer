#!/usr/bin/env bash
# Build Plan Viewer and install it on this Mac:
#   - "Plan Viewer.app" into /Applications (or ~/Applications if /Applications is not writable)
#   - the `plan-viewer` command into ~/.local/bin (a link to the app's program)
#
# Usage:
#   ./install-macos.sh               build and install
#   ./install-macos.sh --uninstall   remove the app and the command
#
# Options (environment variables):
#   APP_DIR=/path   where to put the .app      (default: /Applications)
#   BIN_DIR=/path   where to put the command   (default: ~/.local/bin)
set -euo pipefail

APP_NAME="Plan Viewer.app"
BIN_NAME="plan-viewer"
APP_DIR="${APP_DIR:-/Applications}"
BIN_DIR="${BIN_DIR:-$HOME/.local/bin}"

if [[ "$(uname -s)" != "Darwin" ]]; then
  echo "This installer is for macOS only." >&2
  exit 1
fi
if [[ ! -w "$APP_DIR" ]]; then
  APP_DIR="$HOME/Applications"
fi
APP_PATH="$APP_DIR/$APP_NAME"
BIN_PATH="$BIN_DIR/$BIN_NAME"

if [[ "${1:-}" == "--uninstall" ]]; then
  for p in "$APP_PATH" "$HOME/Applications/$APP_NAME"; do
    if [[ -e "$p" ]]; then rm -rf "$p" && echo "Removed $p"; fi
  done
  if [[ -L "$BIN_PATH" || -f "$BIN_PATH" ]]; then
    rm -f "$BIN_PATH" && echo "Removed $BIN_PATH"
  fi
  exit 0
fi

cd "$(dirname "$0")"
VERSION="$(sed -n 's/^version *= *"\(.*\)"/\1/p' Cargo.toml | head -n1)"

echo "Building Plan Viewer $VERSION ..."
cargo build --release --locked

STAGE="$(mktemp -d)"
trap 'rm -rf "$STAGE"' EXIT
BUNDLE="$STAGE/$APP_NAME"
mkdir -p "$BUNDLE/Contents/MacOS" "$BUNDLE/Contents/Resources"
cp "target/release/$BIN_NAME" "$BUNDLE/Contents/MacOS/$BIN_NAME"
cat > "$BUNDLE/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>Plan Viewer</string>
  <key>CFBundleDisplayName</key><string>Plan Viewer</string>
  <key>CFBundleIdentifier</key><string>com.tecracer.plan-viewer</string>
  <key>CFBundleExecutable</key><string>$BIN_NAME</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>$VERSION</string>
  <key>CFBundleVersion</key><string>$VERSION</string>
  <key>LSMinimumSystemVersion</key><string>11.0</string>
  <key>NSHighResolutionCapable</key><true/>
</dict>
</plist>
EOF
# Ad-hoc signature so macOS accepts the locally built bundle.
codesign --force --sign - "$BUNDLE" >/dev/null 2>&1 || true

mkdir -p "$APP_DIR" "$BIN_DIR"
rm -rf "$APP_PATH"
cp -R "$BUNDLE" "$APP_PATH"
echo "Installed $APP_PATH"

ln -sf "$APP_PATH/Contents/MacOS/$BIN_NAME" "$BIN_PATH"
echo "Installed $BIN_PATH -> $APP_PATH/Contents/MacOS/$BIN_NAME"

case ":$PATH:" in
  *":$BIN_DIR:"*) ;;
  *) echo "Note: $BIN_DIR is not on your PATH. Add it, e.g.: echo 'export PATH=\"$BIN_DIR:\$PATH\"' >> ~/.zshrc" ;;
esac

echo
echo "Done. Open \"Plan Viewer\" from Launchpad or Finder, or run:"
echo "  terraform plan -no-color > plan.txt && $BIN_NAME plan.txt"
