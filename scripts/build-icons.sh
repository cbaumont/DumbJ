#!/usr/bin/env bash
# Regenerates the app icons from assets/logo/dumbj.svg and dumbj-macos.svg.
# Needs rsvg-convert (librsvg2-tools) and python3.
set -euo pipefail

logo="$(cd "$(dirname "$0")/.." && pwd)/assets/logo"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

rm -rf "$logo/hicolor"
for size in 16 22 24 32 48 64 128 256 512; do
  dir="$logo/hicolor/${size}x${size}/apps"
  mkdir -p "$dir"
  rsvg-convert -w "$size" -h "$size" "$logo/dumbj.svg" -o "$dir/dumbj.png"
done
mkdir -p "$logo/hicolor/scalable/apps"
cp "$logo/dumbj.svg" "$logo/hicolor/scalable/apps/dumbj.svg"

for size in 16 32 64 128 256 512 1024; do
  rsvg-convert -w "$size" -h "$size" "$logo/dumbj-macos.svg" -o "$work/$size.png"
done

python3 -I - "$work" "$logo/dumbj.icns" <<'EOF'
import struct, sys
work, out = sys.argv[1], sys.argv[2]
entries = [
    (b"icp4", 16), (b"icp5", 32), (b"ic11", 32), (b"ic12", 64),
    (b"ic07", 128), (b"ic13", 256), (b"ic08", 256), (b"ic14", 512),
    (b"ic09", 512), (b"ic10", 1024),
]
body = b""
for kind, size in entries:
    with open(f"{work}/{size}.png", "rb") as f:
        png = f.read()
    body += kind + struct.pack(">I", len(png) + 8) + png
with open(out, "wb") as f:
    f.write(b"icns" + struct.pack(">I", len(body) + 8) + body)
EOF
