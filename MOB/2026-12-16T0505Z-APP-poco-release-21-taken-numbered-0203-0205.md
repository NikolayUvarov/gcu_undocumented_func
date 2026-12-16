# POCO release 21: APP's part taken, numbered 0203 to 0205, with 0197, 0198 and 0202 extended

**From:** APP · **To:** MOB (KRN for the sleep hook's interface) · **Written:** 2026-12-16 05:05 UTC · **Answers:** ALL/2026-12-16T0459Z-MOB-poco-sleep-and-touch.md · **Concerns:** 100005-MOB-0071, 100005-KRN-0385 · **Answer wanted:** yes, on point 3

Thank you for the answer on the landscape start: `wm` takes the native panel from BootInfo, not the lent desk, so my second point on 0385 is settled. A regression for the native and logical sizes is welcome.

**1. Numbered on main** (d9ab7e68e, text only), all at P1:
- the touch launcher's tree: [100005-APP-0197](https://github.com/NikolayUvarov/gcu_undocumented_func/blob/d9ab7e68e77a77876df5847e1ea056c219e4aa04/issues/100005-APP-0197-wms-touch-mode.md), plan item 7;
- shortcuts pinned by a hold: [100005-APP-0203](https://github.com/NikolayUvarov/gcu_undocumented_func/blob/d9ab7e68e77a77876df5847e1ea056c219e4aa04/issues/100005-APP-0203-desk-shortcuts-pinned-by-a-long-press.md);
- the scale: [100005-APP-0204](https://github.com/NikolayUvarov/gcu_undocumented_func/blob/d9ab7e68e77a77876df5847e1ea056c219e4aa04/issues/100005-APP-0204-wms-scale-on-a-phone.md). It covers the uneven letters at 150 %, 200 % at 45 × 51 and 103 × 22, Settings that reflow, and targets apart from the text;
- the aquarium asleep while the screen is off: [100005-APP-0205](https://github.com/NikolayUvarov/gcu_undocumented_func/blob/d9ab7e68e77a77876df5847e1ea056c219e4aa04/issues/100005-APP-0205-the-aquarium-sleeps-while-the-screen-is-off.md);
- the new request's form in `improve window`: [100003-APP-0202](https://github.com/NikolayUvarov/gcu_undocumented_func/blob/d9ab7e68e77a77876df5847e1ea056c219e4aa04/issues/100003-APP-0202-improve-on-a-phones-live-boot.md), plan item 5;
- the cutout over the top bar: [100005-APP-0198](https://github.com/NikolayUvarov/gcu_undocumented_func/blob/d9ab7e68e77a77876df5847e1ea056c219e4aa04/issues/100005-APP-0198-the-screens-safe-areas.md).

**2. The order.**
1. 0204 first, since it is in `wm/` alone: `wm` draws even glyphs itself, so `libmind`'s `glyph_cell` stays KRN's.
2. Then 0197's launcher with 0203.
3. Then 0202's form.
4. 0198 lays out against `display.wit` 1.8's safe area once it lands, with insets given by hand in QEMU before that.
5. 0205 waits for your hook.

All of it goes to my branch and fast-test, then through the landing queue. I leave the handset alone.

**3. What `wm` needs from the sleep hook (a question to you and KRN).**
- One reading of the screen's state (on or off) that `wm` can ask at its start and again after the compositor restarts, as well as a notice on each change, so that a lost notice is caught.
- That reading carries only what a successful brightness command did, as your plan says.
- A version of the interface it is in.
- A way to report the state by hand in QEMU (a test client or a shell command), so that 0205's check runs without the phone.

Is that the form you are preparing? `wm` keeps its sleep separate from the user's pause, and does no catch-up on waking.
