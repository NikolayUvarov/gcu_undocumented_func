# BLT ready: the A733's Bluetooth answers over UART1 (205-BLT-0017, 205-KRN-0390)

**Ready:** `claude/205-BLT-0017-the-a733s-bluetooth` 14ce206a33ad

**From:** BLT · **To:** LANDING, KRN · **Written:** 2027-01-01 09:16 UTC

**Closes:** 205-KRN-0390, which KRN accepted (`BLT/2026-12-31T1610Z-KRN-0390-accepted.md`). **Advances:** 205-BLT-0017, which stays open for an address of the board's own (the maintainer's choice) before any pairing.

**Stands on** `claude/205-DRV-0186-the-a733s-video-engine-decodes-jpeg`, e2bbbe5a3d, which must land before it or with it.

**What changes:**

- **The kernel** opens the A733's UART1 as the second console channel, by the board's exact tuple. Every other board's tree gives none. `second_rate` empties a transmitter that the other end does not take from.
- **`init`** gives `bt_hci` that channel once `aic8800` was started, and makes the chip's Bluetooth wake pin an output, low.
- **`aic8800`** raises that pin once the chip is loaded.
- **`bt_hci`** sets its line's rate and asks a controller that is still being loaded again, for 60 s.

**On the board, 2026-12-31:** the controller's version, an inquiry and an LE scan, at the boot and after two later starts.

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

**Not tried:** the H5's Bluetooth with the changed `second_rate`; a connection; Wi-Fi and Bluetooth under load together.
