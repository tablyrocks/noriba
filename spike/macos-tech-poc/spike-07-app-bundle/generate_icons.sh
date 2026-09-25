#!/bin/bash
# spike-07-app-bundle: Generate a dummy icon.iconset from the macOS
# built-in GenericApplicationIcon, using `sips` (no external deps needed).
#
# Usage: bash generate_icons.sh
# This regenerates icon.iconset/*.png from scratch (10 sizes: 16/32/128/256/512
# at @1x and @2x, per Apple's iconutil iconset naming convention).

set -eu

SPIKE_ROOT="$(cd "$(dirname "$0")" && pwd)"
ICONSET_DIR="$SPIKE_ROOT/icon.iconset"
SOURCE_ICNS="/System/Library/CoreServices/CoreTypes.bundle/Contents/Resources/GenericApplicationIcon.icns"

if [ ! -f "$SOURCE_ICNS" ]; then
    echo "ERROR: source icon not found at $SOURCE_ICNS"
    exit 1
fi

mkdir -p "$ICONSET_DIR"

# name -> pixel size (iconutil convention: NxN and NxN@2x, where the @2x
# pixel dimensions are double the base size)
declare -a SPECS=(
    "icon_16x16:16"
    "icon_16x16@2x:32"
    "icon_32x32:32"
    "icon_32x32@2x:64"
    "icon_128x128:128"
    "icon_128x128@2x:256"
    "icon_256x256:256"
    "icon_256x256@2x:512"
    "icon_512x512:512"
    "icon_512x512@2x:1024"
)

for spec in "${SPECS[@]}"; do
    name="${spec%%:*}"
    size="${spec##*:}"
    sips -z "$size" "$size" --setProperty format png "$SOURCE_ICNS" \
        --out "$ICONSET_DIR/${name}.png" >/dev/null
    echo "Generated ${name}.png (${size}x${size})"
done

echo ""
echo "icon.iconset ready at $ICONSET_DIR"
