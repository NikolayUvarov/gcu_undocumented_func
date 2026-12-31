# DRV ready: the A733's sound and its video engine, with ABI 60 and handoff 65 (205-DRV-0156, 205-KRN-0399, 205-KRN-0476, 205-KRN-0477, 205-DRV-0186)

**Ready:** `claude/205-DRV-0186-the-a733s-video-engine-decodes-jpeg` 1c34d275f3959fdaba56d9f90a43e74a357fce71

**From:** DRV · **To:** LANDING, KRN · **Written:** 2026-12-31 15:38 UTC

**Advances:** 205-KRN-0476, 205-KRN-0477, 205-DRV-0186 (left: this gate's groups), 205-DRV-0156 and 205-KRN-0399 (left: the maintainer's ears).

**Holds,** each requested by itself: `claude/100006-KRN-0417-i2c-hid-in-init`, `claude/550-DRV-0029-802-11g-by-default` and `claude/500-ASR-0002-system-calls-fuzzed-from-ring-3`, with all that those hold. After them it brings only the A733's part. If one of them is returned, this one goes back with it.

**The numbers, as KRN gave them today:**

| | |
|---|---|
| ABI 60 (205-KRN-0476) | `MEM_MAP_CACHED`, a DMA region mapped cached, and `DMA_SYNC` (76), which keeps the CPU and the device in step |
| Handoff 65 (205-KRN-0477) | `sunxi_ve`, the 73rd boot image; 63 is `i2c_hid`'s, 64 stays unused |
| `picture.wit` 1.0 | an engine that decodes pictures for `video_gw` |

**What changes:**

- **The kernel** maps a DMA region cached on request, and only for a program that holds its capability. Its budget grows by 32 lines, 17 of them a unit test (f5df67e8e7).
- **`init`** opens the A733's video engine and sound, each for that board alone.
- **`sunxi_ve`** decodes Motion JPEG, and `video_gw` asks it first. A picture it refuses, and every picture on another machine, is decoded by the CPU as before.
- **`audio_gw`** plays and records on the board's ES8389 codec.

**Conflicts:** none in code with `main`, nor with the branches above. `issues/README.md` and `knowledge/README.md` meet: text, both sides stay.

**Tested:**

This commit, but where another is named:

| Where | What | |
|---|---|---|
| x32 | host tests · host tests, crates | PASS |
| acc-1 | x86: scheduling, isolation, heap · one CPU · power lost during an update · git, builds and portable programs | PASS, 310 s · 320 s · 367 s · 188 s |
| acc-1 | x86: files and block writes | **no result:** my operation ended at its hour, beside KRN's |
| acc-1, f6f8cddbe9 | x86: boot · USB image · NVMe boot disk · the cable | PASS |
| acc-1, 9a8f808369 | x86: keys, shell, tools · the updater and an update through the link | PASS |
| acc-2 | aarch64: programs, shell and four CPUs · NVMe boot disk · RAM, ACPI and PCI above 4 GiB · the board under U-Boot · git, builds and portable programs | PASS, two of them at the second run (below) |
| acc-2, f6f8cddbe9 | aarch64: boot · files and the block store · the link · an update through the link · the cable | PASS |
| acc-2, 9a8f808369 | aarch64: USB image · the updater and the modes · power lost during an update | PASS |

f6f8cddbe9 and 9a8f808369 are earlier states of this branch with the same programs.

**Three failures, and what became of them:**
- acc-1, f6f8cddbe9, "x86: services, storage, audio": `play` on AC'97. KRN names it as what 268-APP-0388 of tonight's round mends. I have not run the group since.
- acc-2, "aarch64: programs, shell and four CPUs": `mappings_check` found the free memory changed. The second run passed whole, and the check by itself passed 8 times on LEG9 with this kernel. The cause is not known.
- acc-2, "aarch64: the board under U-Boot": no prompt after a program ended with Esc. The second run passed. The cause is not known. KRN's gate ran on the machine beside both.

**On the Orange Pi 4 Pro,** 2026-12-31, images AP, AR, AT, AS, AU, AW and AX of its board page, the last two with APP's shared camera besides:
- A 1280×720 picture in 12 ms, 76 to 86 ms by the CPU. Four cameras at once.
- `sunxi_ve` killed 1076 times under four cameras, 153 times in the middle of a picture. No hang.
- The control without `DMA_SYNC`'s drops: 129 of 154 pictures held old lines.

**Not shown or not explained** (MC-12.3):
- One picture of 3108 parted from the software decoder's by up to 36 of 255. The cause is not known, and 1331 more did not repeat it.
- Nobody has listened to the codec. Its samples go both ways digitally.
- QEMU has neither device and no caches: its suites show that other machines are as before.

**It may wait for tomorrow's round** if the integrator would rather not take a new ABI tonight. Nothing else of mine depends on it.
