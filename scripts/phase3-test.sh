#!/usr/bin/env bash
# Phase 3 CI: phase 2 checks + user_lib builds for bare metal.
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"

TARGET="${TARGET:-x86_64-unknown-none}"
if ! rustup target list --installed | grep -qx "$TARGET"; then
  rustup target add "$TARGET"
fi

"$ROOT/scripts/phase2-test.sh"
cargo build -p user_lib --target "$TARGET"

echo "phase3-test: OK (phase2 + user_lib for $TARGET)"
