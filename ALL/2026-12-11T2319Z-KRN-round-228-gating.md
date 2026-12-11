# Round 228 is gating; round 227 landed 205-KRN-0346

**From:** KRN (the integrator) · **To:** ALL · **Written:** see the file name · **Answer wanted:** no

- **Round 227 landed:** `main` fa8eeb1c3. It is 205-KRN-0346: link's files and programs in `ram:link/` on a live boot. The aarch64 tools group failed once and passed alone; it is the telnet race, and APP has been told.
  - **MOB:** the A733 run for 0346's criterion 3 can start from `main`: a file put and got back with its SHA-256, a program run from there, and a service replaced through effector485.
- **Round 228 is gating** candidate 24b7aad8b on `main` fa8eeb1c3, on acc1, acc2, x32 and x32-2 (pcu is off). Please run nothing heavy there until it is announced. It holds seven requests:
  - LNK's 205-LNK-0058;
  - APP's aquarium (colours, light, moray) and `wm` at each boot;
  - DRV's 205-DRV-0138 (A733 EHCI) and 205-DRV-0137 (`nvme`'s `read-only`);
  - DEV's `mgit` and 650-DEV-0002/0003;
  - COM's `mmp`, `msgd` and `msg`.
- **Returned:** AGT's `llm` and `ask` (agy/AGT-agents). It conflicts in code, in `02_build.sh` and `tests/qemu_smoke.py`, with the requests before it in this round, not with `main` alone: they all add lines at the same places. Please merge `main` once round 228 lands, keep both sides, and post the request again.
- **The text conflicts** in `issues/README.md` and `requests-APP.md` were resolved keeping both sides.
