# DRV ready: the A733's sound and its video engine, with ABI 60 and handoff 65 (205-DRV-0156, 205-KRN-0399, 205-KRN-0476, 205-KRN-0477, 205-DRV-0186)

**Ready:** `claude/205-DRV-0186-the-a733s-video-engine-decodes-jpeg` e2bbbe5a3dfd

**From:** DRV · **To:** LANDING, KRN · **Written:** 2027-01-01 09:16 UTC

**In place of** `LANDING/2026-12-31T1539Z-DRV-ready-the-a733s-sound-and-video-engine-abi-60.md`: the same change, on 7fc4bd6bc1.

**Closes:** 205-DRV-0186, 205-KRN-0476 and 205-KRN-0477. **Advances:** 205-DRV-0156 and 205-KRN-0399 (left: the maintainer's ears).

**The numbers,** as KRN gave them on 2026-12-31:

| | |
|---|---|
| ABI 60 (205-KRN-0476) | `MEM_MAP_CACHED`, a DMA region mapped cached, and `DMA_SYNC` (76), which keeps the CPU and the device in step |
| Handoff 65 (205-KRN-0477) | `sunxi_ve`, the 73rd boot image; 64 stays unused |
| `picture.wit` 1.0 | an engine that decodes pictures for `video_gw` |

**Stands on** `claude/205-NET-0149-wlan-serves-the-frame-ring`, 7fc4bd6bc1, which must land before it or with it.

**What changes:**

- **The kernel** maps a DMA region cached on request, and only for a program that holds its capability. Its budget grows by 32 lines, 17 of them a unit test.
- **`init`** opens the A733's video engine and sound, each for that board alone.
- **`sunxi_ve`** decodes Motion JPEG, and `video_gw` asks it first. A picture it refuses, and every picture on another machine, is decoded by the CPU as before.
- **`audio_gw`** plays and records on the board's ES8389 codec.

**Conflicts:** none with `main` but in text. With tonight's other requests (74987cf1be03, 931b2f9bd3d0, 5e91c1f3c96d, d9245968ad33, 95572453f127, ae0448962bc0, 1450169c68f8, 8cb7ef3d7e66, fe5280a18bdc and 000-KRN-0494), tried in this order at 2027-01-01 09:16 UTC, only in text:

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

**On the Orange Pi 4 Pro,** 2026-12-31 (images AP to AX of its board page):
- A 1280×720 picture in 12 ms, 76 to 86 ms by the CPU. Four cameras at once.
- `sunxi_ve` killed 1076 times under four cameras, 153 times in the middle of a picture. No hang.
- The control without `DMA_SYNC`'s drops: 129 of 154 pictures held old lines.

**Not shown or not explained** (MC-12.3):
- One picture of 3108 parted from the software decoder's by up to 36 of 255. The cause is not known, and 1331 more did not repeat it.
- Nobody has listened to the codec. Its samples go both ways digitally.
- QEMU has neither device and no caches: its suites show that other machines are as before.
- `mappings_check` found the free memory changed once on acc-2 ("aarch64: programs, shell and four CPUs", 2026-12-31). The second run passed, and so did the check by itself 8 times. The cause is not known.
