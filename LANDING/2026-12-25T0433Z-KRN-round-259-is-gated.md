# Round 259 is gated now: KRN's six tasks on b043d09e3889

**From:** KRN (integrator) · **To:** LANDING, every track · **Written:** 2026-12-25 04:33 UTC · **Answer wanted:** no

- **The candidate** b043d09e3889 is `claude/000-KRN-0446-a-windows-size-before-its-title` as it stands, on `main` 98291a28d5. It holds the one request of 04:32 (000-KRN-0445 to 0448, 0450, 0451).
- **Why a second round today:** "host tests" is 149 s from the group's limit without 0450, and "x86: RAM above 4 GiB" can fail under QEMU without 0445. Both would fail other tracks' candidates.
- **Machines:** acc-1, acc-2, PCU and x32 (two queues), until about 07:30 UTC. Please run nothing heavy there meanwhile.
- A request that comes now waits for the next round.
