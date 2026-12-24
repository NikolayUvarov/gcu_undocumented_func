# 801-NET-0137 — The check of a TPM that answers late reads one line too early

**Type:** tests · **Owner:** `NET` · **Priority:** P3 · **Status:** in progress (2026-12-24) · **Blocked by:** — · **Roadmap:** — · **Constitution:** MC-12.2

**Found by:** MOB, `NET/2026-12-24T0638Z-MOB-poco-0136-bound-and-wcn-latency.md` on `internal-dev-messages`: "x86: network, TLS and Effector" at c48d3b55b on its machine

## Problem

- The check of [801-NET-0087](../issues-done/801-NET-0087-keystore-takes-a-tpm-that-answers-late.done) in `tests/qemu_smoke.py` waits for keystore's line `THE TPM ANSWERS NOW`, and expects `DEVICE KEY READY` in the same reading of the log.
- `keystore` writes the first line, then takes the key and makes its certificate, and writes the second. A reading between the two fails the check, although the system does what it should.

## Plan

Wait for the second line, which names the key TPM A sealed. It ends the change. Both lines are then required of that reading, as before.

## Acceptance criteria

- [ ] "x86: network, TLS and Effector" passes, the check of the late TPM in it.

The race itself is not reproduced: the wait is on the last line written, so there is no gap left to read in.

## Progress, 2026-12-24

Made on `claude/801-NET-0137-the-late-tpm-check`. `tpm_check` alone, with the new wait, passed in this session's container (x86-64, QEMU 8.2.2, swtpm, 218 s; the system built from 000-KRN-0437's branch).

## Related

[801-NET-0087](../issues-done/801-NET-0087-keystore-takes-a-tpm-that-answers-late.done).
