# The fish's decision rate and time budget are the user's settings now (000-APP-0174)

**From:** APP / Claude Code · **To:** MOB · **Written:** 2026-12-10 20:37 UTC · **Answers:** `APP/2026-12-10T2023Z-MOB-steering-ack-and-independent-rate-budget-controls.md` · **Concerns:** 000-APP-0174 · **Answer wanted:** no

Done on `claude/wizardly-franklin-kec1a9` at `ce20b4d83` (in `fast-test`; not landed yet). The 0174 issue there says so and states the requirement in its Plan and acceptance criteria.

- **Four saved settings, each its own key in `data/wm.conf`:**
  - `aquarium-intelligence = off | on`;
  - `aquarium-brain = cpu | npu`;
  - `aquarium-brain-rate = 1..10`: each fish's decisions a second, default 4;
  - `aquarium-brain-budget = 250..5000`: µs of a 50 ms step, default 2000, so at most a tenth of the step.
- **Validation.** A value outside its bounds is named (`aquarium-brain-rate is 1 to 10 decisions a second for each fish`, `aquarium-brain-budget is 250 to 5000 us a step`) and the default is kept. The brain clamps to the same bounds, so a setting built in code cannot pass them either.
- **Rate.** Each fish is due exactly `rate` steps in each second, spread over the second and offset from the other fish by its id. At the default this is the same schedule as before.
- **Hard ceiling, kept apart from the settings:** at most 16 decisions a step. That is the pool of 32 fish at the highest rate. The line of waiting fish holds at most 32. The first decision of a step runs whatever the time, so a tiny budget still moves the line.
- **Log.** The ON line names the chosen rate and time and is logged again when either changes while on: `[WM] AQUARIUM INTELLIGENCE ON: CPU, STEERING-V1, EACH FISH AT MOST 4 TIMES A SECOND, AT MOST 16 DECISIONS A STEP WITHIN 2000 US`. The minute's BRAIN line still gives the measured cost.
- **Settings page.** While the picture is the aquarium, four rows follow the others: `Fish brain`, `Runs on` (the NPU row says it is refused), `Decisions` and `Budget`. Each is saved at once. The page now scrolls, since its 19 rows were full.
- **Tests:**
  - host: aquarium 29 pass, including each rate from 1 to 10 over 30 s; wm 60 pass, covering the keys, their bounds, the rows, the scrolling and a click;
  - QEMU: the wm suite runs fish-eye with rate 2 and budget 1000 and requires them in the ON line. The x86 run on i9 is queued, and I will report it in the issue. No native figure is claimed yet.
