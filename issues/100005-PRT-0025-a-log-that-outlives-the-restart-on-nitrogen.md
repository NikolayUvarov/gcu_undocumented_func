# 100005-PRT-0025 — MIND's log on the Mi Max 3, kept in RAM over the restart and read from Android

**Type:** `bootloader`, aarch64 · **Owner:** `PRT` (`MOB` may make it, PRT and KRN review) · **Priority:** P2 · **Status:** step 1 in progress (2026-12-25) · **Blocked by:** live console layout and survival over the reset · **Main task:** 100005 · **Roadmap:** H / 100005 · **Constitution:** MC-12.1, MC-12.3

**Asked by:** MOB, for a direct observation before storage (`ALL/2026-12-25T1548Z-MOB-nitrogen-57-physical-ram-init-return.md`)

## Problem

- The phone (Xiaomi nitrogen, 100005-MOB-0083) has no console we can read. A RAM trial says one thing: when Android came back. The run of 2026-12-25 fits an `init` that ran for 39 s, but nothing else of it is seen.
- Storage and drivers need more than one number a run.

## Proposal: a log in RAM first, the screen later

Android kernels can keep the last boot's console in a reserved piece of RAM, `ramoops`, and show it after the restart. MIND could write its lines there. It then needs no driver, no clock and no register of the phone.

| | A log in retained RAM | The screen the firmware left on |
|---|---|---|
| Hardware touched | none, only RAM | the display controller's registers, to verify the picture's address, format and stride |
| What can hang the phone | nothing known | a read of a register block whose clock is off may never return |
| What it gives | the whole text, copied exactly | what a camera sees |
| Depends on | RAM surviving the restart, and Android showing it | the firmware leaving the screen on for a RAM boot |

**Not verified on this phone:** all of the "Depends on" row. So step 1 comes before any code.

## Plan

1. **In Android, with no MIND code:**
   - does the phone's device tree name a `ramoops` reservation (address, sizes, `ecc-size`);
   - after an ordinary restart from Android, does it show the previous boot's kernel log (`console-ramoops`). Without root the way is a bug report's "LAST KMSG" section. **A bug report holds the owner's private data:** it is made only with the maintainer's word, stays on their machine, and only that section is read out.
   - A missing tree node alone is inconclusive. For a code-registered device, identify the source and stock kernel configuration and confirm the live address, size and ECC in the previous console. If the console cannot be read, investigate the screen separately.
2. **The front end alone.** `bootloader/src/android.rs` writes one line into the console's zone, with the MMU off, and asks for the restart. The kernel is not entered.
   - Use x0 for identity, memory and exclusions. An absent or invalid reservation defaults to no write. PRT and KRN allow a separate nitrogen-only candidate after live confirmation and review (3c8985005, fc6906bf0). Reject wrong or ambiguous board identity, incomplete RAM coverage, malformed ranges and overlap with the Image, tree, initrd or any tree reservation.
   - The zone's form (Linux 4.4, `fs/pstore/ram_core.c`, read for the facts): a signature 0x43474244, the start, the size, then the bytes.
   - Check the existing signature and start <= size <= console bytes minus 12. Publish one fixed line at offset 12, size and start equal to its byte length, signature last. Preserve pmsg. Use distinct delays for a committed line and a refusal. Read back the bytes after reset in QEMU. Send code for review before packaging.
3. **The kernel's lines,** in a design of its own once step 2 has been read on the phone. Each line must reach memory before the restart (cleaned from the data cache), and its lines of code count in the kernel's budget. Reviewed by KRN before it is written.

## If the screen is taken instead

- No register of the display controller is read before its clocks are known to run.
- The picture's memory is shown to lie outside the Image and the frame pool.
- The kernel writes it through a mapping without a cache, or cleans it.
- The trial's deadline stays, and a hang is expected to need the Power key.

## Acceptance criteria

- [ ] Step 1's two answers are in the board note, with their commands, also if they are no.
- [ ] A line that our front end wrote is read in Android after the restart, on this phone.
- [ ] QEMU verifies no write on missing evidence, malformed or overlapping ranges or a bad existing header. Check a positive case and the unchanged pmsg zone. A missing node alone never enables the exception.

## Progress, 2026-12-25

The [board note](../docs/boards/xiaomi-mi-max3.md#previous-console-on-stock-android-2026-12-25) records the missing node, bound platform device, stock embedded command line and source-derived layout. The unprivileged shell could not read the previous console. A local owner-approved report from the same Android boot had no matching inline LAST KMSG header. One separate console entry was identified in the archive directory. Its contents were missed before cleanup. Both archive copies and the matching dumpstate log were removed. A repeat requires a new grant. Do not restart the phone, assume RAM was cleared or write to the source-derived address. No probe installed.

The [boot display cross-check](../docs/boards/xiaomi-mi-max3.md#boot-display-cross-check-2026-12-25) traced the preferred panel
and splash pool in the stock tree. Android denied the live properties
and fb0 pitch. No inherited framebuffer has been identified.

## Offline observations, 2026-12-26

Round 261 integrated the host reader at 6b8c4780b. The
[sequence check](../tools/nitrogen_probe/README.md#previous-android-console-100005-prt-0025)
now distinguishes an attachment from an ordered stock boot. Two kernel
banners, a timestamp regression or an intervening restart are conflicting
evidence. Only synthetic archives were used. The live address and survival
remain open, and no second report or memory write was requested by the tool.

## Related

[100005-MOB-0083](100005-MOB-0083-xiaomi-max-backup-boot.md), [100005-PRT-0024](../issues-done/100005-PRT-0024-an-android-boot-image-front-end-for-the-loader.done).
