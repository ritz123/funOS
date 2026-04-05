#!/usr/bin/env bash
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"
TARGET="${TARGET:-x86_64-unknown-none}"
if ! rustup target list --installed | grep -qx "$TARGET"; then
  rustup target add "$TARGET"
fi
cargo build -p kernel --target "$TARGET"
QEMU="${QEMU:-/usr/bin/qemu}"
if [[ -x "$QEMU" ]]; then
  timeout 5s "$ROOT/scripts/run-qemu.sh" || true
else
  echo "QEMU not found at $QEMU; build only. Set QEMU to override."
fi
