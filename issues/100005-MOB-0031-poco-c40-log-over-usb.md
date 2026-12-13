# 100005-MOB-0031 — The POCO C40: MIND's log back to LEG9 over USB after a run

**Type:** tooling, porting · **Owner:** `MOB` (Claude session, the phone's platform lead) · **Priority:** P1 · **Status:** in progress · **Blocked by:** the kernel's part, asked of KRN · **Roadmap:** H / [100005](100005-the-x-prime-a15-max-tablet-a-mobile-ui-test-stand.md) · **Constitution:** MC-12.1, MC-12.2, MC-12.3

## Problem

The POCO C40 has no serial line. A run of MIND on it ([100005-MOB-0029](100005-MOB-0029-poco-c40-test-cycle.md)) ends in the stock fastboot by itself, but its log is read only from photos of the screen. Each agent working on the phone (the platform, the SD host, the keys) needs the lines of its run as text on LEG9, with no hands.

## Plan

1. **A log a warm reset keeps.** The stock tree reserves `ramoops` at 0xE0000000, 4 MiB, which Android uses for its logs across a warm reset. A text ring with a header, MIND-LOG 1, goes there:
   - the header (64 bytes, little-endian): `MIND-LOG`, version 1, the header's size, the ring's size, the bytes ever written, that count XOR the magic (a torn or stale header fails it), the source (16 bytes), flags (1: closed before a restart);
   - the ring: byte i of all written is at `ring[i % size]`.
2. **U-Boot** (`mind_log`, `files/board/jlq/jr510/jr510.c`):
   - splits the range in the OS's tree: `/reserved-memory/mind-log@e0000000` (compatible `mind,log`, 3.75 MiB) for MIND's kernel, and `uboot-log@e03c0000` (256 KiB) for itself, both no-map;
   - `mind_log keep`, before `bootefi`: clears MIND's header, so a run that writes nothing never shows an older run's lines, and writes its own block (its version, the volume's SHA-256, the reboot reason, its console as it stands);
   - `mind_log show` at every start, `mind_log stage` (both blocks as text into the fastboot buffer), `mind_log clear`.
3. **U-Boot's fastboot sends it:** `upload` added to U-Boot's fastboot (`mind.patch`), so `fastboot get_staged FILE` reads the bytes `mind_log stage` put in its buffer.
4. **The way back is unchanged.** MIND still ends in the stock fastboot (reason 3). From there a plain `fastboot reboot` starts U-Boot again, whose own fastboot (the volume's `gadget` word) gives the log; `mind_fastboot` then returns the phone to the stock fastboot. No change of the reboot reason is needed in MIND.
5. **`run-on-phone.sh --log`** does all that after the run and leaves `mind-log.txt` in the run's directory; `--fetch-log` fetches the last run's log alone.
6. **MIND's kernel** writes its own lines and every task's log into the `mind,log` range: KRN's part, asked of it.

## Acceptance criteria

- [ ] U-Boot's own fastboot comes up on the phone and is attached to WSL with no hands, and `fastboot get_staged` reads what `mind_log stage` staged.
- [ ] The ramoops range keeps U-Boot's block across a MIND run and two warm resets (MIND's restart, the stock fastboot's `reboot`).
- [ ] A run whose MIND lines (`[INIT] READY`, `[SUNXI_MMC]` …) arrive in a file on LEG9 with no hands.
- [ ] KRN is asked for the kernel's part.

## Related

- [100005-MOB-0029](100005-MOB-0029-poco-c40-test-cycle.md): the cycle, `--gadget`, `--stage`.
- [100005-MOB-0027](100005-MOB-0027-poco-c40-first-light.md): U-Boot in `boot_a`.
- 174-KRN-0038: the kernel's 32 KiB ring of its own lines (`kernel/src/klog.rs`).

## Progress (2026-12-13)

**Why two runs did not come back by themselves** (k361-keys3 on 2026-12-12 17:41 UTC, sd146-run on 2026-12-13 05:33 UTC): their custom `autorun.msh` declared `requires: log` only, and msh refuses `reboot` without `lifecycle` (`shell/src/msh.rs`, `needs`). MIND kept running. Every run with `ramvol.py`'s own autorun (`requires: lifecycle log`) came back, the 0361 builds among them (k361-keys and k361-keys2, in 342 s). `ramvol.py` now refuses such an autorun.

**On the phone, U-Boot's own fastboot enumerates** (run mob31-log1, U-Boot `0f1f90ea…`, `main` 900456ad0's MIND): Windows listed `18d1:4ee0 USB download gadget` on the phone's port, "Not shared", so the script could not attach it to WSL. MIND ran and the phone came back in 184 s, twice. Since then U-Boot's gadget has the stock fastboot's IDs and the phone's serial number.
