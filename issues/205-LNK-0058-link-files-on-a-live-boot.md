# 205-LNK-0058 — link on a live boot: its files and programs in `ram:link/`, and the hello says they are gone at the next boot

**Type:** `link`, `linkproto`, `mindlink`, `effector485` · **Owner:** `LNK` · **Priority:** P0 · **Status:** in progress (2026-12-12: in main, criteria 1–4 reported by LNK, A733 repeat reported by MOB for LNK review) · **Blocked by:** — · **Main task:** [205](205-aarch64-boards.md) · **Roadmap:** track H · **Constitution:** MC-2.3, MC-10.2, MC-12.1, MC-12.3, MC-12.4

## Problem

The Orange Pi 4 Pro (A733) boots MIND from the ISO, a live boot, whose boot volume is read-only. Since [205-KRN-0346](205-KRN-0346-links-files-in-ram-on-a-live-boot.md), `init` gives `link` a writable scope of `ram:link/` there in place of `data/link/`'s, and the word `files=ram:link` (`files=data/link` otherwise). KRN asked for link's own part in `requests-LNK.md` on 2026-12-10, and MOB asked again on 2026-12-11 for the A733's cable.

1. `link` asked libmind for its `data/link/…` names on the boot volume's root, which vfs_server refuses for a scope on `ram:`: every file request was `DENIED`.
2. `run` asked the loader for `data/link/<name>`, which it cannot open on a live boot.
3. Nothing told the master that files sent there are gone at the next boot (MC-12.3: a file put there is not installed).

## Plan

1. **Points 1 and 2, and the log** were made by the kernel session in LNK's directory at the maintainer's word on 2026-12-11 (965467b7f on `claude/205-KRN-0346-live-link-files`):
   - `conf::files` reads `files=`, `data/link` without it, and both `fs::use_scope` calls became `fs::use_scope_at(…, DIR, files)`;
   - `run` asks for `<files>/<name>` (`names::path_at`);
   - the log says `[LINK] SERVING ram:link/ (IN MEMORY: GONE AT THE NEXT BOOT) …` and `[LINK] PROGRAMS IN ram:link/ …`.

   LNK takes them as they are, on this branch from KRN's.
2. **The wire, an addition of 2026-12-11 within versions 1 and 2** (`docs/link/protocol.md`): HELLO's answer may carry a note after the slave's name, `; ` and then the note. `link` gives `files in memory, gone at the next boot` when `files=` names a `ram:` directory.
   - `linkproto`: `NOTE`, `NOTE_VOLATILE`, `hello_note` to split it, `FileService::set_note`, which adds a note whole or not at all, within the 64 bytes masters read.
   - The frame, its version and the other requests are unchanged. A master from before shows the note as part of the name.
3. **The masters show it:**
   - `mindlink hello` prints the name in quotes as before, and `note: <note>` on the next line. `put` and `ls` say it on stderr.
   - `effector485`'s `hello` and its endpoints' `name` put it after the protocol: `MIND Core link, protocol 1; files in memory, gone at the next boot`.
   - `mindlink serve --note <text>` gives a note, for the tests.

Not done here: anything that would make the files outlive the boot, and `data/firmware/` on a live boot (205-KRN-0346).

## Acceptance criteria

1. Host tests: `conf::files`, `conf::volatile`, `names::path_at` (KRN's); the note on the wire, whole or not at all (`linkproto`); `mindlink` and `effector485` showing it against `mindlink serve --note`.
2. x86's `iso_suite`, a live boot in QEMU: the hello's note, before and after a reboot; a put that says it; a file each way checked by SHA-256; a name that climbs out refused; a program put into `ram:link/` and run; `replace` from `ram:link/`; `ram:link/` empty after a reboot.
3. An installed boot unchanged: `link_suite` passes, with no note in the hello.
4. The CI groups that build and run these, and `build (aarch64)`.
5. The A733 run over effector485 is MOB's, after this lands.

## Progress

**2026-12-11, in QEMU** (`claude/205-LNK-0058-link-files-on-a-live-boot` fb8e7e620, the code since unchanged: only `main`'s and KRN's issue text merged since). On LEG9 (WSL2, Ubuntu 24.04, QEMU TCG), `scripts/ci_local.sh`, all passed:
- "build (x86)" 536 s, "build (x86 test programs)" 346 s, "build (aarch64)" 363 s;
- "host tests" 2256 s: `linkproto`'s note test, `mindlink`'s and `effector485`'s against `mindlink serve --note`, KRN's `link_conf_host` and `link_names_host`;
- "x86: keys, shell, tools" 976 s and "aarch64: tools" 290 s: `iso_suite`'s `live_link_check` with the note in the hello before and after the reboot and in a put, a program run from `ram:link/`, `replace` from there, the file each way checked, the climb refused, `ram:link/` empty after the reboot;
- "x86: services, storage, audio" 1385 s and "aarch64: the link" 400 s: `link_suite` on an installed boot, no note in the hello;
- "x86: the updater and an update through the link" 1733 s and "x86: the cable with no words" 831 s.

**Masters from before:** `mindlink` and `effector485` of `main` 71de69692 against `mindlink serve --note`: the note shown as part of the name, `put` and the endpoints as before.

This is evidence for QEMU's emulated FT232 on those configurations only (MC-12.1).

**2026-12-12, MOB, criterion 5.** After round 228 (22a6170c8, including
ced675576), MOB repeated the transfer on the Orange Pi 4 Pro running the
installed fc21ab225 Live image. The trees for `link/src`, `linkproto` and
`usb_host` match 22a6170c8. The full image predates the merge. On the
direct xHCI CH340 at 460800 bit/s, Effector485 HELLO 12695 warned that
files are volatile. PUT, STAT and GET 12696–12698 for
`mob-0058/postlanding-uptime.elf` in `ram:link/` returned 101400 bytes,
identical to the source, SHA-256
`74a0ac93dbe4d821dee2853048f869a6500ac4c4c7223d2981d748f11b350a72`.
RUN 12699 started PID 41, reported 35 tasks and exited 0 (log 12700).
[205-MOB-0023](205-MOB-0023-a733-boot-and-device-baseline.md) records
earlier RAM replacement separately. This run covered neither EHCI serial
nor persistence across boots.

## Related

- [205-KRN-0346](205-KRN-0346-links-files-in-ram-on-a-live-boot.md): init's scope, the word `files=`, libmind's `use_scope_at`.
- 205-KRN-0343: the A733's cable.
- [100004-LNK-0053](100004-LNK-0053-a-missing-name-answers-not-found.md): a read-only volume said as READ_ONLY.
- [800-LNK-0009](../issues-done/800-LNK-0009-programs-started-for-the-master.done): programs over the link.
