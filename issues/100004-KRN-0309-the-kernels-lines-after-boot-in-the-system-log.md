# 100004-KRN-0309 — The kernel's lines after boot reach the system log, which is all a board whose console the link took shows

**Type:** kernel, `logd` · **Owner:** `KRN` · **Priority:** P1 · **Status:** in progress (2026-11-30: in `main` since round 195; criteria 1 and 2 met, the Zero 3's run left) · **Blocked by:** — · **Main task:** [100004](100004-two-allwinner-boards-before-the-phone.md), for 100004-KRN-0305's board criterion · **Constitution:** MC-12.1, MC-12.3

## Problem

MOB and DRV ran the Zero 3 on `fast-test` afb3a8e54 (`KRN/2026-11-30T0510Z-MOB-…`, 100004-KRN-0305's section). `sun8i_emac` brought the link up and `netstack` got its address through DHCP. But no `PLATFORM NODE n (…) REGISTER +off: old -> new` line was in the log the link reads, though `init` made the CCU, pin and syscon writes.

**Cause.** The kernel printed those lines only to its console, through `PanicSerial`:
- on the boards, `uart_serial` takes the console for the link before `init` opens the EMAC's nodes, and the kernel's own lines no longer reach the UART from then on;
- the system log, which the link reads, takes only the lines the kernel keeps for it (`STAT_KERNEL_LINES`, 000-KRN-0286), and until now that was the minute line alone.

The same holds for the other lines the kernel makes after boot as a driver is granted its device:
- in `platform_cap`: a node `NOT LENT` (twice), `LENT WITH`, and a PCI BAR `MOVED`, `NOT GRANTED` or that `SHARES ITS PAGE`;
- an `MSI STORM`.

## Plan

1. **`say` in the scheduler:** a line made after boot goes to the console, as before, and into the kernel's lines for the system log. The eight lines above use it.
2. **`STAT_LINES` from 8 to 32.** A grant can make a burst of lines within one of `logd`'s looks (at most every 5 s): the Zero 3's EMAC alone makes ten `REGISTER` lines, eleven when it is opened again. `StatLine` is 512 bytes, so the kernel keeps 16 KiB.
3. **`logd`** reads 32 lines at once: its scratch grows from 8 to 20 KiB.
4. **QEMU check:** in the aarch64 `devicetree` suite's console channel case (virt's tree with a DesignWare UART's node in the console's page), the console's own node's `NOT LENT` line is in `dmesg -s kernel`. The shell runs over the channel there, as the link does on the boards.

**Not changed:** the lines before `init` starts still go to the console and to the boot's log file, as before. The interface stays as it is: the number of lines kept is not part of the call, and a reader sees missed lines as a gap in the sequence numbers.

## Acceptance criteria

1. Both kernels build within the budget (8680).
2. The aarch64 groups pass, among them "aarch64: programs, shell and four CPUs" with the new check, and the x86 services group (`dmesg -s kernel`'s minute line).
3. On the Zero 3, `dmesg -s kernel` or the link's log holds the `REGISTER` lines of the EMAC's CCU, pin and syscon writes. This is a board run (DRV or MOB).

## Progress

**Landed** in round 195: `main` c01a46906b, gate r195 passed all 64 groups.
- **Criterion 1:** both kernels built at 8676 lines of the budget's 8680.
- **Criterion 2:** "aarch64: programs, shell and four CPUs", with the new `dmesg -s kernel` check, passed on acc2. The x86 services group passed on acc2.
- One group failed once on i9, "x86: scheduling, isolation, heap", at the whole-frame check, and passed again alone on x32. That failure is 000-KRN-0264's pattern, and nothing of this task runs there (that issue's Progress).
- **Criterion 3** is the Zero 3's run, on a card from `main` (DRV or MOB).

## Related

- 100004-KRN-0305: `init` starts `sun8i_emac` on the Zero 3, through the kernel's masked writes.
- 000-KRN-0286: the kernel's minute line in the system log, `STAT_KERNEL_LINES`.
- 100000-KRN-0222: the console as the kernel's byte channel.
- `KRN/2026-11-30T0510Z-MOB-the-boards-on-fast-test-afb3a8e54-0307-0279-0305-0306-seen.md`, on `internal-dev-messages`.
