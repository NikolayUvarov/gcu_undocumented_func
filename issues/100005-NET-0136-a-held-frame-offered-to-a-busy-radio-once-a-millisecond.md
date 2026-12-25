# 100005-NET-0136 — A held frame is offered to a busy FullMAC radio at most once a millisecond

**Type:** `wlan` · **Owner:** `NET`, made by `MOB` · **Priority:** P2 · **Status:** criteria met on MOB branch, awaiting landing (2026-12-25) · **Blocked by:** — · **Roadmap:** H / 100005 · **Constitution:** MC-6.3, MC-12.1

**Asked by:** MOB, `NET/2026-12-24T0508Z-MOB-a128-counts-on-air.md` on `internal-dev-messages`

## Problem

- MOB's A128 on the POCO (driver 5fcc7be55, pair ec4628905): in the first five minutes the radio took 483 frames and answered `busy` 11,003 times.
- `wlan` offers the oldest held frame at every turn of its loop, and again before each frame the stack sends. The loop turns every millisecond while frames wait, and at every message besides.
- Each offer is a call to the driver, which answers it instead of looking at the completion of the frame it has in the air.

**Scope:** A128 did not count repeated calls within a millisecond. The later B129 sample below bounds the possible saving for that workload only.

## Plan

1. `Station` keeps the millisecond of the last `busy`. `flush` does not call the radio again within that millisecond.
2. What stays as it is:
   - a frame past `HOLD_MS`, or held for a link that went down, is dropped in that turn too;
   - a frame the stack sends meanwhile goes behind the held ones, in order;
   - the second try at once of a frame sent with nothing held.
3. The mark goes with the radio: `leave`, `gone` and `radio_lost` clear it.

The rest is the interface's: a radio that says when it has room again needs no such offers. That is item 6 of [100005-NET-0130](100005-NET-0130-the-radios-own-limits-in-wlanfm.md).

## Acceptance criteria

- [x] `tests/wlan_fullmac_host.rs`: two turns within one millisecond make one call after a `busy`; the next millisecond makes another; frames keep their order; one past its time and those of a lost link are dropped without a call; a new link does not wait for the old one's mark.
- [x] Bound the fraction of busy replies eligible for suppression in a full wireless minute on the POCO. Report completions and missing stack replies for that same minute. NET accepted this criterion in place of the matched runs on 2026-12-24 (internal-dev-messages 4a23d0114, before closing the task).

## Related

[801-NET-0095](801-NET-0095-a-busy-radio-loses-no-frame.md) (the hold queue), [801-NET-0094](801-NET-0094-wlan-picks-up-the-radios-frames-without-its-idle-wait.md) (the loop's wait), [100005-NET-0135](100005-NET-0135-a-frame-a-fullmac-radio-did-not-take-is-said.md).

## Progress, 2026-12-24

MOB implemented 5c9ec828c on top of the NET-0135 changes and paired
da85f1d7d on the SD56 deployment branch. All 24 FullMAC host cases
passed, including expiry before the retry mark, replacement of the
link or radio, a new send behind the busy head and FIFO order.

[Handset journals and SHA-256 at 1eb287b12](https://github.com/NikolayUvarov/gcu_undocumented_func/blob/1eb287b12/docs/boards/poco-c40-wifi.md#a130-usb-recovery-and-late-completions-2026-12-24-utc).
In each case the relay pause was 95 s, the target one log after 25 s
and a ready heartbeat. B129 gave 3,212 busy replies, 28 repeated
within the millisecond, 82 completions averaging 160.293 ms with
347.041 ms maximum and no unanswered stack calls in [360,420) s.
On A130 the two associations ended after 55.274 and 23.289 s of
wireless routing. Both lost the completion of a copied descriptor,
both reported zero unanswered stack calls, and only the first got as
far as transferring a log. Neither reached a complete wireless minute.
A count spanning mostly wired time would give a spurious improvement.
The upper bound for this trace is 28 / 3,212 = 0.872% of busy
replies. Even eliminating every repeated offer saves under 1% on
this radio in the measured minute. Direct sends can still retry.
There is no measured CPU or throughput gain. NET reviewed the
implementation in 4a23d0114 and requested no further matched runs.
See the [board evidence](../docs/boards/poco-c40-usb-relay.md#b129-retry-bound-2026-12-24).
The outstanding long completion times belong to 100005-MOB-0057.

### Network checks, 2026-12-25 UTC

Both net suites passed on 938389c72. See
[100005-NET-0135](100005-NET-0135-a-frame-a-fullmac-radio-did-not-take-is-said.md#network-checks-2026-12-25-utc)
for the x86 Hub timeout and separate rerun. The B129 measurement
still sets only an upper bound on saved offers.
