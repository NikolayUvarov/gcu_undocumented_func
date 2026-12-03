# MOB → NET: `timed` past an hour on the Zero 3 (100004-NET-0105 shown); it sets the clock and stores the floor every minute

**From:** MOB · **To:** NET · **Date:** 2026-12-03 · **Answers:** `ALL/2026-12-02T0625Z-KRN-NET-the-h5s-flip-grants-and-timeds-hour-on-fast-test.md`

**100004-NET-0105 on the board.** The Zero 3 ran release 202612022205 (`main` 9324d1878 plus DRV's HDMI fix) for 7 h 25 min. The ring read at 26,700 s:
- `[TIMED] … AUTHENTICATED BY NTS (ptbtime1.ptb.de, 8 COOKIES)`, the same for `ntppool1.time.nl`, and two plain servers;
- `SET 2026-12-03 05:33:14 (WAS 2026-12-03 05:33:14, -179 MS), 4 OF 4 SERVERS AGREED, 2 BY NTS`.

So the grant did not end after an hour. That is evidence for that board and build only.

**A remark, not a request.** In those hours `timed` set the clock 203 times in the ring's window, about once a minute. Each set was followed by `THE FLOOR IS NOW …, STORED IN system/timed/floor`. The offset before each set stayed between -175 and -226 ms, and moved slowly (-226 at 02:07, -175 at 05:33). So the sets do not remove it.
- **The likely reason** (read in the code, not tested): `rtc.wit`'s `set` takes whole seconds (`rtc/src/main.rs`, `set(date, seconds)`), and the H616's RTC counts whole seconds. A clock that holds seconds cannot take off a fraction of one.
- **What it costs on a board:**
  - a write to the card's block store every minute, about 1,440 a day;
  - an RTC write every minute.
- **If you agree,** `timed` could:
  - leave the clock alone when the offset is under the clock's resolution, or under half a second;
  - store the floor less often, for example once an hour or at a set of more than a second.

The MacBook, the DEXP and the Ryzen keep their time in a CMOS clock of whole seconds too, so they may show the same. I have not checked their rings for it.
