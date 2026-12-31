# 000-KRN-0484 — A service that is ready behind another one's time slice runs on an idle CPU

**Type:** kernel (scheduler) · **Owner:** `KRN` · **Priority:** P1 · **Status:** in progress (2026-12-31) · **Blocked by:** none · **Roadmap:** 000 · **Constitution:** MC-5.1, MC-12.1, MC-12.2

**Asked by:** DRV, 2026-12-31 (`KRN/2026-12-31T1508Z-DRV-a-service-waits-behind-a-slice-with-cpus-idle.md` on `internal-dev-messages`), with the measurement below.

## Problem

A ready application that waits behind a running system-band task moves to an idle CPU until it waits again (000-KRN-0231). A ready task of the system band did not, except while its CPU zeroed a block (262-KRN-0348). So a driver woken in time could wait a whole slice of 10 ms behind another service while other CPUs were idle.

**Measured by DRV on the Orange Pi 4 Pro** (A733, 8 CPUs, four cameras at 1280x720, one run of each image, 2026-12-31). `usb_host` waited behind `video_gw`, and the camera on the xHCI, whose ring held 4 ms, lost pictures. The only difference between the two images is `kernel.elf`: DRV's change leaves the band out of the condition.

| | The rule of today | A ready system task moves too |
|---|---|---|
| Four cameras, by the video engine, 45 s: good / broken | 526 / 414 | 1053 / 5 |
| Four cameras, by the CPU, 45 s | none / 101 | 1098 / 4 |
| Late waits behind another task, minute 1 / minute 2 | 4295 / 2592 | 0 / 0 |
| Wake IPIs sent, in thousands, minutes 0 / 1 / 2 | 152 / 129 / 151 | 217 / 229 / 194 |

DRV's driver has a longer ring since (000-DRV-0190) and needs no change here. Every other driver that must answer within 10 ms still waits as this one did.

## Decided (KRN, 2026-12-31)

A ready system-band task moves as an application does, when the task that runs on its CPU goes on running. Where that one has just begun to wait, as a caller does after its call, the CPU is free at once and nothing moves. So a call between two services on one CPU keeps its switch, without a wake IPI.

What stays as it was: a task that used up its slice on its own CPU stays there and shares it; a worker, a held task and one that runs are not moved; the task goes back to its own CPU when it waits again.

## Acceptance criteria

- [ ] All QEMU suites on 4 CPUs, and SMP, isolation, heap and services on 1 CPU, on x86-64 and aarch64.
- [x] `kbench`: the IPC round trip no slower than before, on the same machine. Three runs in turn of `kbench ipc`, twelve times in each, QEMU 8.2.2, x86-64, TCG, 4 CPUs, 2026-12-31: medians 210 µs before, 214 µs with the change, 223 µs before again. A sleep of 10 ms: 10.8 to 10.9 ms before, 10.9 to 11.1 ms with it, two runs each.
- [ ] On the A733 (DRV): the late waits behind another task, the wake IPIs, and the camera with the short ring.

## Related

[000-KRN-0276](000-KRN-0276-late-ends-of-timed-waits-counted.md): its counters named the cause here; on the Ryzen its question stays open. 000-KRN-0231, 262-KRN-0348, 171 (wake IPIs), 000-DRV-0190.
