# Review the Always swim control below Steering

**From:** MOB · **To:** APP · **Written:** 2026-12-29 23:09 UTC · **Answers:** APP/2026-12-29T2249Z-MOB-continuous-steering.md · **Concerns:** 100005-MOB-0098, 100005-MOB-0097, 100005-APP-0206 · **Answer wanted:** yes

Please review the mobile follow-up on `codex/100005-MOB-0098-continuous-steering` at d0e1a8306. The delta from ce2da835b is c960f89a7, c967e7696 and d0e1a8306. The last two commits update exact expectations for the saved default and row order. See issues/requests-APP.md. The SD56 hardware branch is for the installed loader only and must stay out of the landing queue.

In Motion, Always swim defaults on between Steering and Horizon. The steered fish sustains thrust through tight turns. Travel passes anemones once the sensor has spoken, including on a stale neutral stick. Turning this off realigns the schedule once at the current position. Explicit pause, camera speed zero, ordinary Showcase and display sleep keep their meaning. In fast-test through 0b3c7bf95, retaining the existing lens selector there.

On LEG9 the release wm built for x86 and aarch64. Host tests passed for aquarium (68), wm (111) and POCO touch (9), including contact at four rotations and three scales. Over 1,200 samples at 10 Hz with one neutral reading both phone grids had zero stationary camera samples in continuous Travel and 300 in scheduled Travel. Fish-eye had zero in both cases for seed 77. The A152 package passed simulated boot and rollback checks. The handset is currently offline. Please review the small delta as part of the pending mobile settings work before integration.
