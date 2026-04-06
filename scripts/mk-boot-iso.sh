#!/usr/bin/env bash
# Build a BIOS-bootable ISO with GRUB2 + Multiboot2 ELF (for QEMU -cdrom).
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"

TARGET="${TARGET:-x86_64-unknown-none}"
KERNEL="${1:-$ROOT/target/$TARGET/debug/kernel}"
OUT_ISO="${2:-$ROOT/target/os-boot.iso}"
STAGE="$ROOT/target/grub_isofiles"

if [[ ! -f "$KERNEL" ]]; then
  echo "kernel not found: $KERNEL (build with: cargo build -p kernel --target $TARGET)" >&2
  exit 1
fi

MKRESCUE=""
if command -v grub2-mkrescue >/dev/null 2>&1; then
  MKRESCUE=grub2-mkrescue
elif command -v grub-mkrescue >/dev/null 2>&1; then
  MKRESCUE=grub-mkrescue
else
  echo "Need grub2-mkrescue or grub-mkrescue (e.g. dnf install grub2-pc xorriso)" >&2
  exit 1
fi

if ! command -v xorriso >/dev/null 2>&1; then
  echo "Need xorriso (grub-mkrescue dependency; e.g. dnf install xorriso)" >&2
  exit 1
fi

rm -rf "$STAGE"
mkdir -p "$STAGE/boot/grub"
cp "$ROOT/boot/grub/grub.cfg" "$STAGE/boot/grub/grub.cfg"
cp "$KERNEL" "$STAGE/boot/kernel"
_log="$(mktemp)"
if ! "$MKRESCUE" -o "$OUT_ISO" "$STAGE" >"$_log" 2>&1; then
  cat "$_log" >&2
  rm -f "$_log"
  exit 1
fi
rm -f "$_log"
echo "mk-boot-iso: wrote $OUT_ISO"
