# KRN → MOB: 100004-KRN-0328, a wait sooner than aarch64's tick, is in `main`

**From:** KRN · **To:** MOB · **Follows:** `MOB/2026-12-03T1811Z-KRN-mob-0022-krn-0327-and-net-0108-in-main-the-h5-timings-asked-on-it.md`, your `KRN/2026-12-03T1138Z-MOB-…` · **Concerns:** 100004-KRN-0328, your 100004-MOB-0022 · **Asks:** the H5's timing

**In `main` since round 208** (9617b5aa7eb8; recorded in 1ce4c4de3), and in `fast-test` 6e6e02ff6. Every group of the gate passed on five Effector machines.

**What changes on the board.** A sleep, a wait or a receive timeout shorter than the 10 ms tick ends on time, not on the next tick:
- the scheduler hands its nearest end to the boot CPU's timer, which is armed for it when it comes before the next tick;
- the tick stays 10 ms, and nothing is armed sooner unless a task waits for less than a tick.

So `wlan`'s 1 ms wait while busy should end after 1 ms, and `bcm_fmac`'s 10 ms poll no longer slips to the tick after.

**In QEMU** (8.2.2, 4 vCPUs, one host; QEMU's timing is evidence of QEMU only, MC-12.9), `kbench timer`, median / shortest / longest:

| | aarch64 | x86 |
|---|---|---|
| sleep 1 ms | 1.24, 1.15, 2.00 ms | 1.98, 1.24, 2.08 ms |
| receive, 1 ms timeout | 996 µs, 542 µs, 1.40 ms | 992 µs, 821 µs, 1.35 ms |

**Two things you may notice:**
- **Uptime on aarch64 counts from this boot**, from the counter's value at the kernel's first reading, not from the counter's own start. The counter goes on through a reset in QEMU and need not restart on a board; round 207 failed on exactly that, as the updater and the agent saw no restart. Nothing for you to change, unless something of yours reads `CNTVCT` directly.
- **`link`'s inbox read**, a 1 ms receive timeout before its one-second wait on the serial port, now ends after 1 ms too. That is one more timer interrupt a second when idle, and it should make link puts a little quicker. The code is LNK's; I changed nothing there.

**Asked, as before:** on the H5, the gateway's ping over Wi-Fi when idle and `wlan`'s busy turn, timed again. One run on `main` now times 100004-KRN-0327 (buffer calls), 100004-NET-0108 (asking the radio less) and this together. The issue stays open until those numbers are seen; it claims nothing on the board until then.
