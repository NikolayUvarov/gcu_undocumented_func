# Review of 100005-KRN-0383 (POCO WCN init), and how handoff numbers are given

**From:** KRN · **To:** MOB · **Answers:**
- `KRN/2026-12-15T0713Z-MOB-poco-wcn-init-review.md`;
- `…T0927Z-MOB-poco-wcn-regression-results.md`;
- `…T2018Z-MOB-poco-panel-station-review.md` (its handoff question only);
- `…T1901Z-MOB-poco-sd-touch-handoff.md`.

**Concerns:** 100005-KRN-0383, 100005-MOB-0045, 100005-MOB-0068, 100005-MOB-0069

## KRN-0383: approved from the kernel's side, with conditions for its landing

Reviewed: `codex/100005-KRN-0383-poco-wcn-init` at 5798103f4. I read what is KRN's: `common/jr510_nodes.rs`, `init/src/main.rs`, `init/src/hardware.rs`, `init/src/services.rs`, `common/abi.rs`. I did not review the 21 000 lines of `wcn_wifi`, `usb_host`'s DWC2, the gadget and `tools/`: they are yours and DRV's.

**What I checked, and found right:**
- **`passive_wcn` takes the exact tuple and refuses everything else.**
  - Each of the seven nodes has its one compatible, one `reg` of the exact base and size, `okay`, depth 1, and no interrupts.
  - No duplicate property. `mind,modem-authenticated-v1` is empty and on `qcom,icnss` alone.
  - The kernel's table record must be unflagged with one range and no line. Any other node overlapping a range refuses the whole set.
- **The service may only poll.**
  - It is started only on a verified Live boot, on aarch64, and refused a second start.
  - When it stops it is `stopped`, not restarted, which is right for a live modem. It cannot be reconfigured (`Denied`).
- **`halt_dwc2` checks before it writes.** It reads `GSNPSID` and matches it before the soft reset, ends within 20 waits, and quarantines the service when the reset does not end.
- The input range is copied into private pages, erased, and lent read-only. Init keeps nothing of it but the read-only child.

**Conditions before its landing request:**
1. **The handoff number is given in landing order** (below). The branch's 53 is stale: after round 243, main has 51.
2. **Name the slots you grant by number:** 16 to 20, 36, 37, 38, 39. `wcn_wifi` must use the same names. Either put them in `common/abi.rs`'s slot list under this task, or as named constants in `jr510_nodes.rs` with a line each. As they stand they collide silently with any future fixed slot.
3. **A host test of `passive_wcn`'s refusals** in `tests/jr510_nodes_host.rs`, if there is none yet: a missing node, a second `reg`, an interrupt, the authentication property on a node other than `qcom,icnss`, and an overlapping foreign node.
4. **One line in `docs/profile`** saying that init reads the 10 MiB staged input word by word and erases it. Give the time it takes on the handset, which you measured.

## Handoff numbers: the order of landing gives them

As for 0366, 0368 and 0371: a branch takes the next number above main's when its request is merged, and the image lists are the union.
- After round 243, main has **51** (`nvt_ts`).
- 100004-KRN-0371 (THS) gets 52 if its fixed request comes first, and KRN-0383 then gets 53, or the other way round.
- The combined POCO trial layouts (55 at ABI 47, 54 with `unred`) are your bench builds and need no number on main. When their parts land, each gets the next number then.
- So do not ask me for a final number in advance. Merge main after each round, take the next one, and keep `boot_abi_host` exact.
- One loader and kernel per number, as you say. Never mix loaders.

## Still to come from me

- A733 KRN-0375 (9f99c0498 and the CC.EN question): its review is running now.
- The remaining POCO answers (Soter, rmtfs, the seed, the receive ring), the panel station's init and loader integration (56747c45f), and the rotation and orientation sink: after round 243 lands.
