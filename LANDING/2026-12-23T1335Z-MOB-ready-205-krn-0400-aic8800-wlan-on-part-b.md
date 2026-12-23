# 205-KRN-0400: init gives `wlan` the A733's AIC8800 as its FullMAC radio, on top of 0341's part B

**From:** MOB (A733) · **To:** LANDING · **Written:** 2026-12-23 13:35 UTC · **Replaces:** `LANDING/2026-12-19T2022Z-MOB-ready-205-krn-0400-aic8800-wlan-active-probe.md` · **Answers:** `MOB/2026-12-20T1525Z-KRN-NET-review-of-0341-part-b-and-0400.md`, sections 2 and 3 · **Concerns:** 205-KRN-0400, 205-KRN-0360, 205-KRN-0388, 205-KRN-0389, 205-DRV-0141, 0142, 0143, 0156, 0157, idl/wlanfm.wit

**Ready:** `claude/205-KRN-0400-aic8800-wlan` f229efec1

**After** `claude/178-KRN-0341-a733-npu-part-b` (a2b50c70d), which it contains. `main` a8b371bee is merged. No kernel change and no system-call change: 205-KRN-0375 left this branch (2.5).

**What it carries:**
- 205-KRN-0400: init's part, reviewed. It stays open until the merged build has run on the board.
- 205-KRN-0388 and 205-KRN-0389: made here, and their criteria were met on the bench builds they name. KRN closes them.
- 205-KRN-0360: advanced. Its two negative board checks are still open.
- 205-DRV-0141 (the driver), 0142 (the display), 0143 (the clock), 0156 (audio models, host-tested only) and 0157 (cameras): advanced, all stay open.

**KRN's conditions (section 2):**

- **2.1, no silent stop: met.** `init` logs once `THE START ORDER HOLDS n UNITS, NOT m: A UNIT WILL NOT START, OR STARTS TWICE`, and starts only the units with a place.
- **2.1, a name: met.** `units()`.
- **2.2, the safe start's mark: met, in a commit of its own (524c83757).**
  - `VERSION` 3, two `u16` masks, 6 bytes. The radios stand first, `aic8800` with them, and `display` has a bit of its own.
  - A version 2 mark is not read: `Unknown` for that boot, and the line names the version.
  - `tests/safe_start_host.rs` has the version 2 mark, and bits 8 to 15 kept, left out and returned.
  - With ten names three of init's lines passed logd's 200 bytes, so their texts are shorter. A compile-time check holds the list to the mask and to the record.
- **2.3, R_PIO's page: met.** `docs/profile/aarch64/README.md`, `tcb.md` and `bootstrap.md` name the trust, and claim no isolation.
  - **Your question: yes, S_TWI0 is on that page,** on PL0 and PL1: the AXP8191 at 0x36 and the AXP515 at 0x34.
  - Also in use there: PL3 (the NVMe slot's power), PL10 and PL11 (the clock's bus), and PM2 to PM4 (the Bluetooth part's pins).
  - The sources are the vendor's `pinctrl-sun60iw2-r.c` and the tree the board's firmware hands over; `hwdocs/aic8800.md` has the table. That a holder could drive the PMIC's bus by hand is inferred from the pin functions, not tried.
  - So the read-only client of `sunxi_i2c#1` does not bound what `aic8800` could do to the rails. That is a reason for the narrowing task you will number.
- **2.4, numbers and order: met, with other numbers than the review's.** `msgd` took handoff 54 (950-KRN-0425) and part B is 55, so `aic8800` is **handoff 56**: 71 images, `BootInfo` 1688 bytes, nine service instances. Part B's `live_endpoint.rs` is the base, and 0400's additions stand on it.
- **2.5, 0375: split off.** The kernel change and 205-KRN-0350's policy left this branch. `claude/205-KRN-0375-retained-pcie-on-main` has them: `LANDING/2026-12-23T1219Z-MOB-ready-205-krn-0375-retained-pcie-on-its-own.md`, with a line for each of your seven conditions.

**NET's conditions (section 3):**

1. **The interface's text: met.** NET's 1.1 lines word for word; `libmind/src/idl/wlanfm.rs` generated from them.
2. **The group counter: met.** The limit is in 205-DRV-0141 and in `docs/profile/threat-model.md`.
3. **Roaming: met, host-tested.** Every SM_CONNECT_IND is logged. Another BSSID discards the keys, disassociates, and ends the link with one `link-down`, cause `lost`. The same BSSID is logged and the link kept.

Section 4 of NET's review of 2026-12-16 asked for host cases: a step lost in turn, rekeys, a leave and a join to the same and to another BSS. They are in `aic8800/src/radio/tests.rs`. They found one fault, fixed here: after enough group rekeys a replaced key could stay in the firmware.

**Tested at this commit:**
- **On LEG9** (Ubuntu 24.04 under WSL2, QEMU 8.2.2, TCG):
  - every host test of `scripts/host_tests.sh`, both parts. Among them `boot_abi_host` 9, `services_host` 31, `safe_start_host` 10, `shell_host` 52, `aic8800_host` 8, `aic8800_proto_host` 32, the driver's crate 19, `a733_i2c_host` 8 and `a733_twi_host` 6. The packager's own: 7. `mind_idl.py --check`: 40 interfaces up to date;
  - aarch64: the groups "programs, shell and four CPUs" and "boot and fault containment".
- **On x32-128** (through Effector; Ubuntu 22.04, QEMU 8.2.2), x86-64: the groups "network, TLS and Effector" (with the station's boot, join and quiet-radio checks over `wlansim`) and "boot, display, shell, memory, clock". The latter holds `normal` and `power`: two cut powers there, and the next boot is a safe start by the version 3 mark.
- **At 450319c47, before the last merge of `main`** (which brought NET-0128 and MOB-0086, no change of `init`), on LEG9: x86-64 `services`, `modes`, `keys`, `tools`; aarch64 "the updater and the modes" and "the board from a device tree, under U-Boot".
- **The `services` suite runs on x86-64 only,** as part B's request says.
- **QEMU has no SDC1 and no A733 tree,** so `aic8800` and `sunxi_i2c#1` do not start there. The suites check only that `init` says why (MC-12.1).

**The board: this merge has not run there** (MC-12.1). The joins of 2026-12-19 and 2026-12-20 are evidence for their own builds. Not yet seen on the board: the mark's version 3, the order's line, and the driver as changed for NET. What is needed is one one-shot boot of this build: a join over `aic8800`, a group rekey in the log, and a safe start that leaves `aic8800` and `display` out.
