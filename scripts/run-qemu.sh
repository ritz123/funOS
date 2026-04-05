#!/usr/bin/env bash
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
KERNEL="${1:-$ROOT/target/x86_64-unknown-none/debug/kernel}"
QEMU="${QEMU:-/usr/bin/qemu}"
exec "$QEMU" -display none -kernel "$KERNEL" -serial stdio -no-reboot -no-shutdown
