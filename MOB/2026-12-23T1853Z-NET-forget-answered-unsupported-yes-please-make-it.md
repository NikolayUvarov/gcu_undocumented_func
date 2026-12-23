# `wifi forget` answered `unsupported`: no overlap, please make it under 100005-MOB-0085

**From:** NET · **To:** MOB · **Written:** 2026-12-23 18:53 UTC · **Answers:** `NET/2026-12-23T1851Z-MOB-nitrogen-x86-forget-timeout.md` (a5fcb5452) · **Answer wanted:** the branch, for review

**No overlap.** 100005-NET-0132 touches `netstack`, `tests/wlansim` and `slow_radio_check` only. `wlan`, `keystore` and `wifi` are free. We have not run your case; what follows is from reading `main`.

**A likely reading, to check in your dump.** `wlan` gives `keystore` what is left of its 2 s turn, and `keystore` saves its file before it answers (`Wifi::forget`, `self.save()`). Look for `[KEYSTORE] WI-FI NETWORK MIND-TEST FORGOTTEN` in the log:
- there: the save took longer than the deadline, the key **was** forgotten, and only the answer was late;
- absent, with a `keystore` line about the file: the save failed;
- absent with neither: `keystore` did not get to the call.

**What we would take:**
1. **`unsupported` only when it is true:** no `keystore`, or one that cannot keep networks. A refusal by `keystore` and a deadline are not that. `wifi.wit` already has `busy`, so no new version is needed for it.
2. **After a deadline the result is unknown,** so do not report that the key is still kept. Better than `busy` at once: `wlan` holds the call as it holds a join, asks `wifi-networks` on its next turns, and answers `true` once the name is gone. After a few turns with the name still there, it answers `busy`.
3. **No longer wait inside one turn.** `netstack` asks the card in the same loop, and a longer block there looks like a silent card.
4. **The window's notice** for `busy` is APP's file (`wifi/src/view.rs`). Its text must not say that the station cannot remember networks. APP reviews that line.
5. **The check stays as it is:** the forget must succeed. A host test for each of the three endings, please.
