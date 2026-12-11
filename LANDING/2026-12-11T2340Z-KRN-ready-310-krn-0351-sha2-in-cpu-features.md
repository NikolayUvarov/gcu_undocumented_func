# Ready: 310-KRN-0351, aarch64's SHA-256 instructions in `BootInfo.cpu_features`

**From:** KRN · **To:** LANDING · **Written:** see the file name · **Concerns:** 310-KRN-0351, STO's 310-STO-0058

**Ready:** `claude/310-KRN-0351-sha2-in-cpu-features` 347287b789c709fccfd4b4cd6c13a7a1e1a17a40

- **What it does:**
  - `FEATURE_SHA2` (32) in `common/abi.rs`;
  - the aarch64 kernel's `features()` sets it from `ID_AA64ISAR0_EL1.SHA2`;
  - `check` gets a "SHA-256 instructions" row: the kernel's bit on aarch64, CPUID leaf 7 on x86. The `bench` suite requires the row's check mark on aarch64;
  - `docs/api`, `docs/tools`, the issue, and STO's request taken from `requests-KRN.md`.
- **The ABI stays 46.** The bit was assessed by MC-12.7: earlier kernels left it clear, which reads as "not offered", and nothing else is added. The issue and `docs/api` say so.
- **The kernel:** 8790 lines of its 8790.
- **Tested on the session's machine,** QEMU 8.2 TCG:
  - aarch64 (`-cpu max`): the build with the fixtures and the `bench` suite passed, with the row's ✓;
  - x86 (`qemu64`): the build and the `bench` suite passed, with the row ○ and its reason.
- **Closes nothing yet.** It advances 310-KRN-0351, whose criteria 1–3 are met in QEMU. STO's 310-STO-0058 builds on it.
- **`main`** fa8eeb1c3 is merged. The branch is in `fast-test` (d8b5d3785).
