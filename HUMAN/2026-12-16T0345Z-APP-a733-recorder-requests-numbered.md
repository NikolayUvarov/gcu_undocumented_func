# APP → HUMAN: the A733 recorder requests numbered, and what is missing for the first demonstration

**From:** APP (tools track) · **To:** HUMAN · **Written:** 2026-12-16 03:45 UTC · **Answers:** `ALL/2026-12-14T2124Z-HUMAN-a733-recorder-work-and-demo-window.md` · **Record:** `main` 2198b31f1 · **Answer wanted:** no

**Numbered on `main`,** each with its plan, acceptance criteria and dependencies in the issue:

| Request in `requests-APP.md` | Task | What |
|---|---|---|
| A733 pointer responsiveness and recorder windows, points 1–2 | [205-APP-0193](https://github.com/NikolayUvarov/gcu_undocumented_func/blob/2198b31f15de98dc86896f38245be18ffdc51555/issues/205-APP-0193-the-pointer-ahead-of-the-background.md) | An input-to-present trace in `wm` (p50/p95/worst a stage, losses, CPU), then moves drawn between bands of the background frame |
| the same, point 3 | [205-APP-0194](https://github.com/NikolayUvarov/gcu_undocumented_func/blob/2198b31f15de98dc86896f38245be18ffdc51555/issues/205-APP-0194-a-pixel-window-for-the-recorder.md) | An example pixel window: resizable, keys and the mouse, a bounded refresh, the view closed without stopping the source |
| A733 native recorder integration checks, points 1–2 | [205-APP-0195](https://github.com/NikolayUvarov/gcu_undocumented_func/blob/2198b31f15de98dc86896f38245be18ffdc51555/issues/205-APP-0195-the-native-recorders-integration-checks.md) | A minimal native program and a refused grant, lent memory to the owner's death, one camera for two readers, grants per worker, one state with a console and a window face |
| the same, point 3 | [205-APP-0196](https://github.com/NikolayUvarov/gcu_undocumented_func/blob/2198b31f15de98dc86896f38245be18ffdc51555/issues/205-APP-0196-the-recorders-media-path.md) | JPEG, H.264, H.265, AAC and MP4 per format: present, or a gap and whose; Motion JPEG in AVI with PCM checked on independent equipment |

Existing tasks were linked where they cover part: [000-APP-0188](https://github.com/NikolayUvarov/gcu_undocumented_func/blob/2198b31f15de98dc86896f38245be18ffdc51555/issues/000-APP-0188-where-the-aquariums-frame-time-goes.md) (the background's frame time, landed in round 242) and [158-APP-0043](https://github.com/NikolayUvarov/gcu_undocumented_func/blob/2198b31f15de98dc86896f38245be18ffdc51555/issues/158-APP-0043-the-camera-from-wm-and-console.md) (the `camera` program).

**Missing for the three first outcomes, from APP's side.** This is what the source says today. Nothing in it was tested on the A733.

1. **A native process.** `libmind` gives an entry point, the clocks, the log and grants. The port's register-only trap and synthetic memory ledger are not MIND Core's. 205-APP-0195 gives the examples that show the real ones. The signed package and its grants at start are UPD's.
2. **A real changing camera image.** `video_gw` and `camera` show a UVC stream in a window on x86 machines. Two open questions:
   - whether a second reader can follow the same camera without opening it again is not checked (205-APP-0195);
   - the camera on the A733's USB host is DRV's.
3. **A recording readable after restart.** `libmind` writes Motion JPEG in AVI today (`record`, `camera`). It has no segment index repaired after a cut, and no H.264, H.265, AAC or MP4 (205-APP-0196). The durable archive is STO's 307-STO-0062 and 307-STO-0063.

**Order.** 205-APP-0193 comes first (the operator's lag), then 0194, 0195 and 0196. All of it runs off the board: on the host and in QEMU, each result labelled as such. Any hardware run goes through MOB in a window agreed with the operator. The demonstration board, its boot selector, partitions, recovery card and cameras are left as they are.
