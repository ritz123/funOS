#!/usr/bin/env bash
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"

LOG="$(mktemp)"
cleanup() { rm -f "$LOG"; }
trap cleanup EXIT

# Boot and observe automatic linux-compat selftest + shell handoff.
if ! timeout 14 ./scripts/run-qemu.sh >"$LOG" 2>&1; then
  # timeout is expected because QEMU keeps running; non-timeout failures are still visible in log checks.
  true
fi

required=(
  "running linux-compat syscall selftest..."
  "linux-compat selftest ok:"
  "exe='/bin/busybox'"
  "execve_ret=-38"
  "pipe_ret=0"
  "poll_ret=1"
  "sigpm_ret=0"
  "sigact_ret=0"
  "devzero_read=8"
  "devzero_first=0"
  "nanosleep_ret=0"
  "boot: entering BusyBox-compatible userspace shell"
  "BusyBox v1.36.0 (compat) built-in shell"
  "busybox sh>"
)

content="$(<"$LOG")"
for token in "${required[@]}"; do
  if [[ "$content" != *"$token"* ]]; then
    echo "linux-compat-test: missing expected token: $token" >&2
    echo "--- log ---" >&2
    sed -n '1,220p' "$LOG" >&2
    exit 1
  fi
done

echo "linux-compat-test: OK"
