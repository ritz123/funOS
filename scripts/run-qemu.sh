#!/usr/bin/env bash
# Run the kernel in QEMU. Default: GRUB Multiboot2 ISO (ELF64 works; plain -kernel does not on many QEMU builds).
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"

TARGET="${TARGET:-x86_64-unknown-none}"
KERNEL="${1:-$ROOT/target/$TARGET/debug/kernel}"
ISO="$ROOT/target/os-boot.iso"
STAGE="$ROOT/target/grub_isofiles"
INITRAMFS="$ROOT/target/initramfs.cpio"
AUTO_BUILD="${OS_QEMU_AUTO_BUILD:-1}"

if [[ "$AUTO_BUILD" == "1" ]]; then
  echo "os: building kernel (target=$TARGET)..." >&2
  cargo build -p kernel --target "$TARGET"
  if ! "$ROOT/scripts/build-initramfs.sh" "$INITRAMFS" >/dev/null 2>&1; then
    echo "os: initramfs build failed, using empty placeholder module" >&2
    : > "$INITRAMFS"
  fi
fi

if command -v qemu-system-x86_64 >/dev/null 2>&1; then
  QEMU="${QEMU:-qemu-system-x86_64}"
else
  QEMU="${QEMU:-/usr/bin/qemu-system-x86_64}"
fi

BOOT_MODE="${OS_QEMU_BOOT:-iso}"
QEMU_DISPLAY="${OS_QEMU_DISPLAY:-none}"

mkrescue_bin=""
if command -v grub2-mkrescue >/dev/null 2>&1; then
  mkrescue_bin=grub2-mkrescue
elif command -v grub-mkrescue >/dev/null 2>&1; then
  mkrescue_bin=grub-mkrescue
fi

if [[ "$BOOT_MODE" == "iso" ]] && [[ -n "$mkrescue_bin" ]] && command -v xorriso >/dev/null 2>&1; then
  if [[ ! -f "$KERNEL" ]]; then
    echo "Kernel missing: $KERNEL — run: cargo build -p kernel --target $TARGET" >&2
    exit 1
  fi
  if [[ ! -f "$INITRAMFS" ]]; then
    : > "$INITRAMFS"
  fi
  mkdir -p "$STAGE/boot/grub"
  cp "$ROOT/boot/grub/grub.cfg" "$STAGE/boot/grub/grub.cfg"
  cp "$KERNEL" "$STAGE/boot/kernel"
  cp "$INITRAMFS" "$STAGE/boot/initramfs.cpio"
  if [[ ! -f "$ISO" ]] || [[ "$KERNEL" -nt "$ISO" ]] || [[ "$ROOT/boot/grub/grub.cfg" -nt "$ISO" ]]; then
    _grub_log="$(mktemp)"
    if ! "$mkrescue_bin" -o "$ISO" "$STAGE" >"$_grub_log" 2>&1; then
      cat "$_grub_log" >&2
      rm -f "$_grub_log"
      exit 1
    fi
    rm -f "$_grub_log"
  fi
  exec "$QEMU" -display "$QEMU_DISPLAY" -machine pc -cdrom "$ISO" -boot order=d -serial stdio -no-reboot -no-shutdown
fi

if [[ "$BOOT_MODE" == "iso" ]]; then
  echo "os: grub-mkrescue/xorriso not found — falling back to -kernel (ELF64 Multiboot often fails on QEMU 6.x)." >&2
  echo "os: Install grub + xorriso, or set OS_QEMU_BOOT=kernel to silence this. See README." >&2
fi

if [[ ! -f "$KERNEL" ]]; then
  echo "Kernel missing: $KERNEL — run: cargo build -p kernel --target $TARGET" >&2
  exit 1
fi
exec "$QEMU" -display "$QEMU_DISPLAY" -machine pc -kernel "$KERNEL" -serial stdio -no-reboot -no-shutdown
