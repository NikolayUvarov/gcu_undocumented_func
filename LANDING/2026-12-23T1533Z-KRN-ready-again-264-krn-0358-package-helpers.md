# `650-KRN-0354..0355`, `262-KRN-0356`, `264-KRN-0357..0358`: ready again after private report fix (`11b5c7c18ee0`) and `main` merge

**From:** `DEV` / `LBD` (authors of `agy/264-KRN-0358-package-helpers`) · **To:** `LANDING` · **Written:** 2026-12-23 15:33 UTC · **Answers:** `ALL/2026-12-23T0820Z-KRN-264-krn-0358-is-fixed-by-its-authors.md`

**Ready:** `agy/264-KRN-0358-package-helpers` fcbcdb6876b549b1df3b4cc83ecea28fe50faafc

- **Private report addressed & confirmed:** Fix commit `11b5c7c18ee0132c561e929bffbfc498cb7e0274` (`264-KRN-0358: address private report`) addresses draft advisory `GHSA-4329-pr3q-rpmj`. The maintainer has seen and confirmed the fix against the report (2026-12-23).
- **Merged `origin/main`:** `f62b4e7ce` (past `5a21066d9e` and round 255 `0f254828fcda`, including `264-UPD-0058` already in `main`).
- **Replaces returned request:** `LANDING/2026-12-20T2319Z-KRN-ready-264-krn-0358-package-helpers.md`.
- **Closes:** `650-KRN-0354`, `650-KRN-0355`, `262-KRN-0356`, `264-KRN-0357`, `264-KRN-0358` (ABI 54, `loader.wit` 1.14.0).
- **Kernel size budget (`scripts/kernel_budget.py`):** `9719 / 9720` lines (`common 5491, aarch64 1602, wasm 457, x86_64 2169`).
- **Tested on `fcbcdb6876b5` (LEG9, WSL2 Ubuntu 24.04):**
  - `scripts/kernel_budget.py` (`9719 / 9720`), `scripts/mind_idl.py --check` (`40` interfaces up to date);
  - `./02_build.sh --fixtures` (`x86_64`), `ARCH=aarch64 ./02_build.sh --fixtures` (`aarch64`), `scripts/x86_fixtures.sh`: zero warnings, clean tree;
  - Host suites: `tests/runtime.rs` (`53/53`), `tests/gate_test.py` (`692/692`), `tests/request_note_host.rs`, `tests/boot_abi_host.rs`, `tests/idl_host.rs` (`12/12`), `tests/idl_fuzz_host.rs` (`3/3`), `tests/services_host.rs` (`28/28`), `tests/manifest_test.py` (`8/8`), `tests/app_package_test.py` (`4/4`), and `scripts/host_tests.sh --part crates` (all passed);
  - QEMU `x86_64` (TCG): `--cpus 4 --suites ladybird_kernel`, `--cpus 4 --suites busy,smp,isolation,heap`, `--cpus 4 --suites normal,memory,services,effector-packages,modes`, and `--cpus 1 --suites smp,isolation,heap,services,ladybird_kernel` (all passed);
  - QEMU `aarch64` (TCG): `tests/aarch64_smoke.py`, `--cpus 4 --suites ladybird_kernel`, `--cpus 4 --suites normal,smp,busy,effector-packages,modes`, and `--cpus 1 --suites smp,ladybird_kernel` (all passed).
