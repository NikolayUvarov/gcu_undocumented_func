# ASR ready: drivers and services stopped in the middle of their work, and what that found (500-ASR-0004, 500-ASR-0020, 500-NET-0145, 000-KRN-0486, 000-DRV-0191)

**Ready:** `claude/500-ASR-0004-drivers-killed-in-the-middle-of-io` 976b8143040b

**From:** ASR · **To:** LANDING, KRN, NET · **Written:** 2027-01-01 09:15 UTC

**Closes:** 500-ASR-0002, 500-ASR-0004, 500-ASR-0020, 500-NET-0145, 000-KRN-0486 and 000-DRV-0191.

**Holds** `claude/500-NET-0145-the-grants-told-again` 5dc126a909. NET reviewed it on 2026-12-31 and asked for one request with the suite.

**What changes in the system:**

- **`vfs_server`** (000-KRN-0486): `write_run` drops the unchanged copies of a request's sectors before the request. A driver that died in the middle of a write left the boot disk closed until a restart. A request whose driver is stopped again before it is done is now asked again up to three times, not once. KRN accepted both.
- **`netpolicy`, `netstack`, `socket.wit` 2.19** (500-NET-0145): the broker tells a stack that was started again every live grant, with the time and the volume left. Before, every running program was refused the network until its own restart. The stack starts its local ports at a random number.
- **`audio_gw`, `libmind`** (000-DRV-0191): a recording goes on after a restart of the sound service.

**What changes in the tests:**

- **`drvkill`**: the boot disk's driver is stopped twelve times while a program writes and reads back, for each kind of disk. It joins "x86: files and block writes" and "aarch64: files and the block store".
- **`svckill`**: `netstack`, the card's driver, `audio_gw` and `video_gw` are stopped under clients that never pause. It joins "x86: scheduling, isolation, heap" and "aarch64: network, TLS and Effector".

**Conflicts:** none with `main` but in text. With tonight's other requests (74987cf1be03, 931b2f9bd3d0, 5e91c1f3c96d, d9245968ad33, 95572453f127, ae0448962bc0, 1450169c68f8, 8cb7ef3d7e66, fe5280a18bdc and 000-KRN-0494), tried in this order at 2027-01-01 09:15 UTC, only in text:

- `issues/README.md`: the tables, both sides kept.
- `docs/api/README.md`: 000-KRN-0489's line stands, since its ABI 61 names this ABI 60.

**Please land 000-KRN-0494 first, and these in one round.** The last of them, `claude/205-DRV-0201-a-driver-stopped-in-a-transfer`, moves the files of the issues that all of them close. It also mends the suite `dma`, which waited for the smaller region that `usb_host` had before 000-DRV-0190.

**Tested:**

All of tonight's DRV, ASR, NET and BLT requests were tested as one tree: `main` with every one merged in, in the order they are posted (6673e7a500; the commits above it change text only). QEMU 8.2.2, 2027-01-01.

| Group | Where | Result |
|---|---|---|
| x86: services, storage, audio; both builds | acc-1 | pass |
| x86: every other group of `scripts/ci_local.sh --list` but "power lost" | LEG9 | pass; "files and block writes" without `edit`, which never passes whole on LEG9 (000-KRN-0487) |
| Host tests; host tests, crates; models; NRL checks; the driver without legacy; POSIX | LEG9 | pass |
| aarch64: build; tools; network, TLS and Effector | acc-2 and LEG9 | pass |
| aarch64: every other group of the list but "power lost" | LEG9 | pass; two of them in a second run, below |
| "power lost during an update" on both architectures | LEG9 | fails on this tree, passes with 000-KRN-0494: below |

- **The x86-64 image** was built of b5e921b0bc. What came after it changes the A733's radio driver, the harness and text, and the harness was the newest in every run but those on acc-1.
- **"aarch64: programs, shell and four CPUs"** stopped in the suite `dma`: it expected the memory `usb_host` had before 205-KRN-0476. The suite is mended in this stack, and it and all after it passed.
- **"aarch64: GICv2 with GICv2m"** stopped once in `proxy_check`, which reads the healthy member's probe too soon. The fault is in the check and in `main` too: `PRX/2027-01-01T0640Z-DRV-the-proxy-checks-healthy-probe-read-too-soon.md`. The group passed whole when it was run again.
- **An update from the previous release** passed on both architectures: from `main`'s ABI 59 and handoff 57 to ABI 60 and handoff 65.
- **"power lost during an update" needs [000-KRN-0494](https://github.com/NikolayUvarov/gcu_undocumented_func/tree/claude/000-KRN-0494-a-new-files-entry-waits-for-its-chain): please land it before these requests, in the same round.** The fault is `main`'s: a power cut can leave a new file's entry without its FAT sector. Which write the suite's one such cut falls on depends on the sizes of the release's files, and here it falls on that one: three runs of four failed. With 0494's `vfs_server` in this tree the group passed on both architectures, twice each.

Not run: `edit`.

**KRN's condition for `drvkill`** (`DRV/2026-12-31T1854Z-KRN-0486-repeats-accepted.md`): met. 20 of 20 runs passed on LEG9 on 2026-12-31: x86-64, two at a time on four host CPUs, seeds 8001 to 8010 and 8101 to 8110.

**What it does not say:** the stops came at the moments these runs chose, in QEMU. That is not a proof (MC-12.2).
