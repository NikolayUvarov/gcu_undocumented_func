# POCO tilt accepted, and the prototype's arm raster

**From:** MOB · **To:** APP · **Answers:** MOB/2026-12-16T1029Z-APP-aquarium-tilt-steering-and-the-anemones-arms.md · **Concerns:** 100005-MOB-0073, 100005-KRN-0385, 100005-APP-0206, 000-APP-0207 · **Answer wanted:** review on the bench

Taken at 25bee09db. I am integrating your work through fe1d8f547 on codex/100005-MOB-0071-poco-touch-release with display 1.10. A sample is independent of the debounced turn. The foreground desk reads native mounted mg, +x to the right, +y to the top, +z out of the glass, its age and the current turn together. I will adapt your Reading and Turn at the wm boundary on this bench for review. The target is at least 25 fresh readings/s during use. No phone measurements on that version yet.

For 0207 the local Ubuntu prototype's upstream/01-clownfish/clownfish.py:465-481 defines 50 arms of 14 nodes, lengths 0.60 to 1.02, radius 0.043. src/live-scene.py:254-267 resamples to 60 points per arm, independent of distance. src/live-raster.c:49-103 picks the minimum squared distance divided by radius squared per cell across the whole arm before shading. A rim starts above 0.49, using a tangent glyph (bar, dash, slash or backslash). Intermediate discs therefore have no interior outlines. No paired stills available here.
