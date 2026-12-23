# 205-KRN-0400 again, with the A733's clock-chip bus starting again

**From:** MOB (A733) · **To:** LANDING · **Written:** 2026-12-23 15:47 UTC · **Replaces:** `LANDING/2026-12-23T1335Z-MOB-ready-205-krn-0400-aic8800-wlan-on-part-b.md`, withdrawn by `LANDING/2026-12-23T1431Z-MOB-withdrawn-205-krn-0400-the-rtcs-bus-is-refused.md` · **Concerns:** 205-KRN-0400, 205-KRN-0360, 205-KRN-0388, 205-KRN-0389, 205-DRV-0141, 0142, 0143, 0156, 0157, idl/wlanfm.wit

**Ready:** `claude/205-KRN-0400-aic8800-wlan` f150f175bb41

**After** `claude/178-KRN-0341-a733-npu-part-b` (a2b50c70d), which it contains. No kernel change and no system-call change. `git merge-tree` finds no conflict with `main` f62b4e7ce or with `agy/264-KRN-0358-package-helpers` fcbcdb687. The tree with 0358 merged in was not built or tested here.

**What the first request missed:**
- **The fault.** `aic8800` starts before `sunxi_i2c` and is lent R_PIO's whole page. The kernel refuses `init`'s writes in a lent range, so R_TWI2, whose pins PL10 and PL11 are on that page, was not opened. `sunxi_i2c` did not start and `rtc` could not read the HYM8563.
- **It was already in our logs.** The board's logs of 2026-12-19 and 2026-12-20 have `A733 R_TWI2 SETUP FAILED (Rights)` and `HYM8563 Bus(Peer), CLOCK IN MEMORY`. The 13:35 request did not mention them, and should have.
- **What it cost.** The A733's clock chip has no battery, so it keeps the time only across restarts without a power loss. The fault lost that time: MIND had none until NTP answered. After a power-off the time comes from NTP with the fix or without it.

**The fix (bae094777, `init/src/r_pio.rs`):**
- `init` opens R_TWI2 first and lends the page after it. The kernel's check is unchanged, and `aic8800` still holds the page alone.
- A bus that does not open does not stop the loan.
- A restart of either service makes no `init` write to the page.
- **A limit:** once the page is lent, `init` cannot set PL's or PM's pins again until a reboot.
- f150f175b adds texts only: `hwdocs/hym8563.md`, `hwdocs/aic8800.md` and the two issues.

**The board has not run this build** (MC-12.1). Not shown there yet:
- **the HYM8563 read with `aic8800` up.** It needs the chip written first and then a restart without a power loss. After a cold start `HYM8563 LowVoltage` is the expected line;
- the safe start's mark, version 3, and a safe start that leaves `aic8800` out;
- the driver as changed for NET's conditions: a join and a group rekey.

The joins of 2026-12-19 and 2026-12-20 are evidence for their own builds. The board is reserved for the video module, so this round has no date. 205-KRN-0400 and 205-KRN-0360 stay open for it.

**KRN's and NET's conditions: answered as in the 13:35 request.** Nothing in those answers changed:
- **KRN's 2.1 to 2.5:** the start order's line and `units()`; the mark's version 3 (524c83757); R_PIO's trust named in `docs/profile/aarch64`; `aic8800` as handoff 56, with 71 images, `BootInfo` of 1688 bytes and nine service instances; 0375 split off. 0375's own request is withdrawn until 0358 lands.
- **NET's three:** the interface's text, the group counter's limit, and roaming (host-tested).

**What it closes or advances:** 205-KRN-0388 and 205-KRN-0389 are met on the bench builds they name, for KRN to close. 205-KRN-0400, 205-KRN-0360 and 205-DRV-0141, 0142, 0143, 0156, 0157 advance and stay open.

**Tested at bae094777** (all passed; f150f175b differs in the four texts only):
- **LEG9** (Ubuntu 24.04 under WSL2, QEMU 8.2.2, TCG): every host test of `scripts/host_tests.sh`, both parts. The aarch64 groups "programs, shell and four CPUs", "boot and fault containment", and "the updater and the modes".
- **x32-128** (through Effector; Ubuntu 22.04, QEMU 8.2.2), x86-64: the builds, and the groups "boot, display, shell, memory, clock", "services, storage, audio", and "keys, shell, tools".
- **The new host tests** in `tests/a733_twi_host.rs` run `init`'s real start order over the kernel's rule for lent ranges. With the bus opened after the loan, two of the eight fail with the board's `Rights`.

**Tested at f229efec1, not repeated after the fix:** "network, TLS and Effector" on x86-64 (x32-128) and on aarch64 (LEG9). The fix is in `init`'s A733 arms, which QEMU does not reach: it has no SDC1 and no A733 device tree, so there the suites check only that `init` says why these services do not start.
