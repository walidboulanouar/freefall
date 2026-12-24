#!/bin/sh
# The normal Freefall bundle stays unchanged. Only this demo asks for video.
set -eu
cd "$(dirname "$0")/.."
case "${1-}" in
    --replay) exec swift run GazeDemo --replay ;;
    --build-only|"") ;;
    --model)
        if [ "$#" -ne 2 ] || [ ! -d "$2" ] || [ "${2#/}" = "$2" ]; then
            echo "Supply an absolute path to a local .mlmodelc directory." >&2
            exit 2
        fi ;;
    *) echo "Usage: $0 [--replay | --build-only | --model /path/to/encoder.mlmodelc]" >&2; exit 2 ;;
esac
swift build --product GazeDemo
bin="$(swift build --show-bin-path)"
bundle="$PWD/.build/Gaze Demo.app"
mkdir -p "$bundle/Contents/MacOS"
cp "$bin/GazeDemo" "$bundle/Contents/MacOS/GazeDemo"
cat >"$bundle/Contents/Info.plist" <<'PLIST'
<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0">
<dict>
    <key>CFBundleIdentifier</key><string>ai.freefall.gaze-demo</string>
    <key>CFBundleName</key><string>Gaze Demo</string>
    <key>CFBundleExecutable</key><string>GazeDemo</string>
    <key>CFBundlePackageType</key><string>APPL</string>
    <key>NSCameraUsageDescription</key><string>Estimate a gaze region on the two sample cards. Images stay in memory on this Mac.</string>
</dict>
</plist>
PLIST
codesign --force --sign - "$bundle"
codesign --verify --strict "$bundle"
case "${1-}" in
    --build-only) echo "$bundle" ;;
    --model) open -n "$bundle" --args --model "$2" ;;
    *) open -n "$bundle" ;;
esac
