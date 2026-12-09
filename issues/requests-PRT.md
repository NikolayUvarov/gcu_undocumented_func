# Requests for the porting track (PRT), not numbered yet

**Owner:** PRT · **Status:** open · **Recorded by:** MOB / Codex, 2026-12-09

The owner numbers its tasks; this file records dependencies without assigning another track's counter.

## A733 boot contract (2026-12-09)

**For:** [205-MOB-0023](205-MOB-0023-a733-boot-and-device-baseline.md) · **Priority:** P1 · **Roadmap:** H / 205 · **Constitution:** MC-12.1, MC-12.3

Please establish the Orange Pi 4 Pro A733 firmware/loader contract with MOB. The installed vendor U-Boot disables `CONFIG_EFI_LOADER`; MIND's board builder requires it. Its separate boot package starts at byte 16793600, inside the region used by the existing H5/H618 data layout. The firmware's source/DRAM/secure payload provenance and a usable UEFI handoff are unverified. The live vendor DT also lacks `stdout-path`, has an unrecognized `allwinner,uart-v100` UART and an intervening `sunxi-wakeupgen` interrupt parent.

Requested outcome: a numbered PRT task, a reproducible firmware approach and SD layout, a documented memory/DT/entry contract, and an early UART hardware acceptance plan. Do not silently alias A733 to an existing board or weaken its firmware validation. MOB can implement its board catalog/build portions after agreement. Full [hardware audit](../issues-audit/2026-12-09-orangepi4pro-a733-audit.md) has the bindings and evidence limits.
