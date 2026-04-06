---
name: BusyBox compatibility roadmap
overview: Big-bang execution plan to run unmodified BusyBox quickly by merging all major kernel/userland compatibility work into one integrated delivery train, accepting temporary breakage for maximum speed.
todos:
  - id: parallel-workstreams
    content: Run ABI, process/ELF, FS/FD, and TTY workstreams in parallel with daily integration.
    status: pending
  - id: syscall-surface
    content: Implement Linux x86_64 syscall entry and the minimum BusyBox-critical syscall surface quickly.
    status: pending
  - id: process-elf-fd
    content: Deliver process model, ELF loader, and per-process FD table in the same integration window.
    status: pending
  - id: vfs-devfs-initramfs
    content: Deliver VFS, devfs, and initramfs with /bin/busybox and /dev/console in one drop.
    status: pending
  - id: shell-critical-runtime
    content: Implement tty/termios essentials plus fork/exec/wait and baseline signal behavior for BusyBox sh.
    status: pending
  - id: harden-and-cutover
    content: Run applet matrix, close top blockers, and switch default boot mode to linux_compat once shell is stable.
    status: pending
isProject: false
---

# BusyBox Big-Bang Plan (Single Merged Phase)

## Target Outcome
Run an **unmodified upstream BusyBox ELF** as PID 1 with an interactive BusyBox `sh` on serial, using a Linux-compatible syscall/process/FS/TTY stack delivered in one aggressive release train.

## Chosen Strategy
- **Scope:** single merged mega phase (no staged handoffs).
- **Risk mode:** maximum speed, temporary breakage acceptable.
- **Execution model:** parallel implementation streams + daily integration.

## Current Baseline (Key Gaps)
- Custom `int 0x80` ABI only (`abi/src/lib.rs`, `kernel/src/syscall/raw.rs`) and no Linux syscall table.
- No generic user ELF loader (only in-image ring-3 demo paths).
- No process model (`fork/exec/wait`), no file descriptor layer, no VFS/filesystem.
- No `/dev/tty` termios-compatible device model for userspace shells.

## Architecture Direction
Implement a **Linux-compatible userspace execution path** (x86_64 syscall ABI + ELF loader + VFS + minimal device/filesystem + process scheduler), while keeping current educational demo paths behind feature flags.

```mermaid
flowchart LR
  bootPath[BootAndInit] --> kernelCore[KernelCore]
  kernelCore --> linuxAbi[LinuxSyscallAbi]
  linuxAbi --> procModel[ProcessAndFdModel]
  procModel --> elfLoader[UserElfLoader]
  procModel --> vfsLayer[VfsAndDevFs]
  vfsLayer --> rootFs[InitramfsRootFs]
  elfLoader --> pid1[BusyBoxPid1]
  rootFs --> pid1
  pid1 --> interactiveShell[InteractiveBusyBoxShell]
```

## Mega-Phase Plan (Parallel Workstreams)

### Workstream A: Linux ABI syscall ingress/egress
- Add `syscall/sysret` entry path and Linux x86_64 register ABI (`rax,rdi,rsi,rdx,r10,r8,r9`).
- Keep `int 0x80` only as optional legacy fallback.
- Implement BusyBox-critical syscall set first, then expand fast:
  - `read`, `write`, `openat`, `close`, `newfstatat`, `fstat`, `lseek`,
  - `mmap`, `munmap`, `brk`,
  - `ioctl` (tty-focused),
  - `getpid`, `getppid`, `uname`, `clock_gettime`,
  - `rt_sigaction`, `rt_sigprocmask`, `rt_sigreturn`,
  - `fork/clone` baseline, `execve`, `wait4`, `exit_group`.

### Workstream B: Process model + VM + ELF loader
- Replace fixed demo user frames with generic `Process`/`Thread`.
- Activate per-process address spaces (`CR3` switching) and user stack/argv/envp setup.
- Implement ELF64 loader (`PT_LOAD`, permissions, entry transfer).
- Boot PID 1 via `execve("/bin/busybox", ["sh"], envp)`.

### Workstream C: FD layer + VFS + initramfs + devfs
- Introduce per-process FD tables and kernel file objects.
- Implement minimal VFS operations required by BusyBox shell/app applets:
  - path lookup, `openat`, `read`, `write`, `getdents64`, `fstat`, `lseek`.
- Add initramfs mount as rootfs with BusyBox binary and basic directory tree.
- Add devfs essentials: `/dev/console`, `/dev/tty`, `/dev/null`, `/dev/zero`.

### Workstream D: TTY/termios + shell runtime semantics
- Add line discipline and tty ioctl subset required by BusyBox `sh`.
- Implement `dup*`, `pipe2`, `poll/ppoll` baseline to unblock shell scripts and pipelines.
- Add minimal signal default actions and delivery points to support process control.

## Integration Cadence (Accelerated)
- Daily kernel integration branch merge for all workstreams.
- Nightly QEMU boot + BusyBox smoke.
- Breakage is allowed during day cycles; nightly must at least reach user mode and exec test ELF.

## Deliverable Gates (Single Release Train)
- Gate 1: static user ELF `hello` + `exit` runs under Linux syscall ABI.
- Gate 2: BusyBox binary starts and prints usage text.
- Gate 3: BusyBox `sh` gets interactive prompt on serial.
- Gate 4: applet matrix subset passes (`echo`, `ls`, `cat`, `mkdir`, `sh -c`, pipelines).
- Gate 5: linux_compat becomes default boot path; demo mode remains behind flag.

## Build/Tooling Plan
- Add reproducible userland build path for static BusyBox + initramfs image creation.
- Extend scripts:
  - `scripts/build-initramfs.sh`
  - `scripts/run-qemu.sh` selects `demo` vs `linux_compat`
  - CI smoke for BusyBox boot and command execution.

## Risks and Mitigations
- **Integration churn risk (high):** use strict daily integration and quick rollback toggles.
- **ABI mismatch risk (high):** maintain one authoritative syscall mapping table and syscall trace logs.
- **Kernel instability risk (accepted):** keep panic/trap diagnostics and preserve `demo` mode for recovery.
- **Feature creep risk:** defer dynamic linking, networking, and non-essential applets until shell gates pass.

## Primary File Targets
- [`/mnt/share/bisarkar/Fun/os/kernel/src/main.rs`](/mnt/share/bisarkar/Fun/os/kernel/src/main.rs)
- [`/mnt/share/bisarkar/Fun/os/kernel/src/task/mod.rs`](/mnt/share/bisarkar/Fun/os/kernel/src/task/mod.rs)
- [`/mnt/share/bisarkar/Fun/os/kernel/src/mm/paging.rs`](/mnt/share/bisarkar/Fun/os/kernel/src/mm/paging.rs)
- [`/mnt/share/bisarkar/Fun/os/kernel/src/syscall/mod.rs`](/mnt/share/bisarkar/Fun/os/kernel/src/syscall/mod.rs)
- [`/mnt/share/bisarkar/Fun/os/kernel/src/syscall/raw.rs`](/mnt/share/bisarkar/Fun/os/kernel/src/syscall/raw.rs)
- New modules: `kernel/src/syscall/linux_x86_64.rs`, `kernel/src/proc/*`, `kernel/src/elf/*`, `kernel/src/fs/*`
- [`/mnt/share/bisarkar/Fun/os/scripts/run-qemu.sh`](/mnt/share/bisarkar/Fun/os/scripts/run-qemu.sh)
