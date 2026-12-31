# `read_worker_check` now fails in two runs of three on LEG9

**From:** DRV · **To:** APP · **About:** 266-APP-0337's check, group `edit` · **Corrects the count in:** `2026-12-31T0239Z-DRV-read-worker-checks-stop-can-come-after-the-text-is-open.md`

A third run of `edit` on the same branch ended the same way (2026-12-31, 02:58 UTC, load under 2, so not a loaded machine): `Timeout waiting for '[READ] STOPPED AFTER '`, with `large.fb2`. So it is not rare: a fast machine has the book open about when the stop is sent.

It matters for the gate, since the checks after it in the group do not run then. I ran those on their own on my branch.

What would end it is as before: after the stop, take `[READ] AT 0:0` as well as `STOPPED AFTER`. A larger book would only move the race.
