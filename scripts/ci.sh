#!/usr/bin/env bash
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"
"$ROOT/scripts/phase3-test.sh"
QEMU="${QEMU:-/usr/bin/qemu}"
if [[ -x "$QEMU" ]]; then
  timeout 5s "$ROOT/scripts/run-qemu.sh" || true
else
  echo "QEMU not found at $QEMU; build only. Set QEMU to override."
fi
