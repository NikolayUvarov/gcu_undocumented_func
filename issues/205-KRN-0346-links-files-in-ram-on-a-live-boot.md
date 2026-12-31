# 205-KRN-0346 — link's files in `ram:link/` on a live boot

**Type:** `init` · **Owner:** `KRN` · **Priority:** P0 · **Status:** in progress (2026-12-10) · **Blocked by:** — · **Roadmap:** H / [205](205-aarch64-boards.md) · **Constitution:** MC-2.3, MC-3.8, MC-6.3, MC-12.1, MC-12.3

## Problem

MOB asked for this on 2026-12-10 (`requests-KRN.md` on `codex/205-PRT-0021-a733-firstboot`, ecd02bd35), for [205-KRN-0343](205-KRN-0343-a733s-usb-controllers-in-init.md) and [205-MOB-0023](205-MOB-0023-a733-boot-and-device-baseline.md).

- The Orange Pi 4 Pro boots MIND from the ISO, a live boot: the loader reads the boot volume into memory, and ramdisk#2 serves it read-only (352-KRN-0268).
- Effector's cable answers there since 2026-12-10 (205-DRV-0136): hello, the log and the shell's commands.
- init cannot make `data/link/` on that volume, so link gets no files: `[INIT] link: NO FILES IN data/link (NotFound)`.
- No file can be sent to the board over the cable, and no service replaced from one (800-KRN-0144). Debugging over the cable needs both.

## Plan

1. On a live boot alone, init makes `ram:link/` on vfs_server's RAM volume and gives link its writable scope in `SLOT_VFS` in place of `data/link/`'s.
   - An installed boot is unchanged.
   - link keeps naming its files `data/link/…`. libmind's new `fs::use_scope_at(endpoint, base, at)` asks the client's root of the scope's own volume (`ram:`) for paths below `base`. Without it, libmind asks the boot volume's root, and vfs_server refuses that for a scope on `ram:`: the first QEMU run found every request refused as `DENIED`.
2. init's replacing-image reader (`link_image`) reads from the same directory, and its log names it.
3. init passes link the word `files=<directory>`, `files=ram:link` on a live boot.
   - It is init's alone: a `files=` word in link.conf is left out.
5. link's own part. It was LNK's request of 2026-12-10, unanswered; KRN made it at the maintainer's word of 2026-12-11, in LNK's directory and no further:
   - link reads `files=` (`conf::files`, `data/link` without it) and passes it to `use_scope_at` in both places;
   - `run` asks the loader for `<files>/<name>` (`names::path_at`);
   - link's log names its directory and, for one on `ram:`, says the files are gone at the next boot. An installed boot logs as before.
   - Nothing on the wire or in mindlink/effector485 changes here. LNK took this as it is and adds the hello's note and what mindlink and effector485 show of it in [205-LNK-0058](../issues-done/205-LNK-0058-link-files-on-a-live-boot.done), on its branch from this one.
4. init says it once: `[INIT] A LIVE BOOT: LINK'S FILES IN ram:link/, GONE AT THE NEXT BOOT`.

Not done here:
- No writable boot volume and no persistent write: the files never outlive the boot.
- No global VFS client, and no fallback on an installed boot.
- `data/firmware/` stays unavailable on a live boot. init's scope fails on the read-only volume, and link then reports no FIRMWARE.

## Acceptance criteria

1. A live boot in QEMU, from the hybrid ISO as a USB disk with a serial converter (`iso_suite`, `live_link_check`), on x86 and aarch64:
   - init's line;
   - vfs_server's writable scope of `ram:/link`;
   - a file put and got back by `mindlink`, checked by SHA-256;
   - a name that climbs out refused;
   - the shell sees the file in `ram:link`;
   - a program put into `ram:link/` started by `run`, and link's log naming `ram:link/` as gone at the next boot;
   - rtc replaced from `ram:link/replace/rtc.elf` and back;
   - after a reboot, `ram:link/` is empty.
2. An installed boot keeps `data/link/`: `link_suite` unchanged and passing.
3. The board run on the A733 is MOB's, after landing: a checked transfer over effector485 on a live boot.

## Progress

- **2026-12-11, link's part (plan item 5), 965467b7f on `main` 71de69692.** Through Effector (QEMU 8.2, TCG):
  - x32: "build (x86)", "build (x86 test programs)", "x86: keys, shell, tools" (779 s) and "x86: services, storage, audio" (1250 s) pass;
  - acc1: "build (aarch64)", "aarch64: tools" (263 s) and "aarch64: the link" (255 s) pass;
  - `live_link_check` passed on both architectures, including the program run from `ram:link/` and link's two log lines;
  - `link_suite` on an installed boot passes unchanged, with `[LINK] SERVING data/link/ AND THE LOG AT 460800 BIT/S`, on both;
  - link's host tests pass (`link_conf`, `link_names`, `link_refusal`).
- Criteria 1 and 2 are met in QEMU. Criterion 3, the A733 board run, is MOB's after landing. These are QEMU results, not the board's (MC-12.1).

## Related

- [205-KRN-0343](205-KRN-0343-a733s-usb-controllers-in-init.md): the cable on the A733.
- [800-KRN-0128](../issues-done/800-KRN-0128-init-starts-usb-serial-and-link.done): link's files.
- 800-KRN-0144: replacing a service.
- [352-KRN-0268](../issues-done/352-KRN-0268-the-live-volume-in-memory.done): the live boot.
- LNK's request of 2026-12-10, made here (plan item 5); LNK numbered it [205-LNK-0058](../issues-done/205-LNK-0058-link-files-on-a-live-boot.done), which adds the wire's part.
