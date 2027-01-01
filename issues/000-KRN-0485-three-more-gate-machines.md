# 000-KRN-0485 — Three more machines for the landing gate: `un-i9`, `un-i7-930` and `un-MS-7808`

**Type:** the landing queue · **Owner:** `KRN` · **Priority:** P1 · **Status:** in progress (2026-12-31) · **Blocked by:** none · **Roadmap:** A / 000 · **Constitution:** MC-12.1, MC-12.9

**Asked by:** the maintainer, 2026-12-31: the machines are in Effector, prepared by [effector-new-machine.md](../docs/effector-new-machine.md), and the kernel session does the final setup.

## The machines

Read on them through Effector on 2026-12-31. The user is `gater`, without root.

| Agent | Processor | Memory | System disk | System | Queues |
|---|---|---|---|---|---|
| `un-i9_5c30140bf806` | Core i9-9900K, 8 cores, 16 threads | 45 GB | SSD, 297 GB free | Ubuntu 26.04.1, QEMU 10.2.1, OVMF 2025.11 | 3 |
| `un-i7-930_3bc8f5365081` | Core i7-930 (2008's design, no AVX, no AES), 4 cores, 8 threads | 17 GB | hard disk, 408 GB free | Ubuntu 26.04.1, QEMU 10.2.1, OVMF 2025.11 | 3 |
| `un-MS-7808_791569e096e0` | Core i7-3770 (AVX, no AVX2), 4 cores, 8 threads | 15 GB | SSD, 296 GB free | Ubuntu 24.04.1 | 1 |

`/tmp` is in memory on Ubuntu 26.04, and its AppArmor profile lets `swtpm` write in the home. So the gate's `TMPDIR` lies in `~/tmp` there (000-KRN-0439).

## Plan

1. **Packages** are the administrator's, by a file that can be run again at any time (the maintainer's rule, 2026-12-31). `check-gater.sh`, another project's script, checks the user, the agent, KVM, Rust and eight packages. `scripts/gater_addon.sh` is our addon to it: it installs what our builds and suites need beside them and is missing, holds QEMU and the firmware, and checks. `--check` is for `gater` and changes nothing.
2. **An hour of load** on each before it is trusted. `scripts/gater_diag.sh` looks a machine over and loads it, by what its user may see: root everything, another user without SMART and the kernel's log, which it says before and after (the maintainer's ask, 2026-12-31).
3. **Measure** on each: the builds, and a group of each part.
4. **Lanes** in `scripts/land.py` for those whose groups pass, with their pace from the measurement until the gates' records tell it (000-KRN-0483), and the machines in `docs/effector.md` in both languages.
5. The tracks are told.

## Acceptance criteria

- [ ] The addon: its check passes on each machine. Passed on `un-i9` and `un-i7-930`, 2026-12-31, where nothing was missing.
- [x] The addon's installing part: tested against stand-ins for `apt-get`, `dpkg-query` and `apt-mark` (a second run finds nothing to do), and with the real `apt-get --dry-run` on Ubuntu 24.04.5 in this session's container. It has not installed anything on a machine yet.
- [ ] The hour of load on each: `GATER_DIAG_OK` as root.
- [ ] The builds and a group of each part measured on each machine.
- [ ] A gate with the new lanes, green.

## Progress — 2026-12-31

**`un-i7-930` is held back.** `gater_diag.sh` as `gater`, 15:38 UTC: the kernel counts 47 requests that the system disk (WDC WD6402AAEX) did not answer in time since the start eight hours before. The two disks of `un-i9` have 0 and 1. Under a build its cores stood at 91 to 94 C. The build there was stopped, and no load is given until root's look at SMART and the kernel's log.

**`un-i7-930` again, 16:38 UTC:** the maintainer replaced the thermal paste and moved both disks from the Marvell 88SE9123 to the ICH10's ports ([hwdocs/marvell-88se9123.md](../hwdocs/marvell-88se9123.md)). An hour of load followed, and 20 minutes more at 17:41 UTC: 88 C at most, no slowing for heat, the file written and read back 15 times (136 s at most for 2 GB, a hard disk), no late request. As `gater`; root's look at SMART and the kernel's log is still to come. The hour itself ended as failed for the script's own fault: Ubuntu 26.04's `dd` cannot read past the cache.

**`un-i9`:** nothing wrong as `gater`: no late request of the system disk, 81 C under two lanes' builds and suites.

**`un-i9`'s hour and 20 minutes more,** 17:03 to 18:24 UTC: the file (4 GB) written and read back 20 times in the 20 minutes, 52 s at most, no late request, no slowing for heat. **One sensor of the board (`gigabyte_wmi`, the fifth) reached 109 C** while the processor was held at its 95 W; likely the voltage regulators, which is a guess, as the driver gives no names. Under a build it shows 88 C with the cores at 64. The maintainer is told.

**`un-MS-7808`,** b53afdc0d4, 2026-12-31, alone, all passed: build (x86) 2546 s, the x86 test programs 761 s, build (aarch64) 2899 s; scheduling 375 s, NVMe 319 s, AVX 171 s, one CPU 395 s, keys, shell and tools 2270 s, Secure Boot 36 s, aarch64 programs 1208 s. Its hour of load is still to come.

**The aarch64 firmware of Ubuntu 26.04** (2025.11-3ubuntu7.4) stops at once on `-cpu max` of its QEMU 10.2.1, before our loader: CPU 0 at 0x5200, the exception vector. Every aarch64 group failed so on `un-i9`. Tried there one by one, up to `BdsDxe`:

| Firmware | `-cpu` | |
|---|---|---|
| 2025.11 | `max`, also without LPA2, SVE and SME, or pointer authentication | stops |
| 2025.11 | `cortex-a72`, `cortex-a710`, `neoverse-n1`, `-n2`, `-v1`, `a64fx` | starts |
| 2024.02-2ubuntu0.10, Ubuntu 24.04's | `max` | starts |

So `scripts/fetch_aavmf.sh` gives the suites Ubuntu 24.04's firmware where the system's is 2025 or newer: fetched once, checked by SHA-256, without root. It is also the firmware of CI. The suites take its directory from `MIND_AAVMF`.

**`un-i9`, x86:** four groups of eight failed at timed waits while the second lane built beside them (a load of 42 on 16 threads). The gate never does that (000-KRN-0397). `dev-ubuntu26`, with the same system, passed three of those kinds of groups alone. Run again alone, they passed (below).

**Root's look and 20 minutes of load, the maintainer, 2027-01-01** (`gater_diag.sh` as root, then `--load 20`):

| Machine | The look | The load |
|---|---|---|
| `un-MS-7808` | no fault; 25 CRC errors of the disk's cable over its life | no late request, no fault, the processor 62 C at most, not slowed down |
| `un-i7-930`, its cable in another port and new thermal paste since its failure | no fault, one late request in 15 hours | no fault, no new late request, 85 C at most |
| `un-i9`, BIOS F17a of 2025-06-12, microcode still 0xf8, both limits of power still 95 W | no fault | no fault, not slowed down, but **the board's fifth sensor reached 119 C**, 10 more than before the update |
| `dev-ubuntu26` | `gater` not in the group `kvm`; its clock 89 s behind, as the machine's own firewall refused what went out to the time servers (the maintainer mended both: 0.3 ms at 08:25 UTC); the processor slowed down for its heat for 38 minutes in 38 hours; the faults in the kernel's log are our own host test's, which makes them on purpose | 20 minutes from 08:17 UTC beside its hour of 2026-12-31: no fault in the kernel's log, the processor at its 100 C and slowed down for a third of the time (399 s); a file of 4 GB written and read back 15 times, 173 s at most, as the disk is a hard one. Its verdict stays `FAILED` until the next start, for errors of 2026-12-31 14:28 to 14:30 (+05) on `sdc`, the disk of `/work`, which the gate does not use |

**`un-MS-7808` and `dev-ubuntu26` join the gate** from the round of 2027-01-02 (the maintainer, 2027-01-01): the lanes `ms7808` and `dev26`, x86 and aarch64, neither with the reproducible build, `ms7808` without the sound group too, and neither with the two x86 groups that put a release through the emulated cable (below). `un-i7-930` stays out, as its system lies on a hard disk and it takes 1.6 times acc-1's time.

**`un-i9` before its BIOS update** (the maintainer's plan, 2026-12-31): Gigabyte B360M D3H-CF, BIOS F15 of 2021-11-05, microcode 0xf8, Linux 7.0.0-56, the clock source `tsc`, the governor `powersave`. 9f02a02697 alone, passed: the network, TLS and Effector 3128 s, the files 4099 s, keys, shell and tools 1701 s, the window manager 1430 s; build (aarch64) 1327 s, aarch64's programs 1044 s, boot 220 s, USB image 316 s, NVMe 210 s. "x86: services, storage, audio" failed in its last but one suite, `link`, for the check's own fault: `effector485`'s `log` gives the first 64 KiB of a log that was longer by then (LNK is told).

**`un-i9` after the update,** 2027-01-01, 16bc576146 alone: build (x86) 1030 s, the x86 test programs 451 s, keys, shell and tools 1725 s, where it took 1701 s before, so the update changed nothing in its pace. The board's fifth sensor, every 5 s: 96 C at most in the build, 90 or more for nine minutes, never 100; 45 C in the suites. The board's third sensor shows the processor's own heat, so the fifth is another place; on Gigabyte's boards of that time it is mostly the voltage regulators (`VRM MOS` in the BIOS), which is a guess here.

- [ ] `un-i9` in the gate: after the maintainer's fan, the same build and 20 minutes of load once more, beside 96 C and 119 C.

**`un-MS-7808`,** 2026-12-31: its hour of load passed (62 C at most, the file written and read back 59 times, no slowing down), as `gater`; root's look is still to come. 6add330e08 (a trial tree), alone: boot, display, shell, memory and clock 1972 s, the window manager 1694 s, NVMe 315 s, the USB image 434 s passed. "x86: services, storage, audio" failed in `rec`: the sound broke up into pieces of 0.1 to 0.5 s, as on PCU, so the group is kept off it.

**`dev-ubuntu26`,** 2026-12-31 and 2027-01-01, alone, 3e1f198b2c (a trial tree of the next round): builds 2293, 542 and 2726 s; the network 1564 s, TLS and Effector 1710 s, the files 4408 s, aarch64's network 1089 s and TLS and Effector 1560 s passed. Three groups failed, none for the machine's fault:

| Group | Why | Mended |
|---|---|---|
| x86: services, storage, audio | the cable's check read the first 64 KiB of a longer log, as on `un-i9`; its suites of sound passed | 800-LNK-0072 |
| x86: the updater and an update through the link | `small_store` read the log between two lines | 351-UPD-0072 |
| host tests | the C++ runtime lacks a symbol that Ubuntu 26.04's compiler asks for | DEV is told; the gate runs them on x32-128 alone |

**How fast each is,** beside acc-1, acc-2 and x32-128 in the runs of 2026-12-29 to 31, the median over the groups, and a clean build of the x86 image with its test programs:

| Machine | A group | The x86 build |
|---|---|---|
| `un-i9` | 1.03 times | about 20 min |
| `un-MS-7808` | 1.4 | 52 min |
| `dev-ubuntu26` | 1.55 | about 50 min |
| `un-i7-930` | 1.6 | 60 min |
| acc-1, acc-2 | 1 | 28 and 33 min |

**What they would give,** in simulation by `land.py`'s estimates (it says nothing of runs again): 226 min on the four lanes of today, 189 with `un-i9`, 188 with `dev-ubuntu26` and `un-MS-7808`, 162 with all three. `un-i7-930` adds nothing to these.

**The trial of the next round's tree,** b9b84a90be, 2027-01-01, each machine alone:

| Machine | Passed | Failed |
|---|---|---|
| `un-i9`, its case closed | builds 1025, 458 and 1270 s; the documents of `write` 1452 s; the editor, tables and readers 1168 s; aarch64's TLS and Effector 1421 s, tools 503 s, boot and fault containment 221 s | — |
| `dev-ubuntu26` | builds 2327 and 563 s; the window manager 1494 s; the cable with no words 2569 s; the watchdog 518 s; RAM above 4 GiB 2009 s | — |
| `un-MS-7808` | builds 2384 and 781 s; the window manager 1710 s | the updater and an update through the link, 5931 s: the suite `updater` passed in 3510 s (x32-128: about 1210), then `mindlink put -r` of the release, 162 files of 62 MB, was cut off after its 2400 s |

**The emulated cable is slow on both older processors.** x32-128 puts such a release in 729 to 1146 s and runs "the cable with no words" in about 1230. Each byte of the emulated UART and USB leaves the guest several times, which is likely what costs more on an i7-3770 and an i7-7700K; it is not measured. `KEPT_OFF` in `scripts/land.py` keeps the two groups off both machines.

**`un-i9`'s fifth sensor with the case closed:** 97 C at most in the build, beside 96 with it open. The suites: 52 C at most.

## Related

[000-KRN-0483](000-KRN-0483-the-gate-by-each-machines-pace.md), [000-KRN-0439](000-KRN-0439-dev-ubuntu26-in-the-landing-gate.md).
