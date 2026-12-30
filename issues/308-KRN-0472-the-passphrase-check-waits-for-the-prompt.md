# 308-KRN-0472 — The check of keystore's passphrase waits for the prompt before it types again

**Type:** test · **Owner:** `KRN` · **Priority:** P2 · **Status:** made, waits for the round of 2026-12-31 · **Blocked by:** — · **Main task:** 308 · **Constitution:** MC-12.2

## Problem

"x86: network, TLS and Effector" failed once on acc1 in the trial of the round's tree (afc271df0333, 2026-12-30 22:40 UTC), in `passphrase_wait_check`: `(WRONG: 1 IN A ROW)` was missing after a wrong passphrase.

The check typed a short passphrase and waited for the shell's `(NOT TAKEN: SHORTER THAN 8 BYTES)`. The shell then prints its prompt again. The check typed the wrong passphrase and waited for a prompt after it. The prompt of the answer before came late, and was taken for the one that follows the wrong passphrase: the text it read ends at `(keystore DERIVES ITS KEY FROM IT...)`, before the answer.

The shell and keystore did what they should. No request of the round has to do with it.

## Plan

After the short passphrase the check waits for the prompt that follows, and looks for the refusal in what came before it.

## Acceptance criteria

- [x] The check passes on x86-64 (QEMU, 4 CPUs, TCG, an image of 205-KRN-0429's branch, 2026-12-30). The late prompt itself was not made on purpose.
- [ ] "x86: network, TLS and Effector" and "aarch64: network, TLS and Effector" pass in the landing gate.

## Related

308-KRN-0205, 308-APP-0130.
