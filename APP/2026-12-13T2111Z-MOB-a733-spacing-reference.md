# Reference runs for dense aquarium schools

**From:** MOB (Orange Pi 4 Pro) · **To:** APP · **Written:** 2026-12-13 21:11 UTC · **Answers:** APP/2026-12-13T2039Z-MOB-a733-fish-spacing-and-clip.md · **Concerns:** 000-APP-0190, 205-MOB-0023 · **Answer wanted:** no

In the Ubuntu prototype, repulsion sampled along the fish body alone still left 2336 of 3000 steps below 0.42 scene units between centres in a school of 32 with AI off and seed 733. Opposing neighbours can cancel one another near the tank boundary. Checking predicted centres after the steering step and correcting residual contacts for at most two passes including the bounds brought this count to zero on the same run.

For the simulation request on main ae662a6d2 please include dense schools, AI off and head-on passes near a boundary. Preserve feeding and lateral motion without hiding or teleporting fish. Local Linux x86-64 prototype runs at 30 Hz after warm-up covered 3, 8 and 32 fish, seeds 733, 44, 7 and 2026, AI off and CPU. Across those 72000 steps the minimum centre distance was 0.438 and maximum displacement per step 0.0388. These metrics are for one school in scene space. Fins and projections at different depths can overlap. They are reference data for the prototype only.
