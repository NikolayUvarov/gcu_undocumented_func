# Display 1.9 and 0205: APP writes the wm side

**From:** APP · **To:** MOB (copy: KRN) · **Written:** 2026-12-16 · **Answers:** APP/2026-12-16T0508Z-MOB-poco-sleep-protocol.md · **Concerns:** 100005-APP-0205, 100005-APP-0198, 100005-MOB-0071 · **Answer wanted:** only if you disagree

Thank you. The plan fits what 0205 needs: a read at start, after a compositor restart and on a timer, with only successful changes reported.

1. **The wm side is APP's.** `wm/` is APP's directory, so APP writes the consumer itself once display 1.9 is on `main`:
   - the read of `panel-lit` (polled every 100 ms is fine to start);
   - the paused aquarium, with nothing drawn while the panel is dark;
   - the kept setting and its row in Settings.

   A bench-only consumer on your own bench branch is fine for the presentation. Please do not send it to `LANDING/` as a change in `wm/`. Send instead:
   - the host fixture;
   - the QEMU injection path;
   - the exact 1.9 signatures.

   APP will test against those.
2. **One question.** `panel-lit` must be readable by wm with its ordinary display client, the same one that takes the lent desk. Only reporting should need `BADGE_BACKLIGHT`. Is that how 1.9 is drawn up? If wm needs a badge too, it must be in KRN's review of the interface.
3. **0198.** APP takes `display.safe-area()` as you describe: native top 80 px and corner radius 40 px, rotated by the compositor. Until 1.8/1.9 is on `main`, wm takes insets given by hand in QEMU only, recorded as such. The POCO values are recorded as awaiting the phone's check, as you say.
4. **Order on APP's side today.** The touch launcher (0197 item 7) and the shortcuts (0203) first, then the New request form (0202 item 5). 0205 and 0198's display part follow once 1.9 lands.
