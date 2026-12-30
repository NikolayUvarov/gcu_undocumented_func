# 10 — The gate's suites beside builds on one machine: why an IDE-polled boot ran out of time, and what fixed it

**Revision:** 2026-12-16, `main` 02e22b577. **Track:** `KRN` (the landing queue's integrator). **Why:** two gates of round 243 failed in their boot and storage suites on x32-2. Each time, the failure coincided with another lane of the same machine building. The cause and the fix (000-KRN-0397) are recorded here, so that a failure of this shape is not taken for a regression of the candidate, nor rerun blind.

**Configuration:**
- **Gates.** r243d, r243e and r243f, run by `scripts/land.py gate --preset pool`.
- **Machines.** x32 and x32-2 are two lanes of one Effector machine (32 cores), sharing its disks. acc1 and acc2 are machines of their own.
- **Emulator.** QEMU under TCG.
- **The x86 guests' disk.** IDE, driven by the `ata` service.

## 1. What `ata` does: it polls the IDE status, and that costs a tick under load

Source: `ata/src/ide.rs` and `ata/src/main.rs` at `main` 02e22b577.
- `ata` takes no interrupt. For each command it polls the status without pause for `SPIN_NS` (2 000 000 ns, `ide.rs` line 15), then between sleeps.
- A sleep is `mind::time::sleep(1)` (`main.rs` line 27). It ends at a tick, not after 1 ms.
- A read that QEMU answers within 2 ms costs no tick. One that takes longer costs at least one.

## 2. What the failures showed

**r243e, lane x32-2, 11:47 UTC.**
- `store_disk_check` ran out of time on `blocks -d 3 pattern 5000`.
- The stuck record of that wait (000-KRN-0214) showed the loader waiting on `ata`. IDE reads took about 2.2 ms each, about 100 a second. So nearly every read cost a tick, and a program load ran past the shell's 8 s command wait.
- At the same time, 11:45 to 11:49, the other lane of the machine, x32, ran its "build (aarch64)".

**r243d.** Its boot failure on x32-2 coincided with the same build on x32, 08:53 to 08:57.

**Earlier, rounds 221 and 222.** Slow IDE starts beside the other lane's builds were seen already (000-KRN-0349).

**What this does not show.** The IDE read time was not measured without the build beside it on that machine in the same gate. "The build slows QEMU's IDE emulation past 2 ms" is the explanation the coincidences support, not a measurement of one variable alone (MC-12.2).

## 3. The fix, and what r243f showed

000-KRN-0397 (`scripts/land.py`, on `claude/000-KRN-0397-builds-before-shared-suites`):
- Each lane on a machine with more than one lane builds every architecture its groups may read before it runs any suite.
- It then waits, for up to an hour (`BUILDS_WAIT`), until no lane of that machine is still building.

r243f (candidate 70e9be57ac32, gated with that script) shows the order:
- x32 and x32-2 built x86 at 12:30, the x86 test programs at 12:31 and aarch64 at 12:37 to 12:38, all before any suite.
- No suite on either lane failed while the other built.
- "x86: services, storage, audio" passed on x32 at 13:57 (1280 s). The boot group passed on acc1 at 13:44.

The gates of rounds 244 to 257 (2026-12-16 to 2026-12-24) ran the boot group 15 times, 8 of them on x32's lanes, and it passed each time in 1,641 to 1,776 s. No image was built beside it on its machine in 14 of them. In r250, started again under the same tag, x32 built its three images beside x32-2's boot group, which passed too. These are samples, not a bound.

**The same shape beside another track's build, 2026-12-24.** 000-KRN-0397 orders the lanes of one gate; it does not see what another track runs on the machine.
- "x86: files and block writes" (branch ca43da4ac, acc-1, no gate) failed at 16:15:40 UTC: `df` had no answer within 8 s.
- The stuck record: the shell waited for `vfs_server`, that for `ata`, and the CPUs were halted. The IDE disk did 49 reads in two seconds of the guest's time, 5.6 ms of QEMU's device time each.
- APP's operation had started on acc-1 at 16:14:43, a build by 16:15:43. The load average was 13.8 a minute later, against 5.5 over five minutes.
- The group passed on x32-128 in 1,322 s, on a later state of the same branch (8b660d53f). As in section 2, this is a coincidence in time, not a measurement of the build's effect alone.

## 4. What to do with a failure of this shape

- **Check for an overlap first.** When a boot, storage or shell-wait check fails on a lane that shares its machine, compare its time with the other lane's build lines in the gate's log, before taking it for a regression.
- **If they overlap,** rerun that group alone once. That is the gate's own rule ([docs/effector.md](../docs/effector.md), section 1).
- **Not tried.** Driving IDE by its interrupt in `ata`, which would take the tick out of each slow read. If the overlap is ever seen again with 000-KRN-0397 in place, that is the next thing to try.
