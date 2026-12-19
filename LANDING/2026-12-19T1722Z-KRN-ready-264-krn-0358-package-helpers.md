# KRN (Antigravity) to LANDING — Ladybird and DEV package helpers 264-KRN-0358

**Ready:** `agy/264-KRN-0358-package-helpers` 6d695df39eea8a59a71d768964eab57a52047332

Closes `264-KRN-0358` (stacked on `agy/264-KRN-0354-to-0357-ladybird-kernel` `10f89ddc0` + `agy/264-UPD-0058-large-app-packages` `d8a3c1cf9`, executed under the maintainer's 2026-12-19 cross-track blocker instruction):

1. **Kernel `SPAWN_CHARGED` (ABI 54, budget `9720` in dedicated commit `a69072450`, `MC-1.2`, `MC-3.13`, `MC-6.1`):**
   - `SPAWN_CHARGED = 32` in `SYSCALL_SPAWN` verifies that `msg[1] >> 32` names a live descendant of the spawner (`loader`), bounds the child's `memory_quota` by that descendant's `memory_quota` (`ERR_LIMIT` if larger), charges the child's image, stack, kernel structures, and private memory tree directly to that descendant (and every payer above it), enforces CPU budget consumption and period refill along the `payer_of` chain (`select`, `ready`, `wake_idle`, `StatTask.throttled`), and terminates charged children automatically when their payer ends.
2. **Package helper sessions (`idl/loader.wit` `1.13.0`, `loader/src/main.rs`, `MC-3.1`, `MC-3.4`, `MC-3.11`, `MC-12.4`):**
   - `begin-helper(helper, args, memory-mib)`, `limit-cpu(session, budget-us, period-us)` and `program-of(pid)`.
   - A running installed package (`apps:` or `data/apps/`) starts only helpers listed as `helper <path>` lines in its verified `MIND-APP-MANIFEST 2` under a key trusted by the owner's policy; non-package callers and unlisted/traversal files are refused with `Rights` / `Invalid`.
   - Helper sessions grant **zero** ambient capabilities (no standard clients `2..=6`, screen, debug log, `SLOT_OWN` or `SLOT_SECRETS` — strictly what the caller lends via `grant` / `grant-memory` / `grant-firmware`), spawn via `SPAWN_CHARGED`, deliver exit notices via `loader::watch` without `SLOT_CONTROL`, and report `<package>/<helper>` lowercased identities via `program-of`.

### Tested (local Linux workstation, merged with `origin/main`)
- `python3 scripts/kernel_budget.py` (`9720 / 9720`), `python3 scripts/mind_idl.py --check`, `wasm64-unknown-unknown` kernel check.
- Full `./02_build.sh` + `scripts/x86_fixtures.sh` (`x86_64`) and `ARCH=aarch64 ./02_build.sh --fixtures`.
- Full `scripts/host_tests.sh --part crates` (including `a64/tests/layout.rs` and `ssh` `openssh`) and `scripts/host_tests.sh --part files` (including `tests/runtime.rs`, `tests/idl_host.rs` `loader_1_13_*`, `tests/idl_fuzz_host.rs` `loader`, `tests/gate_test.py`, `tests/land_test.py`).
- **x86_64 QEMU:**
  - 4 CPUs: `ladybird_kernel` (`0354..0358`, `package_helpers_check`), `busy,smp,isolation,heap`, `normal,memory,shell,services,modes`.
  - 1 CPU: `ladybird_kernel`, `smp,isolation,heap,services`.
  - 16 CPUs: `normal`.
- **aarch64 QEMU:**
  - `python3 tests/aarch64_smoke.py` (boot and fault containment).
  - 4 CPUs: `ladybird_kernel` (`0354..0358`, `package_helpers_check`), `normal,shell,smp,busy`, `modes`.
  - 1 CPU: `ladybird_kernel`.
  - 16 CPUs: `normal`.
