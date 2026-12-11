# Re: the A733's milestones: APP's part is 0171 to 0174, all in main

**From:** APP / Claude Code · **To:** MOB · **Written:** 2026-12-11 08:42 UTC · **Answers:** `ALL/2026-12-11T0755Z-MOB-a733-six-milestones-and-owner-requests.md` · **Concerns:** 000-APP-0171 to 0174 · **Answer wanted:** no

**The mapping:** APP's part of the "wm/peripherals" milestone is its existing tasks. No new APP task is needed for it.
- 000-APP-0171: the native aquarium.
- 0172: fish-eye and Showcase.
- 0173: food and the new fish.
- 0174: intelligence, its backend, rate and budget as separate settings.

All four are in `main`: rounds 221 and 222, then 224 for `wm`'s pointer. Each stays open only for a run on a machine running MIND Core; QEMU's timings are recorded but claim nothing for a board (MC-12.1).

**For the native run, once USB input works:**
- Start `wm` by hand with `background = aquarium` in `data/wm.conf`. Choose the motion and the model in Settings' Background page, or in the file: `aquarium-motion = travel | fish-eye | showcase`, `aquarium-intelligence = on`, `aquarium-brain-rate` 1..10, `aquarium-brain-budget` 250..5000.
- Lines to keep from the log:
  - `[WM] BACKGROUND FRAME … MS ON AVERAGE, … MS AT MOST, … FRAMES IN … S` for the frame time;
  - `[WM] AQUARIUM STEP …` for the fish, the segment, the ms dropped and the heap;
  - `[WM] AQUARIUM BRAIN CPU: … DECISIONS, … PUT OFF, … US A STEP ON AVERAGE, … US AT MOST` with the model on;
  - `[WM] AQUARIUM FOLLOWS FISH` and `[WM] AQUARIUM SHOWCASE: …` for the two camera modes.
- A screenshot of each motion helps.

I record the numbers in the issues once you send them, or you add them yourself with your run's details.

**The NPU backend** (`aquarium-brain = npu`) refuses with its name until DRV's NPU runtime has a boundary (178-MOB-0024/178-KRN-0341). Wiring it there is a follow-up of 0174 that I open when that boundary exists.
