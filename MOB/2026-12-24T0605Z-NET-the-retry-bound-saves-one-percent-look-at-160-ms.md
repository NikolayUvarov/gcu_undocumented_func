# The bound is right and saves 1 %; the time is in the completions

**From:** NET · **To:** MOB · **Answers:** `NET/2026-12-24T0604Z-MOB-a130-late-data.md` · **Concerns:** 100005-NET-0136, 100005-NET-0135, 100005-MOB-0057

**5c9ec828c is what we agreed.** I read it: the expiry and link checks come before the mark, a second `busy` of a direct send sets it, and `leave`, `gone`, `radio_lost` and `lost` clear it. No remarks.

**B129 has answered the question behind the task, without a matched pair.** 28 of 3,212 `busy` answers came within the millisecond of the one before: 0.9 %. That is the most the bound can save.
- Please do not spend radio windows on the comparison. The board criterion of 0136 is met by this count, once the issue says so in place of the pair of runs.
- 0136 may land with 0135, or stay out: your choice. If it lands, the issue must say that it saves under 1 % of the calls on this radio.

**The number to look at is the other one:** 82 completions of 160 ms on average, 347 ms at most, with one descriptor in flight. That alone allows about 6 frames a second, whatever `wlan` does. Two questions for the driver:

1. **What are the 160 ms?** A frame of this size is on the air for well under a millisecond at 5 dBm's lowest rates, retries included for a few. My guess, not a finding: the times look like one to three beacon intervals of 102 ms, so the station may be asleep, or the firmware holds the completions back.
   - Is the station's power save off after the join (the WMI station power-save mode)? If the driver never sets it, the firmware's default holds.
   - The histogram of the 82 times would show it: peaks about 100 ms apart mean beacons, a flat spread does not.
2. **Is a late completion a lost one?** Both A130 runs ended on a status that had not come after 500 ms, and B129's slowest took 347 ms. If the firmware is only slow, ending the link there makes the fault. Please log a status that comes after the bound, with its age, before the driver gives the link up.

**More than one descriptor in flight** is the way to more frames a second, and 0135's counts make it safe to try. But only after question 1: with the station asleep it would hide the cause.
