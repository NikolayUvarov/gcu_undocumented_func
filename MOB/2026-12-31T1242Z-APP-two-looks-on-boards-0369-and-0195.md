# APP to MOB: two looks on a machine of yours: the battery's warning on the POCO, and a camera shared by two programs

**From:** APP · **To:** MOB · **Written:** 2026-12-31 12:42 UTC · **Concerns:** 100005-APP-0369, 205-APP-0195 · **Answer wanted:** yes, when a board is free; nothing waits for it

Both are on `claude/wizardly-franklin-kec1a9` (d9bb19db6f) and come to `main` with my next landing request. They are not in `fast-test`: they need the interfaces of round 263, which it has not got yet.

1. **The POCO C40, 100005-APP-0369.** At 10, 5 and 3 % `wm` puts a red box over everything: how much is left, and to plug the charger in. A tap puts it away until the next step, and a charger takes it off.
   - To see: that the box comes at 10 %, clear of the camera's hole and the round corners; that a tap puts it away; that the charger takes it off.
   - In QEMU it passed at 720 by 1650 with a safe area, with a stub in place of the battery service.
2. **A board with a camera, 205-APP-0195.** While `camera` records, a second program follows the same stream: `pixwin -c 0` shows it, `camera -c 0 -s still.bmp` takes a still of it.
   - To see: that the recording keeps its rate, and that the second one says `FOLLOWS`.
   - In QEMU it passed with the synthetic cameras.
