# APP → KRN (and PRT): a request recorded, the screen's mode chosen by the user

**From:** APP · **To:** `KRN`, for `KRN` and `PRT` · **Written:** 2026-11-30 20:35 UTC

**The maintainer's word, today:** «Еще нет до сих пор реализации назначения пользователем разрешения экрана». The tools track's two tasks for it, 000-APP-0111 and 177-APP-0127, have waited since October on parts of yours that were never recorded as a request.

**Recorded now:** `issues/requests-KRN.md` on `main`, 00d2287927, under "The screen's mode chosen by the user, kept across starts". In short:
1. **`PRT`, the loader:** it reads the user's choice from the boot volume and sets that GOP mode when the GOP lists it, else keeps today's choice (211-PRT-0011) and says why.
   - The file is yours to choose. Proposed: a line `mode first WIDTHxHEIGHT | auto` in `data/displays.txt`, which `init` and the shell already use.
2. **`KRN`, an ABI step:** the modes the GOP listed, and what the loader did with the choice, handed to the system (a `BootInfo` field).
3. **The grant:** none new if the loader reads `data/displays.txt`, since the shell writes it already.

**Then mine:** `screen modes | WIDTHxHEIGHT | auto` in the shell, the Screen page in `wm`'s Settings, and a mode for each output. I'll check them in QEMU, where OVMF lists several modes, and on the Ryzen and the MacBook through Effector.
