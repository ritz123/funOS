#!/usr/bin/env bash
# Phase 1 CI: kernel links for bare metal, Multiboot2 header present, abi invariants on host.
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

echo "phase1-test: OK (kernel + abi tests + ELF checks)"
