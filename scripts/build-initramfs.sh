#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"

OUT="${1:-$ROOT/target/initramfs.cpio}"
STAGE="$ROOT/target/initramfs_root"

mkdir -p "$STAGE/bin" "$STAGE/etc" "$STAGE/proc" "$STAGE/dev"
echo "Welcome to FunOS initramfs" > "$STAGE/etc/motd"

if [[ -f "$ROOT/target/busybox-x86_64-static" ]]; then
  cp "$ROOT/target/busybox-x86_64-static" "$STAGE/bin/busybox"
elif command -v busybox >/dev/null 2>&1; then
  cp "$(command -v busybox)" "$STAGE/bin/busybox"
else
  echo "build-initramfs: busybox not found; creating placeholder /bin/busybox" >&2
  printf 'placeholder busybox\n' > "$STAGE/bin/busybox"
fi
chmod +x "$STAGE/bin/busybox"

if command -v cpio >/dev/null 2>&1; then
  (
    cd "$STAGE"
    find . -print0 | cpio --null -ov --format=newc > "$OUT"
  )
  echo "initramfs built: $OUT"
else
  echo "build-initramfs: cpio not found, cannot create archive" >&2
  exit 1
fi
