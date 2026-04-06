#!/usr/bin/env bash
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"
"$ROOT/scripts/phase4-test.sh"
if command -v qemu-system-x86_64 >/dev/null 2>&1 || [[ -x /usr/bin/qemu-system-x86_64 ]] || [[ -x /usr/bin/qemu ]]; then
  timeout 5s "$ROOT/scripts/run-qemu.sh" || true
  "$ROOT/scripts/linux-compat-test.sh"
  "$ROOT/scripts/linux-execve-user-test.sh"
else
  echo "qemu-system-x86_64 not found; skipping guest smoke."
fi
