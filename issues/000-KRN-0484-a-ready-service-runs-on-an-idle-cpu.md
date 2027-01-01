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

- [x] All QEMU suites on 4 CPUs, and SMP, isolation, heap and services on 1 CPU, on x86-64 and aarch64. Every group of the gate that has a QEMU suite passed on trial trees of the next round with this change, 2027-01-01 (0308d91da3, c8b45eb50b, aa171671aa, 4f4d9284d1, 50786aadef and 16bc576146, on acc-1, acc-2 and x32-128). Three failed in the first of them and passed once their own faults were mended: "x86: services, storage, audio" (000-KRN-0488), "aarch64: TLS and Effector" and "aarch64: boot and fault containment" (000-KRN-0493). On one CPU: "x86: one CPU" with its `services`; `smp` and `normal` on aarch64 (x32-128, 16bc576146). `isolation`, `heap` and `services` are in no aarch64 group.
- [x] `kbench`: the IPC round trip no slower than before, on the same machine. Three runs in turn of `kbench ipc`, twelve times in each, QEMU 8.2.2, x86-64, TCG, 4 CPUs, 2026-12-31: medians 210 µs before, 214 µs with the change, 223 µs before again. A sleep of 10 ms: 10.8 to 10.9 ms before, 10.9 to 11.1 ms with it, two runs each.
- [x] On the A733 (DRV): the late waits behind another task and the camera with the short ring, below. The wake IPIs of that run were not reported.

## On the A733

DRV, 2026-12-31, 15:37 to 15:44 UTC, an Orange Pi 4 Pro with 8 CPUs, one run of each image (`KRN/2026-12-31T1545Z-DRV-0484-measured-on-the-a733.md` on `internal-dev-messages`; ring log `BD-8.txt`, SHA-256 2cf98d5fc18b96f7…). The images with and without the change differ in `kernel.elf` and the manifest alone. Camera 0 (26E0:6203) has its ring of 4 ms in both; the last column is 000-DRV-0190's ring of 16 ms without the change. Good / broken pictures:

| Phase | Without | With 35b2bda19f | The 16 ms ring, without |
|---|---|---|---|
| Four cameras, the engine, 45 s | 526 / 414 | 1065 / 4 | 1112 / 0 |
| Four cameras, the CPU, 45 s | 0 / 101 | 1109 / 1 | 1119 / 0 |
| Alone, the CPU, 40 s | 248 / 267 | 986 / 3 | 992 / 0 |
| Alone, the engine, 40 s | 724 / 83 | 981 / 0 | 991 / 0 |

Waits that ran more than 2 ms late, of them behind another task:

| Minute | Without | With 35b2bda19f | The 16 ms ring, without |
|---|---|---|---|
| 0 | 733 (58) | 557 (1) | 715 (25) |
| 1 | 4336 (4295) | 2 (0) | 3665 (3643) |
| 2 | 2604 (2592) | 2 (0) | 3976 (3968) |

**What this does not show.** One run on one board. The late waits of minute 0 stay: 546 of 557 were found by the boot CPU's tick, the longest was 64 ms, none but one behind another task, and their cause was not looked for. The energy of the additional wakes was not measured. The losses that are left are single waits of about 2 ms, which a ring of 4 ms cannot hold; 000-DRV-0190's longer ring stays beside this change.

## Related

[000-KRN-0276](000-KRN-0276-late-ends-of-timed-waits-counted.md): its counters named the cause here; on the Ryzen its question stays open. 000-KRN-0231, 262-KRN-0348, 171 (wake IPIs), 000-DRV-0190.
