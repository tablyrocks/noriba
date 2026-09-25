#!/bin/bash
# spike-07-app-bundle: Create .app bundle for spike-01 binary,
# apply ad-hoc codesign, and verify.
#
# Usage: bash build_app.sh
# Pre-req: spike-01-nswindow must be built first (cd ../spike-01-nswindow && cargo build)

set -eu

SPIKE_ROOT="$(cd "$(dirname "$0")" && pwd)"
POC_ROOT="$(cd "$SPIKE_ROOT/.." && pwd)"
BINARY_SRC="$POC_ROOT/spike-01-nswindow/target/debug/spike-01-nswindow"
APP_OUT="$SPIKE_ROOT/noriba.app"

if [ ! -x "$BINARY_SRC" ]; then
    echo "ERROR: binary not found at $BINARY_SRC"
    echo "Build spike-01 first: (cd $POC_ROOT/spike-01-nswindow && cargo build)"
    exit 1
fi

# Clean previous bundle
rm -rf "$APP_OUT"

# Create bundle structure
mkdir -p "$APP_OUT/Contents/MacOS"
mkdir -p "$APP_OUT/Contents/Resources"

# Copy binary (rename to "noriba" as declared in CFBundleExecutable)
cp "$BINARY_SRC" "$APP_OUT/Contents/MacOS/noriba"
chmod +x "$APP_OUT/Contents/MacOS/noriba"

# Copy Info.plist
cp "$SPIKE_ROOT/Info.plist.template" "$APP_OUT/Contents/Info.plist"

# Generate .icns from iconset
if [ -d "$SPIKE_ROOT/icon.iconset" ]; then
    iconutil -c icns "$SPIKE_ROOT/icon.iconset" -o "$APP_OUT/Contents/Resources/noriba.icns"
    echo "Generated noriba.icns via iconutil"
else
    echo "WARN: icon.iconset not found, skipping .icns generation"
fi

# Ad-hoc codesign with hardened runtime
codesign --sign - \
    --entitlements "$SPIKE_ROOT/entitlements.plist.template" \
    --options runtime \
    --deep \
    --force \
    "$APP_OUT"

# Verify
codesign --verify --deep --strict --verbose=2 "$APP_OUT"

# Print bundle structure
echo ""
echo "Bundle structure:"
find "$APP_OUT" -type f | head -20

echo ""
echo "Bundle created at $APP_OUT"
echo "Test launch: open $APP_OUT"
