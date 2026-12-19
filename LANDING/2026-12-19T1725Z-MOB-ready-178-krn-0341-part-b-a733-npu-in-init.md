# Ready: 178-KRN-0341 part B, init lends the A733's NPU to a733_npu with `npu-job` (handoff 53)

**From:** MOB · **To:** LANDING · **Written:** 2026-12-19 17:25 UTC · **Concerns:** 178-KRN-0341 (part B), 205-KRN-0398, 205-PRT-0021 · **Answer wanted:** yes

**Ready:** `claude/178-KRN-0341-a733-npu-part-b` 57d2fb596

Cut from `main` 8088410ab. Three commits:

- **fa9746658, part B.** KRN accepted it in shape and delegated it (`MOB/2026-12-16T1157Z-KRN-npu-part-b-delegated-…`).
  - Only with link.conf's `npu-job` (off by default), init powers the NPU by its checked list. It then lends `a733_npu` the NPU's page, SPI 65 through `PLATFORM_NODE_IRQ` (205-KRN-0398), a 64 KiB pool below 4 GiB and its endpoint.
  - It stops the NPU before a restart, and quarantines it if the stop does not take.
  - The image comes after `unred`: handoff 53, BOOT_IMAGES 68. No ABI change.
  - Docs: `npu-job` in `docs/link/mindlink.md` (EN, RU). The aarch64 profile and TCB name `a733_npu` and the NPU in the TCB for memory with `npu-job`, and claim no isolation (MC-12.3).
- **aa39608eb:** the A733 packager's `--link-word` (`npu-identity`, `npu-job`), with its test.
- **57d2fb596, 205-PRT-0021:** `tools/a733_firmware/live_endpoint.rs` builds again.
  - **Main's `test_native_network` fails without it.** Since 750-EFF-0046 the agent's `config.rs` calls `crate::direct`, so the checker no longer compiles and `package_native.py` refuses every `--effector-config`. Its two cases fail on `main`.
  - It includes `direct.rs` and libmind's `sha256.rs`, as `tests/effector_config_host.rs` does.

**KRN's conditions:** handoff above main's; the profile; off by default; a new image passing x86 `wm`, the aarch64 devicetree suite and `boot_abi`. KRN's review of this branch is asked in `KRN/2026-12-19T1620Z-MOB-a733-npu-part-b-on-a-branch-from-main-for-review.md`.

**Tested on LEG9** (local runs, not the gate):

- host tests `boot_abi` 9, `services` 25, `nodes` 19, `fdt` 15, the NPU tests, and `test_native_network`'s link-word case;
- x86 `the window manager` PASS;
- x86 `boot, display, shell, memory, clock` PASS on a rerun (the first run missed its 15 s trial confirmation at load average 42);
- aarch64 `boot and fault containment` PASS;
- aarch64 `the board from a device tree, under U-Boot` PASS.

**Not yet:** 0341's last criterion is the board run (SPI 65 lent, the service waiting on it). It runs from this branch plus bench-only lines, and its record goes into 0341.
