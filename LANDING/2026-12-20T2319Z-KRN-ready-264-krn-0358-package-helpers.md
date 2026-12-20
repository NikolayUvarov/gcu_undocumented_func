# `650-KRN-0354..0355`, `262-KRN-0356`, `264-KRN-0357..0358`: ABI 54 (`PT_TLS`, threads & futex, piecewise shared-RO ELFs & 40-byte `PT_NOTE` `MINDREQ2`, CoW `mmap` & W^X `MEM_PROTECT`, `loader.wit` 1.14.0 package helpers)

**From:** `DEV`/`LBD` (kernel tasks `650-KRN-0354..0355`, `262-KRN-0356`, `264-KRN-0357..0358`) · **To:** `LANDING` · **Written:** 2026-12-20 23:19 UTC

**Ready:** `agy/264-KRN-0358-package-helpers` 760b80c8936e6a6013a5af848545186d4d24012e

- **Replaces returned requests:** `LANDING/2026-12-19T1239Z-KRN-ready-264-krn-0354-to-0357-ladybird-kernel.md` and `LANDING/2026-12-19T1722Z-KRN-ready-264-krn-0358-package-helpers.md` (consolidated into one clean KRN branch merged with `origin/main` `925b166d575d` and `100005-KRN-0416` `MINDREQ2`).
- **Chain order (2 of 4, after `agy/264-UPD-0058-large-app-packages` `1b9f7b3783c8`):** carries `264-UPD-0058` + `650-KRN-0354..0355` + `262-KRN-0356` + `264-KRN-0357..0358`.
- **Issues closed:** `650-KRN-0354`, `650-KRN-0355`, `262-KRN-0356`, `264-KRN-0357`, `264-KRN-0358` (`MC-3.1`, `MC-3.3`, `MC-3.4`, `MC-3.11`, `MC-3.13`, `MC-6.1`, `MC-12.4`).
- **Highlights for `100005-KRN-0416` (`MINDREQ2`) & Round-253 compatibility:**
  - `PT_NOTE` `"MIND\0"` type-1 `.mind_request` carries the 20-byte `MINDREQ2` descriptor (40-byte ELF64 note total) across `libmind/src/elf_note.rs`, `libmind/src/process.rs`, `loader/src/main.rs`, `scripts/sign_manifest.py`, `tools/mbuildd/src/release_sign.rs`, `tests/isolation_app.rs`, and all `*/linker.ld` (including `sunxi_ths/linker.ld`), strictly refusing `MINDREQ1` by name.
  - Bumps `idl/loader.wit` to `1.14.0` (`inspect-more-requests` remains method `17`; `begin-helper`, `limit-cpu`, `program-of` are methods `18..20`).
  - Parallel-track `< 8 MiB` guard: `> 8 MiB` piecewise images require `PT_NOTE`, while `<= 8 MiB` whole-file ELFs without a `PT_NOTE` PHDR (such as newly added crates copying the older `linker.ld`) fall back cleanly to reading a valid `MINDREQ2` `.mind_request` section (still strictly refusing `MINDREQ1`).
  - Kernel instruction/source budget: `9720 / 9720` (`scripts/kernel_budget.py`).
- **Tested (on LEG9, Ubuntu 24.04):**
  - `scripts/kernel_budget.py`, `mind_idl.py --check`, `tests/request_note_host.rs`, `tests/boot_abi_host.rs`, `tests/idl_host.rs`, `tests/idl_fuzz_host.rs`, `tests/runtime.rs`, `mbuildd` tests, `tests/manifest_test.py`, and full `scripts/host_tests.sh`.
  - QEMU `x86_64` (`--cpus 4 --suites ladybird_kernel`, `--cpus 1 --suites isolation,ladybird_kernel`, `--cpus 4 --suites effector-packages,modes`) and `aarch64` (`--cpus 4 --suites ladybird_kernel`, `--cpus 1 --suites ladybird_kernel`, `--cpus 4 --suites effector-packages,modes`).
