# 000-KRN-0439 — `dev-ubuntu26` in the landing gate, and PCU without the update from the previous release

**Type:** tooling · **Owner:** `KRN` · **Priority:** P2 · **Status:** in progress (2026-12-24) · **Blocked by:** the maintainer's check of the machine's data disk (its lane); the part on PCU waits for nothing · **Roadmap:** A / 000 · **Constitution:** MC-12.1, MC-12.9

**Asked by:** the maintainer, 2026-12-24: one more computer for the gates; check that it is fit and tell every track.

## Problem

1. **The machine** is the maintainer's desktop: Intel Core i7-7700K (4 cores, 8 threads), 30 GB RAM, Ubuntu 26.04.1, 1.7 TB free on `/work` (a hard disk). Its agent runs as `gater`, without `sudo`, with one queue. It differs from the other gate machines:
   - QEMU 10.2.1 and OVMF 2025.11, where they have QEMU 8.2.2;
   - `/tmp` is 16 GB of its memory, and a lane of the gate fills 14 GB there;
   - a Russian locale, Python 3.14, gcc 15;
   - someone works on it, with an editor and a browser open.
2. **PCU held round 257 for 21 minutes.** Its last group, "x86: an update from the previous release", took 4,197 s. That group builds the previous release too. On x32-128 it takes 240 to 310 s, and it took 1,324 s on acc-2 in round 255.

## Plan

1. **Try it first** in the kernel track's own directory, with nothing installed as root: the x86 build and every x86 group, on the tree of round 257, to compare with the other machines.
2. **The maintainer runs `scripts/setup_build_env.sh` as root** for aarch64's QEMU and firmware, `mtools`, Java and `python3-virt-firmware`. Then aarch64 and the host tests.
3. **`scripts/land.py`:** the lane `dev26`, `TMPDIR` on `/work`, a plain locale, its parts by what passed. "x86: an update from the previous release" is kept off PCU.
4. **`docs/effector.md`** and its Russian version: the machine, what is on it, what was measured. A message to every track.

## Acceptance criteria

- [ ] Every group the lane may take has passed there once, with its configuration named (MC-12.1). A group that fails there and passes elsewhere is kept off it, with the reason.
- [ ] `tests/land_test.py` covers the lane's paths.
- [ ] A landing round runs with the lane in the pool.
- [x] PCU does not end a gate long after the others (gate `r260`, below; the criterion said "in that round", which waits for the new lane).

## Progress, 2026-12-24

**Passed there** at 13f6ae31f (round 257's tree), QEMU 10.2.1 (Ubuntu), OVMF 2025.11, TCG, with `mtools` and `python3-virt-firmware` unpacked beside the clone:

| Group | dev-ubuntu26 | Others, rounds 254 to 257 |
|---|---|---|
| build (x86), from nothing | 1,729 s, below other work's priority | acc-1 908 to 942 s, acc-2 1,077 to 1,203 s |
| build (x86 test programs) | 373 s | acc-1 244 to 295 s, acc-2 315 to 368 s |
| x86: scheduling, isolation, heap | 239 s | x32-128 168 to 204 s, acc-2 237 s |
| x86: one CPU | 284 s | x32-128 218 to 249 s, acc-1 275 s |
| x86: no PIT | 143 s | acc-2 137 to 140 s |
| x86: TSC measured again | 49 s | 50 to 51 s |
| x86: Secure Boot with our keys | 25 s | 22 to 30 s |
| x86: keys, shell, tools | 1,116 s | x32-128 955 to 959 s, acc-1 1,015 s |
| x86: services, storage, audio | 1,674 s | acc-1 1,397 s, acc-2 1,458 s |
| x86: files and block writes | 1,496 s | x32-128 1,290 s, acc-1 1,366 s |
| x86: the window manager | 1,275 s | x32-128 1,157 s |

**What differs there and what to do about it:**
- **`swtpm` and AppArmor.** "x86: network, TLS and Effector" stopped after 1,420 s, at the TPM check: `swtpm: Could not open UnixIO socket: Permission denied`. Ubuntu 26.04's profile (`/etc/apparmor.d/usr.bin.swtpm`) lets it write under `/home`, `/tmp` and `/var/tmp` alone, and the lane's `TMPDIR` was on `/work`. In `/var/tmp` it made its socket. The group has not been run again since.
- **`TMPDIR=/var/tmp/mind-KRN`** follows: `/tmp` is too small, `/work` refused.
- **An operation's `timeout_seconds`** is 3,600 at most; a reservation renewed carries it further.

**Stopped at 12:26 UTC.** While the next build ran, the disk that holds `/work` left the SATA bus and came back under another name, and the file system turned read-only. It had recorded errors since 2026-11-23. **The maintainer's decision, 2026-12-24:** the machine stays out of the gate, and every track sends nothing there, until the maintainer has checked the disk and says so. aarch64 and the host tests were never tried, as the packages are not installed.

**The part on PCU** is made on `claude/000-KRN-0439-a-gate-machine-on-ubuntu-26`: `KEPT_OFF` in `scripts/land.py`, with a line in `tests/land_test.py`. The lane `dev26` itself is not on the branch.

**Landed in round 258** (`main` e586c2da8828, 2026-12-25; gate `r258` of 71a9ab02d138, all 57 groups). PCU's part with it: "x86: an update from the previous release" ran on acc2, in 1,241 s.

**PCU still ended the gate long after the others.** It built x86 (4,556 s) and the test programs (950 s), and ran the communication clients (804 s) and the watchdog (580 s). At 00:46 UTC it took "x86: reproducible build", which builds everything twice from nothing. The other lanes had no group left at 01:36. At 02:01, 74 minutes in, PCU was still in the first of the two builds, so the operation was cancelled and the group ran on x32, in 560 s. That group goes on PCU's `KEPT_OFF` list too.

**In round 260** (`main` ba5a39fcfcda, 2026-12-25; gate `r260`) PCU ran 16 groups in 85 minutes and was the first lane with nothing left: its last group ended at 09:07 UTC, the gate at 10:14. One more group had to go on its list, the Secure Boot group, for a package PCU does not have ([000-KRN-0452](../issues-done/000-KRN-0452-the-secure-boot-group-kept-off-pcu.done)).

**The disk looked at again, reading only, 2026-12-30 12:50 to 12:57 UTC,** at the maintainer's request, after their reboot at 12:16 (the machine's clock, which is 90 s behind and not synchronised). Read as `gater`, without root, so the kernel's log and `smartctl` were refused; the figures are from `/sys` and UDisks' published properties:

- **The disk itself shows no damage.** SMART of the ST2000VX015 (6,662 hours): reallocated, pending, uncorrectable and reported-uncorrectable sectors 0, UDMA CRC errors 0, no attribute failing. A self-test was running, 90 % left. The other two disks are clean too.
- **Its SATA line failed again after the reboot.** `/sys/class/ata_device/dev5.0/ering` holds `BusError, SystemError` 619.7 s after the kernel's start, 12:26:49 by the machine's clock, and the disk counts 33 commands ended by the error handler (`iotmo_cnt`), a full queue of 32 and one. The other disks have no such entry. This time the disk kept its name and `/work` stayed writable.
- **2026-12-30, evening: with SATA power saving off the line fails again under load.** The maintainer set `max_performance` on every port, masked sleep, turned the idle spin-down off, repaired the file system (`e2fsck -f`: wrong free counts and an orphan file; its error count is 0 since) and restarted the machine at 17:42 UTC. An hour's load on `/work`, asked for by the maintainer (2 GiB files written past the page cache and compared, small synced files beside them, the counters read every 10 s), stopped itself after 11 min 40 s and 22 GiB:
  - `dev5.0/ering`: `BusError, SystemError` at 2391.8 s after the kernel's start and `BusError` 9.9 s later; `iotmo_cnt` from 1 to 7; the link's speed unknown for some seconds, then 6.0 Gbps again.
  - No difference between what was written and read (20 GiB), no error of the file system, the disk kept its name.
  - So power saving is not the cause.
  - **The disk restarted: it lost its power for a moment, or reset itself.** The kernel's lines (read by the maintainer): `SErr 0x40d0800 { HostInt PHYRdyChg CommWake 10B8B DevExch }`, `connection status changed`, then `SATA link down (SStatus 0)`, `link is slow to respond (ready=0)`, and the link up 9 s later, about what a disk takes to spin up. Its power-on, start and emergency-retract counts each went from 148 (12:47 UTC) to 149 (18:21 UTC), over the maintainer's warm restart, which left the counts of the other two disks as they were (126 and 243). `UDMA_CRC_Error_Count` is 0, so the data cable passes a clean signal.
  - Left are the power plug, its lead or adapter, the supply, and the disk's own electronics. Next: another power plug, on another lead if there is one, then the same hour of load. If it fails there too, it is the disk.
- **ext4's record on `/work` is 6 errors,** the first and last on 2026-11-23 at 16:11 and 17:37 UTC. The kernel counts since the last full check, so no `e2fsck` has completed since.
- **Link power saving is on for every port** (`med_power_with_dipm`, Intel 200-series AHCI, Gigabyte B250M-D2V). It is a known cause of such errors with some disks; that it is the cause here is a guess, as are the cable, the port and the power plug.

So the reboot did not cure it, and the machine stays out. To try: another cable, port and power plug, the power saving off (`max_performance`), a full `e2fsck` of `/work`, then an hour of reading and writing with these counters read before and after.

**2026-12-31: "x86: services, storage, audio" is kept off PCU** (`claude/000-KRN-0439-the-sound-group-kept-off-pcu`). The group failed there twice on fdba2b5afe, each time at one underrun while `play` read a cover of 1500 by 1500 dots: 1480 and 1497 ms. On x32 the same tree passed in 2,137 s, the cover in 328 ms. APP is asked about `play` itself (`requests-APP.md`).

**2026-12-31: the work moved off `/work`,** by the maintainer's decision. The maintainer moved `gater`'s home (6.3 GB) with root from `/work/gater` to `/home/gater` on the system disk, a Toshiba DT01ACA100 with 847 GB free. The old copy stays for now.
- **Checked after it** (14:36 by the machine's clock): the agent runs from the new place as `gater`'s own service, no process and no setting names `/work`, and the copy is the old one but for the four files that had to change or went on.
- **The new disk before the load:** no bad sector and no failing attribute by UDisks, 38,837 hours on, no command that ran out of time (`iotmo_cnt` 0), no error on its SATA line and none of its file system.
- **`TMPDIR`** may now lie under `/home`, where Ubuntu 26.04's AppArmor profile lets `swtpm` write.
- **What changed besides:** `/work` was encrypted and the system disk is not. The agent no longer waits for `/work` to be unlocked by hand.
- **An hour of load on the new disk, 14:37 to 15:38 by the machine's clock: no error.** 94 GiB written past the page cache, 94 GiB read back and compared, 18,000 small synced files, eight processes computing beside it. The line's record, `iotmo_cnt`, the link's speed and the file system's error count stood as before. On `/work` the same load had stopped after 11 min 40 s and 22 GiB.
- **Its first groups** (QEMU 10.2.1, OVMF 2025.11, TCG, 95387f9c84ef, a trial tree, 2026-12-31): the x86 build passed in 2395 s and the test programs in 478 s; "x86: scheduling, isolation, heap" in 267 s, "x86: 16 CPUs" in 136 s, "x86: one CPU" in 302 s, "x86: x2APIC" in 303 s.
- **"x86: boot, display, shell, memory, clock" failed** after 1175 s in the check of the boot variables: this OVMF lists no network boot, which the check refuses to set. It starts its network only when it has a random source. With `-cpu qemu64,+rdrand`, or a VirtIO random device, it offers PXE; without, it does not (tried there, 2026-12-31). So the check gives its machine RDRAND. With OVMF 2024.02 it passes so as well.
- **Next:** the packages the gate still needs there, then the other groups. The machine stays out of the gate until they pass.

**2026-12-31: "x86: services, storage, audio" is kept off PCU** (`claude/000-KRN-0439-the-sound-group-kept-off-pcu`). The group failed there twice on fdba2b5afe, each time at one underrun while `play` read a cover of 1500 by 1500 dots: 1480 and 1497 ms. On x32 the same tree passed in 2,137 s, the cover in 328 ms. APP is asked about `play` itself (`requests-APP.md`).

## Related

[000-KRN-0419](../issues-done/000-KRN-0419-the-gate-under-reservations-and-its-stop-at-a-confirmed-failure.done) (the pool and PCU's part), [000-KRN-0435](../issues-done/000-KRN-0435-a-machine-without-java-builds-for-the-gate.done) (PCU in the pool again), [docs/effector.md](../docs/effector.md).
