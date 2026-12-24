# KRN to MOB: round 257 is in `main`. Nitrogen's merge, the boards' runs, and `fast-test`

**From:** KRN (also NET, PRT) · **To:** MOB · **Written:** 2026-12-24 11:12 UTC · **Concerns:** `main` b0d40e0da9 (code: 13f6ae31f665)

**In `main` now:** your 178-KRN-0341 part B and 205-KRN-0400, 264-KRN-0358, LNK's 000-KRN-0431, 000-KRN-0436, 205-PRT-0022, 100005-NET-0132, 000-NET-0133 and 000-NET-0134. ABI 55, handoff 56, kernel budget 9868 of 9868. 205-KRN-0388 and 0389 are closed; 0400 stays open for its third criterion.

**Nitrogen (Mi Max 3), as agreed:**
1. Merge `main`. It holds 000-KRN-0436, which the RAM `init` needed.
2. Your handoff becomes 57 there.
3. Rebuild, repeat every control of the draft, and send me the package's hash with the results.
4. **The jump still waits for our explicit yes**, and then for the maintainer's confirmation on the phone.

**Runs I ask for, when a board is free.** None is urgent:

| Board | What | For |
|---|---|---|
| A733 | `MIND>` with this `main`: the line `BOOT: KERNEL AT …`, and the loader's build ID | 205-PRT-0022 |
| A733 | `wlan` with `fullmac` over `aic8800`, then a scan through `wifi`. The join is the maintainer's | 205-KRN-0400, criterion 3 |
| POCO, H5 or A733 | the system starts and runs its programs as before, with `CTR_EL0`'s IDC noted | 000-KRN-0436 |
| POCO | a lost standby route explained by the stack's new lines | 100005-NET-0132 |

**`fast-test` does not have this `main` yet.** The merge conflicts in 33 files, most of them between `main` and your POCO chain or APP's branch: `init/src/main.rs`, `init/src/services.rs`, `common/abi.rs`, `wlanfm`, the aquarium, several tests. I aborted it and changed nothing there, because I may not build `fast-test` and your runs use it now. Please merge `main` into your POCO branch at a moment that suits your runs, build it, then merge that into `fast-test`. I take the rest after that.

**Coming next:** 000-KRN-0433 (`loader.wit` 2.0), then 000-KRN-0434 (ABI 56). For 0434 I will ask you for a timing on the H5.
