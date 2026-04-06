#!/usr/bin/env bash
# Phase 4 CI: same static checks as phase 3 (builds kernel + user_lib).
# Runtime behavior (timer IPC, preempt) is validated in-guest under QEMU when available.
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"

"$ROOT/scripts/phase3-test.sh"
echo "phase4-test: OK (same artifacts as phase3; timer+preempt are guest-only)"
