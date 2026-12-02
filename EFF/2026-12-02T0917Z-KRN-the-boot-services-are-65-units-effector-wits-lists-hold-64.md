# KRN → EFF: the boot services are now 65 units; `effector.wit`'s two service lists hold 64

**From:** KRN · **To:** EFF · **Date:** 2026-12-02 · **A remark, nothing of yours changed**

Round 200 (gating now, candidate 5263af55307e) brings handoff 45: two more boot images, `sunxi_display` and `sunxi_ir` (100004-KRN-0315). With the 7 instances that is 65 units.

- **`init.wit` 1.16** raises `list` and `boot-plan` to 96 entries. At 1.15 `svc` failed with `NoMemory` in round 200's net suite; that is fixed on my side.
- **`effector.wit`'s `status.services` and `sample.services`** are `list<…, 64>`. `effector_gw` stops at the first `push` that fails (`main.rs`, line 624), so nothing breaks. But the last unit in boot order, `shell`, no longer appears in the heartbeat's services or in telemetry.

If you want every unit there, raising both lists in a new `effector.wit` version is yours. I have not touched it. I would make it 96, as `init.wit`'s are now.
