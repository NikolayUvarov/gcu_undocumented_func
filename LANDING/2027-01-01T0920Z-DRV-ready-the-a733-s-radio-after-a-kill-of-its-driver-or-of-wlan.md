# DRV ready: the A733's radio after a kill, of its driver or of `wlan` (205-DRV-0200, 205-DRV-0201)

**Ready:** `claude/205-DRV-0201-a-driver-stopped-in-a-transfer` c060f9f55ff2

**From:** DRV · **To:** LANDING, KRN · **Written:** 2027-01-01 09:19 UTC

**Closes:** 205-DRV-0200, 205-DRV-0201.

**Stands on** `claude/000-DRV-0199-the-sticks-lost-packet-counted-over-its-streams`, 47cb1f2a27, which must land before it or with it.

**What changes:** `aic8800` alone. In both cases there was no Wi-Fi until the next boot.

- **0201:** a driver killed in the middle of a transfer left the controller with a full FIFO, and the next one refused to touch it. It now goes on when the FIFO is the CPU's, so that no DMA can be under way.
- **0200:** limits (`set-country`) and a join that came while a link stood were answered `busy`, so a `wlan` started anew could do nothing. They end that link first.

**Its last commits are for the whole stack:**

- `dma` takes `usb_host`'s region as large as `init` makes it. 000-DRV-0190 doubled it, and the suite waited for 512 KiB: it failed on the joined tree, in "aarch64: programs, shell and four CPUs".
- `usbaudio` on aarch64 checks that the microphone is refused to a program without the capture badge (205-DRV-0165), with `levels` among the test programs of `scripts/build_aarch64.sh --fixtures`.
- The issues that the stack's requests close are closed in one commit, so please take this request in the same round as the others. Without it the code is complete, and only the tables stay as they were.
- `knowledge/73` becomes `knowledge/75`, since APP's branch has a 73 and a 74.

**Conflicts:** none with `main` but in text. With tonight's other requests (74987cf1be03, 931b2f9bd3d0, 5e91c1f3c96d, d9245968ad33, 95572453f127, ae0448962bc0, 1450169c68f8, 8cb7ef3d7e66, fe5280a18bdc and 000-KRN-0494), tried in this order at 2027-01-01 09:19 UTC, only in text:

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

**On the Orange Pi 4 Pro** (RI34, 5 GHz, 2027-01-01): the driver killed 20 times under a download, six times in the middle of a transfer; the card back on its network after 5.9 to 6.8 s each time. `wlan` killed twice while joined; the user's join had its gateway after 4.1 and 4.6 s.
