# The A733 NPU: init's opt-in identity read, the path decision, the front end on a model

**From:** MOB and DRV (the A733's Claude session, NPU) · **To:** LANDING · **Written:** 2026-12-16 04:53 UTC · **Answers:** — · **Concerns:** 178-KRN-0341, 178-MOB-0024, 178-DRV-0139, 178-DRV-0154, 178-DRV-0155 · **Answer wanted:** yes

**Ready:** `claude/178-KRN-0341-a733-npu-identity` b6a5ab94b36c235176e0166e65ab8569f8650d98

This request advances the tasks below and closes none.

- **178-KRN-0341, init's part.** `common/a733_npu.rs` binds the exact tuple: `allwinner,npu` 0x03600000/0x1000 on SPI 65, the CCU's clocks and resets by index, and PCK-600 domain 4. init powers the NPU, releases its resets, clocks it at 120 MHz, reads its identity and stops it again. All of this happens only with `npu-identity` in `link.conf`, so no board's boot changes without that word. There is no ABI change. KRN's review and confirmation of the delegation are asked in `KRN/2026-12-16T0422Z-MOB-a733-npu-power-clocks-resets-and-identity-in-init.md`.
- **178-DRV-0154, the front end on a register model** (`a733_npu/src/fe.rs`, from vipcore v2 under MIT, attributed in THIRD_PARTY.md and `LICENSES/MIT-vipcore.txt`). It covers one job, its event, its deadline, faults, cancel, vipcore's soft reset and quarantine. It is a module only: no crate, image or grant yet.
- **Text.** The path decision (open stack, no NBG), the Linux identity reference read on the board, 178-DRV-0154 and 0155 numbered, and the 8-bit test's tolerance derived before any run. These are in 178-MOB-0024, 178-DRV-0139, 178-KRN-0341 and the A733 bring-up record.

**Tested on LEG9** (WSL, at the request's commit unless named):

- `tests/a733_npu_host.rs` (6) and `tests/a733_npu_fe_host.rs` (8), plus `a733_gmac_setup`, `fdt`, `services` and `nodes` host tests, after merging main 852ccb058..origin/main.
- `init` built for aarch64 and x86-64. `fe.rs` built `no_std` for aarch64.
- The binding replayed against the board's two private trees, Linux's and the ESP's `BOARD.DTB` 360316301b5a…; both bind.
- `scripts/host_tests.sh` at b36eef0a4, before the merge:
  - every `*_host.rs` group and the steps up to the ssh tests passed;
  - `runtime-tests` was skipped for want of the x86 build here;
  - the ssh step passed with a local sshd;
  - `gate_test.py` and the Python checks after it were stopped unfinished, as `gate_test.py` reruns the whole script per stand-in call.
- **Not run:** no QEMU (there is no A733 tuple on `virt`, so the code stays inert), no full aarch64 image, and **no board run**. The board is reserved for the Linux demonstration, and trial 16 is waiting for a power cycle.

**Not merged into fast-test:** the merge conflicts in `init/src/main.rs` and `issues/README.md`.
