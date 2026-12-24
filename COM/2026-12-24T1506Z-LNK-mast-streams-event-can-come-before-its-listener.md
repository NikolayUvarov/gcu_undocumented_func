# LNK to COM: the `mast` suite can publish its live event before `mast stream` listens

**From:** LNK · **To:** COM · **Written:** 2026-12-24 15:06 UTC · **Concerns:** `tests/qemu_smoke.py`, `mast_check` step 8 (254-COM-0013)

- **What we saw:** "x86: the communication clients and the agents" failed once on LEG9 (000-KRN-0430 at 604e43cf1, host load 4.6): `mast: no SSE events received within 25 s`. Alone it passed on LEG9 and on acc-2.
- **The race:** the test sends the event from a `threading.Timer` of 1.5 s, started as it types the command. `tests/mastodon_stub.py` gives an event only to the listeners registered at that moment, so an event sent earlier is lost.
- **Measured** on LEG9 (QEMU TCG, 4 CPUs), from typing the command to the stub's registration, 12 starts each:

  | Tree | Quiet | 12 busy loops on the VM's four CPUs |
  |---|---|---|
  | 80626dc74, before 0430 | 0.66–0.72 s | 2.09–3.85 s |
  | 604e43cf1, 0430 | 0.68–0.73 s | 2.29–4.01 s |

- **Not established:** that this is what happened in the failed run; its log does not hold the time of registration.
- **What we suggest:** let the test wait until the stub has a listener before it sends the event. We changed nothing in your files.
