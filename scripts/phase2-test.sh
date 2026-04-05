#!/usr/bin/env bash
# Phase 2 CI: phase 1 checks + linker symbol for loaded image end (frame reservation).
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"

TARGET="${TARGET:-x86_64-unknown-none}"
if ! rustup target list --installed | grep -qx "$TARGET"; then
  rustup target add "$TARGET"
fi

cargo build -p kernel --target "$TARGET"
cargo test -p abi

KERNEL="$ROOT/target/$TARGET/debug/kernel"
if [[ ! -f "$KERNEL" ]]; then
  echo "kernel binary missing: $KERNEL" >&2
  exit 1
fi

if ! readelf -S "$KERNEL" | grep -q '\.multiboot_header'; then
  echo "ELF section .multiboot_header not found" >&2
  exit 1
fi

if ! objdump -s -j .multiboot_header "$KERNEL" | grep -qE 'd65052e8[[:space:]]'; then
  echo "Multiboot2 header magic 0xE85250D6 (d6 50 52 e8) not found in .multiboot_header" >&2
  exit 1
fi

if ! nm "$KERNEL" | grep -q 'kernel_image_end'; then
  echo "linker symbol kernel_image_end not found (needed for physical frame reservation)" >&2
  exit 1
fi

echo "phase2-test: OK (kernel + abi + ELF + kernel_image_end)"
