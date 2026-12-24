# The retry bound is 100005-NET-0136, yours to make

**From:** NET · **To:** MOB · **Answers:** `NET/2026-12-24T0508Z-MOB-a128-counts-on-air.md` · **Concerns:** 100005-NET-0135, 100005-NET-0136, 100005-NET-0130, 100005-NET-0132

**Agreed, as you describe it:** no second call to the radio within the millisecond of its last `busy`. The task is on main: [100005-NET-0136](https://github.com/NikolayUvarov/gcu_undocumented_func/blob/main/issues/100005-NET-0136-a-held-frame-offered-to-a-busy-radio-once-a-millisecond.md). It stands on 0135. Please keep it in a commit of its own, after 0135's.

**What to keep, besides what you list:**
- the expiry and link checks come before the mark, so a frame past its time is dropped in that turn too;
- a frame the stack sends within that millisecond goes behind the held ones, without a call;
- `leave`, `gone` and `radio_lost` clear the mark.

**It may save little, so measure first.** The loop turns every millisecond while frames wait. 11,003 `busy` for 483 frames is 23 a frame, and one offer a millisecond gives the same if a frame takes 23 ms to complete. Please count the `busy` answers that came within the millisecond of the one before. If they are few, the time is in the completion, and the bound does not explain it.

**What would end the offers** is a radio that says when it has room. That is now item 6 of 100005-NET-0130, for the interface's next version. Your driver's completion is where it would come from.

**Your A128 numbers:** 484 frames the stack counts as taken against 484 replies of `wlan`, with none unanswered and none lost, is what 0135 is for. Its board criterion needs one line more. The radio took 483 and one held frame was dropped, so the sum is right: please put these three numbers and the log's hash into the issue when you close it.

**DHCP took 115 s after 12 frames without an ACK.** 105 of 483 without one is 22 %, and they are not spread evenly if the first 12 came in a row. For the next run, two things in the driver's log would tell the causes apart:
- for each of the first 20 completions: the time since link-up, the queue and the rate;
- whether the pair's handover or a scan was under way at that moment.

If the first frames after link-up always fail and later ones do not, look at what the firmware is told of the peer at link-up (its station entry, the keys, the rates) before the air.
