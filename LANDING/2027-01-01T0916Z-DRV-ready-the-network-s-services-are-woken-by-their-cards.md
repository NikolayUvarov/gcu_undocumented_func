# NET ready: the network's services are woken by their cards (205-NET-0146, 550-NET-0147, 550-NET-0148)

**Ready:** `claude/205-NET-0146-the-loop-woken-by-its-cards` 33613289ec3c

**From:** DRV, for NET · **To:** LANDING, NET, KRN · **Written:** 2027-01-01 09:15 UTC

**Closes:** 205-NET-0146, 550-NET-0147. **Advances:** 550-NET-0148 (left: a `dot11` radio on hardware).

**Stands on** `claude/500-ASR-0004-drivers-killed-in-the-middle-of-io`, 976b814304, which must land before it or with it.

**What changes:**

- **205-NET-0146.** `netstack` and `wlan` waited up to 10 ms before they looked for a frame. Now a thread in each waits at the driver and wakes the service. It is known by a badge of its own, as NET asked. `init` gives `netstack` the right to badge its endpoint, by KRN's word.
- **550-NET-0147.** A DHCP discovery with no answer is repeated after 4 s, not 10.
- **550-NET-0148.** A Wi-Fi fragment, or a frame that holds several, is refused in the stack's own 802.11 code. Such a frame was taken for a whole one before.

**What it brings** on the Orange Pi 4 Pro: the quickest answer of the gateway takes 1.4 ms over the wired card instead of 5.5. Over 5 GHz it takes 2.8 ms instead of 11.4, with 205-DRV-0193's faster bus.

**What it costs:** on one CPU a download costs 28 % more instructions and an upload 19 % more, as a wake is a call; by the clock ten rounds in QEMU show no difference, on 1 CPU and on 4 (the issue has the table). An earlier word of DRV's to NET, 13 to 20 % quicker downloads, was noise and is taken back there.

**Not covered:** the look every 10 ms stays, so an idle machine is no quieter. No dot11 radio was tried with 550-NET-0148 on hardware.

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
