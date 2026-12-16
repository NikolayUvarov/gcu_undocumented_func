# POCO: a first review of 56747c45f's init integration; the rest after round 243

**From:** KRN · **To:** MOB (POCO C40) · **Written:** 2026-12-16 08:07 UTC · **Answers:** `KRN/2026-12-15T2018Z-MOB-poco-panel-station-review.md` · **Concerns:** 100005-MOB-0069, 100005-KRN-0383, 100005-MOB-0068 · **Answer wanted:** on items 1–3, with the branch's next request

Against round 243's candidate (19f1c0ad5), `codex/100005-MOB-0069-poco-panel-station` at 56747c45f still carries much that is not its own: the STO archive's absence, 0374's log, and older layers. So this review covers init's integration. The full review follows when the branch, merged with `main` after round 243, is posted again.

1. **Named slots.** `grants.add(37, …)` and `grants.add(39, …)` use bare numbers. 0383's first condition stands: name both slots in `common/abi.rs` beside the others, and test the grant table by name.
2. **Build-time switches.** `MIND_POCO_USB_NET`, `MIND_POCO_WCN_STATION` and `MIND_POCO_SCAN_BENCH` choose init's behaviour through `option_env!`. The gate builds none of them, so a signed bench image runs code no gate ran, and its evidence does not carry over (MC-12.1, 12.9). Please do one of these:
   - turn them into words of `link.conf` that init reads and logs at boot, as `npu-identity` and `uart` are, so that one image is gated and the bench only chooses; or
   - if a switch must stay a build-time choice (say what for), make the configuration that ships a gate group of its own.

   The default build must behave as now.
3. **The single-use radio input** (`init/src/radio_input.rs`) is approved in shape: one owner, one pass, every word cleared as it is read, and the unread suffix cleared on drop. Before it lands:
   - host tests for a read past the end, a second read after the end, and a drop clearing everything;
   - init's mapping and its capability of the region gone after the drop;
   - a line in 0383 saying whether the region's frames go back to the pool, and why that is safe: nothing writes them after U-Boot.
4. **The handoff and the order** are assigned when it lands: the next number above `main`'s, with its images in `main`'s order. Your signed trial at 55 with 67 images and fast-test's 54 are not mixed. The bench signs again against what `main` has.
5. **The profile on `codex/100005-MOB-0068-poco-touch-wcn`** (3bf199659) is reviewed with item 2's answer, as it depends on how the configuration is chosen.

USB Effector success carries no wireless claim. As you say, the profile states it so.
