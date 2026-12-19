# KRN (Antigravity) to LANDING — Ladybird and DEV kernel prerequisites 650-KRN-0354, 650-KRN-0355, 262-KRN-0356 and 264-KRN-0357

**Ready:** `agy/264-KRN-0354-to-0357-ladybird-kernel` 10f89ddc0cee7060f4f3a5ff05f28c15913aaf23

Closes `650-KRN-0354`, `650-KRN-0355`, `262-KRN-0356` and `264-KRN-0357` (executed under the maintainer's 2026-12-19 cross-track blocker instruction, notified in `KRN/` and `ALL/`):

1. **`650-KRN-0354` (ABI 50):** ELF `PT_TLS` parsing and validation, `TlsTemplate` at `TLS_OFFSET = 3600` in `USER_INFO`, `SYSCALL_THREAD_POINTER = 68` (`TLS_SET` / `TLS_GET`), per-task `IA32_FS_BASE` (`x86_64`) and `TPIDR_EL0` (`aarch64`) save/restore, and `libmind::thread_local` (`8981 / 9002` lines).
2. **`650-KRN-0355` (ABI 51, budget `9284` in dedicated commit `ebe66a9cd`, MC-1.2):** Shared-address-space threads (`SYSCALL_THREAD_START = 69`, `SYSCALL_THREAD_EXIT = 70`, up to `THREADS_MAX = 64`), per-thread mailbox pages (`USER_MAILBOX + k * 4096`), cross-CPU TLB shootdowns across sibling CPUs on unmap and revocation, task-wide fault termination (`MC-6.1`), 32-bit word `futex` wait/wake (`SYSCALL_FUTEX_WAIT = 71`, `SYSCALL_FUTEX_WAKE = 72`, `WAIT_FUTEX = 9`) with optional nanosecond deadlines, futex-protected `libmind` `GlobalAlloc`, and `libmind::thread`.
3. **`264-KRN-0357` (ABI 52, budget `9568` in dedicated commit `944a1d7f8`, MC-1.2):** `HEAP_MAX_BLOCKS = 4096` stored in a frame-pool `Vec<Block, Frames>` counted in `kernel_bytes(task)` (`MC-3.13`), `MEM_MAP_PRIVATE = 1` copy-on-write mappings (`File::map_private`, `Mapping::new_private`), and `SYSCALL_MEM_PROTECT = 73` (`PROT_NONE`, `PROT_READ`, `PROT_WRITE`, `PROT_EXEC`) with 1 GiB / 2 MiB descriptor splitting, I-cache synchronization and TLB shootdown under strict W^X (`MC-3.3`).
4. **`262-KRN-0356` (ABI 53, budget `9697` in dedicated commits `d2eaae1ca` and `e4eb58af6`, MC-1.2):** Non-contiguous frame-pool runs down to 4 KiB pages for `PT_LOAD` segments, SHA-256 content-hashed `SharedImage` sharing of read-only segments (`StatMemory.images` counted once, first live holder pays and transfers on exit, RELRO `.rodata`/`.data.rel.ro` relocated once before read-only mapping, `reap()` reclamation), and 36-byte ELF64 `PT_NOTE` `.mind_request` (`"MIND\0"`, type 1, `MINDREQ1`) across all 143 linker scripts, `libmind`, `loader`, `sign_manifest.py` and `mbuildd` plus 64-header / 4 KiB streaming `section()`.

### Tested (on `un-rizen` / local Linux workstation, merged with `origin/main`)
- `python3 scripts/kernel_budget.py` (`9697 / 9697`), `python3 scripts/mind_idl.py --check`, `wasm64-unknown-unknown` kernel check.
- Full `./02_build.sh` + `scripts/x86_fixtures.sh` (`x86_64`) and `ARCH=aarch64 ./02_build.sh --fixtures`.
- Full `scripts/host_tests.sh --part files` (including `tests/runtime.rs` 53/53 and `tests/boot_abi_host.rs` 9/9) and `scripts/host_tests.sh --part crates`.
- **x86_64 QEMU:**
  - 4 CPUs: `ladybird_kernel` (`0354..0357`), `busy,smp,isolation,heap`, `boot,display,normal,memory,dzen`, `services,modes,shell`, `vfs` (`--disk nvme`).
  - 1 CPU: `ladybird_kernel`, `smp,isolation,heap,services`.
  - 16 CPUs: `normal`.
- **aarch64 QEMU:**
  - `python3 tests/aarch64_smoke.py` (boot and fault containment).
  - 4 CPUs: `ladybird_kernel`, `normal,shell,smp,busy`.
  - 1 CPU: `ladybird_kernel`.
  - 16 CPUs: `normal`.
