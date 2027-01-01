# Ryzen 9 5900HX hardware before handover

**Date:** 2026-12-14 · **Assessor:** MOB / Codex · **Roadmap:** H, [213](../issues/213-amd-ryzen-pc.md), [174](../issues/174-full-use-of-pc-hardware.md) · **Constitution:** MC-12.1, MC-12.2, MC-12.3

Hardware support is partial. Keep the USB as the MIND boot medium. Keep both internal disks out of write tests. Prioritize display hotplug, network latency and recovery, then tests that depend on the exact peripherals. Issue closure stays with each owner.

## Scope and reproduction

- Reviewed main at `06d42879e`. Compared live Ubuntu (native x86_64, kernel 7.0.0-44-generic, firmware 5.19 dated 2025-01-18) via Effector against MIND slot B release **202612130732**, source `e1dca78729d1`, ABI 46. The Linux inventory used PCI IDs and drivers, USB topology, DRM, KFD, ALSA, sysfs, the root mount, disk layout and EFI boot entries. Linux observations identify hardware. The native checks below apply only to the named MIND build.
- Boot 149 ran to the last logged timestamp 44,402.114 s. The reason this log ends is unknown. SHA-256 of `boot0149.log` is `88559a892bcbb362720e9bfeb41bdd765cf51f3ad6d12e5377f8771669e67339`, of `hw0149.txt` is `910db942f87401d14763e7d0f90be1062c76b9c95289df76c2e53472a14489d9`. The measurements omit identifiers, networks, private logs and firmware payloads.
- Boot 150 was an owner-approved USB boot with both screens and the serial cable in from the start. The existing Boot0001 was selected once with [boot_switch.py](../scripts/boot_switch.py). Ubuntu Boot0002 was first in BootOrder, followed by 0000 and 0003. No update or NVMe write test. The network ring and the serial log both identify `boot0150.log`, matching device events and times. Slot B reported itself confirmed.
- Use the hardware evidence under each entry. A service starting, a device enumerating and a verified end-to-end operation are separate observations.

## What worked and what is open

| Device | Evidence | Remaining work |
|---|---|---|
| CPU and RAM | Ryzen 9 5900HX, 8 cores with SMT, 32 GiB nominal. Boot 149 hardware report says 16 of 16 started. Boot 150 `cpus` over the cable shows 16 online with XSAVE+AVX and interrupt counts. `free` shows a 31,979 MiB frame pool. `faults` returned no records. | Wake delays below. No memory stress, suspend/resume or forced reset run. |
| Timers and power | LAPIC tick calibrated using ACPI PM, TSC about 3293 MHz. FCH watchdog armed for 30 s. Boot 149 reports S5 status 0x00080800, bit 11 software reset for the **preceding** end. | [213-KRN-0125](../issues/213-KRN-0125-the-amd-fch-watchdog.md), [213-KRN-0329](../issues/213-KRN-0329-the-amd-fchs-record-of-the-last-reset.md) and [213-DRV-0132](../issues/213-DRV-0132-the-bench-boots-end-at-1525-was-the-power-button.md). Verify controlled watchdog and button separately on a dedicated bench. |
| USB storage and two xHCI controllers | AMD `1022:1639` at 05:00.3 and .4, six ports reported per controller. USB boot and logs on Kingston via JMicron `152d:2329` at high speed. [USB keyboards](../issues-done/213-DRV-0061-the-ryzens-usb-keyboard.done) tested previously. | No claim for each socket, SuperSpeed data rates or every hub. See cable and cameras below. |
| Bluetooth | USB `0bda:b85b`, RTL8852B patch downloaded. Boot 149 includes encrypted connections. Boot 150 reconnected a paired HID 0.8 s after the service started, opened HID channels and retried another device. | [700-BLT-0015](../issues/700-BLT-0015-paired-hid-devices-come-back-in-seconds.md) with both devices awake, input and reconnect after sleep, [coexistence](../issues/213-DRV-0052-coexistence-after-association.md) under Wi-Fi load. |
| Radeon display | Cezanne `1002:1638` rev c4. [Both HDMI ports](../issues-done/213-DRV-0113-display-both-hdmi-sockets-lit-at-once.done) exercised previously. Boot 150 used firmware DP-2 2560×1600, HBR ×4 and HDMI-A-2 1366×768. The compositor accepted a 3926×1600 desk at 14.309 s. | See [213-DRV-0127](../issues/213-DRV-0127-the-ryzens-usb-c-displayport.md) below. Review the [boot 153](#boot-153-and-the-three-trial-changes) capture fix for the black frame from boot 152 ([KRN request](../issues/requests-KRN.md#the-screenshot-while-a-desk-is-lent-for-177-app-0094)). |
| Sound | Boots 149 and 150 probe Radeon `05:00.1 1002:1637`, codec `1002:aa01` and report `NO OUTPUT PATH`. The second controller `05:00.6 1022:15e3` opens ALC269VC `10ec:0269`, headphone pin 15 to DAC 02 and mic 18 to ADC 08 (hex), stereo S16, 48 kHz. [Analog output heard earlier](../issues-done/213-DRV-0060-the-ryzens-second-nvme-and-its-analog-sound.done). USB `cafe:4014` attached for playback and capture but played zero packets before removal in 149. | Linux HDMI-A-2 ELD valid with two channels at 32/44.1/48 kHz. [DRV request](../issues/requests-DRV.md#ryzen-digital-audio-mob-2026-12-14) for digital playback. Check actual mic recording, duplex and fallback. [213-KRN-0127](../issues/213-KRN-0127-audio-gw-gets-a-second-hd-audio-function.md) can use this second-function observation. |
| Chipset and power management | Linux exposes k10temp, amd-pstate-epp, AMD-Vi (20 groups), PSP/CCP `1022:15df`, SMBus `1022:790b`, LPC `1022:790e` and a CMOS RTC. MIND sees IVRS and CPPC capabilities. CPPC enable and request read zero in hw0149. | [174](../issues/174-full-use-of-pc-hardware.md) steps 2 and 5. Qualify thermal and frequency policy, idle/wake and per-driver DMA isolation. No evidence here for general PSP, SMBus or hardware video processing services. No separate XDNA NPU enumerated. |

## Disks and TPM

**P1, confirmed documentation mismatch, PRT.** [213](../issues/213-amd-ryzen-pc.md) still describes the October arrangement. Identify by controller, model and partition layout each time. Do not use disk ordinal alone. [PRT request](../issues/requests-PRT.md#ryzen-disk-identification-mob-2026-12-14).

| PCI function | Linux observation | MIND boot 149 |
|---|---|---|
| 01:00.0 `1ed0:2283` | Patriot M.2 P320 128 GB, Windows layout including EFI, Microsoft reserved and NTFS partitions | Primary NVMe identified. `init` said no partition for VFS and gave it none of the disk. This observation does not establish a controller-wide write prohibition. |
| 04:00.0 `1f40:1202` | Netac NVMe SSD 128 GB, mounted Ubuntu root on `nvme1n1p1` | `nvme#1` read-only, sectors 0–2047 read, SHA-256 recorded, GPT recognized. [213-DRV-0105](../issues/213-DRV-0105-the-ryzens-second-nvme-disk-writable.md) needs a disposable disk before any write qualification. |

**P2, confirmed detection gap, KRN and DRV.** Linux reports TPM 2.0, ACPI MSFT0101 bound to tpm_crb. MIND hw0149 reports ACPI TPM2 revision 4, start method 2, control area 0xfd210510. At 0.488 s init reports TPM -1, then at 1.705 s the service says `NO TPM`. [registers](../kernel/src/tpm2.rs) accepts methods 6–8 with a control area and has a PC fallback for method 6. Method 2 has no path. [KRN request](../issues/requests-KRN.md#ryzen-tpm2-start-method-2-mob-2026-12-14) and [351-DRV-0015](../issues/351-DRV-0015-tpm-driver.md). No TPM state changes.

## Wi-Fi and wired networking

**P1, confirmed tail latency and recovery, DRV and NET.** RTL8852BE `10ec:b852` at 03:00.0. Boot 150 applied country UZ, admitted data on 2.4 GHz channel 8 at 7.827 s, joined at 7.967, acquired DHCP and default route on card 2 at 8.958. Effector accepted at 10.500. A transient no-network reply at 7.003 preceded association. Health returned 41 services at 71, 562 and 595 s. The wireless path still runs one call per frame. In 1,328 s there were 89 deadline warnings, 81 late-release reports and 80 later ACKs. No driver restart was logged. At 1,255 s Effector still reported 41 services. The final traffic report at 1,327.853 s showed 3,668 sent, 3,577 acknowledged, no full inbox, no invalid frames, zero L0/L1/L2/unknown firmware errors and no firmware watchdog timeout.

| Boot 150 check | Replies | Min / mean / max in ms |
|---|---:|---:|
| MIND to DHCP gateway via Wi-Fi, 500 ms interval, command via serial | 10/10 | 4.743 / 17.756 / 57.710 |
| Same path with a network health request | 30/30 | 5.229 / 21.308 / 70.627 |
| Same path overlapping a verified 89,886-byte Effector ring transfer | 48/48 | 4.273 / 47.739 / 440.990 |
| Windows LAN to the MIND Wi-Fi address, 1 s timeout | 11/12 | 4 / 12 / 31 |
| Same direction, repeat with 1.5 s timeout | 60/60 | 3 / 17 / 71 |

The 48 probes ran from 13:43:09 to 13:43:33 UTC on the cable host. The network operation ran from 13:43:15.673 to 13:43:21.455 UTC on the server. Median 18.163 ms, probes 18, 20 and 21 took 440.947, 440.990 and 412.241 ms. The first incoming probe timed out. Its cause is unknown. No throughput or causation claim. [550-NET-0099](../issues-done/550-NET-0099-the-stack-answers-echo-requests.done) has evidence for Wi-Fi only.

Boot 149 includes 4,237 driver deadline warnings (4,194 fetched without release, 43 not fetched). Of 3,963 late-release lines, 3,791 report ACK. Release times in this subset of 3,963 had median 185 ms, p95 832 ms and max 3,685 ms. These counts cannot be treated as packet losses. In 740 card reports, card 2 had 106,522 frames taken, 297 refused or unanswered and 85,560 visits passed over. Card 0 had zero visits passed over with no link. Inspect [213-DRV-0104](../issues/213-DRV-0104-the-sends-answer-the-drivers-side.md), [801-NET-0093](../issues/801-NET-0093-a-send-that-stops-says-which-side-holds-it.md), [0094](../issues/801-NET-0094-wlan-picks-up-the-radios-frames-without-its-idle-wait.md) and [0095](../issues/801-NET-0095-a-busy-radio-loses-no-frame.md) under sustained bidirectional load.

**Natural failure for [550-NET-0061](../issues/550-NET-0061-a-restarted-radio-gets-its-country-again.md).** Seconds from boot 149, with no manual restart in the sequence.

| Time | Observed event |
|---:|---|
| 40143.469 | TransmitTimeout on 613 bytes, fetched without release after 5 tries, age 5,089,435 µs |
| 40143.472–475 | Device stopped cleanly, PID 22 exited, init restarted rtw89_wifi as PID 51 |
| 40143.911–912 | wlan noticed the reset, reapplied UZ and started scanning |
| 40143.916 | TCP reported 5,004 ms without acknowledgement, 525 bytes queued, two data segments handed to the card and none refused |
| 40144.001 | No default route |
| 40149.600 | Auto-join succeeded on channel 8 on the first try, wlan logged Joined |
| 40150.030 | Default route restored on card 2 |
| 40151.616 | Effector connected with pinned TLS |
| 40154.005 | Agent accepted, 10.536 s after the timeout report |

The 10.536 s interval excludes the time already spent waiting for the original frame. Earlier boot 147 (`904eb43d8741`, 117,755.971 s) had 14 radio restarts, 12 after TransmitTimeout, one after Left and one at setup. Count restarts once, as the failure is printed again in diagnostics. Do not pool these builds. [Boot 154](#boot-154-on-5-ghz) exercised startup and a real channel change under UZ on the trial build. Still investigate [busy-channel reception](../issues/213-DRV-0090-the-receiver-goes-deaf-on-a-busy-channel.md) and [firmware state](../issues/213-DRV-0091-the-firmware-told-of-the-link.md).

**Ethernet, partial.** RTL8168 rev 0c `10ec:8168` at 02:00.0, XID 4c0, PHY 001cc800. [Earlier wired tests](../issues/213-DRV-0031-rtl8168-wired-network.md) include DHCP, cable changes and HTTPS. This time Linux enp2s0 had carrier 0. Boot 150 showed link down at 1.608 s, MSI and a 32-slot frame ring in each direction at 1.856. Serial `ip` confirmed card 0 down and card 2 the default. A powered LAN peer is required for a wired run. Test inbound ping, route changes and [213-DRV-0130](../issues/213-DRV-0130-rtl8168-serves-the-frame-ring.md) with cameras and log reads. No wired traffic test today.

## Scheduler evidence

**P1, confirmed, KRN.** [000-KRN-0276](../issues/000-KRN-0276-late-ends-of-timed-waits-counted.md) asks for the four categories on real Ryzen. Join wrapped kernel lines in boot 149 and sum minutes 0 through 739. All 740 reports balanced individually. Of 72,671,357 timed waits that ended, 1,782,533 exceeded the deadline by more than 2 ms (2.45%). The largest reported delay was 25 ms, minute 320, PID 23 on CPU 6.

| Category | Count |
|---|---:|
| Found late by boot CPU tick | 32 |
| On idle CPU after wake IPI | 1,666,396 |
| On idle CPU without wake IPI | 0 |
| Behind another task | 116,105 |

93.5% of late waits fall in the second group. In minute 668, just before the radio restarted, 1,972 of 96,770 ran late, including 1,852 after an IPI and 120 behind another task. Review the wake path. These counters alone do not attribute radio timeouts to the scheduler.

## Display, serial and peripherals

**P1, partial, DRV and LNK.** Boot 150 initialized CH340 `1a86:7523` v31 at 1.426 s, served Link at 460800 bit/s at 1.443 and received HELLO at 3.267. Both refusals, the first at 3.283 s, were for channel 1, kind 20, code 7. The [protocol](../linkproto/src/endpoint.rs) identifies this request as the optional console probe, unsupported outside [link-console](../docs/link/effector485.md). The cable returned a 64 KiB log excerpt and accepted `cpus`, `free`, `faults`, `ip`, `time`, `irqs` and `ping`. The link shell refused `netcheck cards` and `dmesg -s display -n 12`. The supported IP and log operations covered those observations. No change to grants.

This did not reproduce the [hub transaction error](../issues/213-DRV-0131-a-failed-polled-endpoint-is-polled-again-for-its-next-owner.md) or qualify [late converter file access](../issues/801-LNK-0047-the-links-files-after-a-late-converter.md). No USB cameras in this run. Repeat [multi-camera streams](../issues/158-DRV-0082-a-stream-for-each-camera.md) with [mode selection](../issues/158-DRV-0083-a-cameras-modes-listed-and-chosen.md), a hub, audio and cable traffic.

**Display, DRV and KRN.** The December 12 test in 213-DRV-0127 lit DP-2 twice when first plugged in after boot. Boot 149 lost its firmware-lit DP-2 at 37935.735 s, then HDMI-A-2 at 37950.25 s. The desk was released at 37950.303 s. No replug followed in that log. Boot 150 saw all four DP lanes locked, HBR ×4, 24 AUX requests with zero retries. HBR2 capability does not establish an HBR2 run. See [boot 151](#firmware-display-replug) for the subsequent firmware-screen test. Boot 150 contained no DP-2 unplug or replug. Two ten-minute underflow checks at 605.917 and 1206.924 s sampled both pipes 586 times each and reported nothing new. No screenshot was collected on boot 150. See [boot 152](#boot-152-and-the-first-ping) for the reproduction.

## Firmware display replug

**Boot 151, link restored, desktop adjustment pending (P2).** At the maintainer's request a second one-time boot used the same confirmed slot B and both screens. The Wi-Fi station joined at 8.075 s, default route card 2 at 8.955 and Effector accepted at 10.677. Both the cable and network returned logs. There was one initial desk, generation 2 at 14.451 s, 3926×1600.

- At 178.653 s DP-2 (firmware-owned PHY E) reported unplug on HPD 4. HDMI-A-2 stayed lit according to the maintainer.
- At 190.324 s DP-2 reported replug. At 190.593 s the sink showed zero active lanes and no alignment. At 190.696 s the driver reported a restored HBR ×4 stream from DIG E. Link training took 41 ms (CR 2, EQ 1, TPS3), 372 ms from the logged plug event to stream restoration. This excludes detection and debounce. The maintainer confirmed that USB-C returned, HDMI stayed on and the desk did not resize. This supplies the firmware-screen case missing from the December 12 hardware evidence in [213-DRV-0127](../issues/213-DRV-0127-the-ryzens-usb-c-displayport.md). DP-1 and HBR2 remain untested.
- The final log contained one desk lease, zero screen-generation change messages and zero second-screen removal messages. [Follow::unplugged and plugged](../display/src/usbc.rs) suppress the unplug event for the firmware PHY and return no topology event after retraining it. [wm](../wm/src/main.rs) reuses a lent desk while its generation is unchanged. The physical event never became a visible layout change. Preserve display ownership while reporting presence independently. Follow up with [DRV](../issues/requests-DRV.md#ryzen-firmware-screen-presence-mob-2026-12-14), [KRN](../issues/requests-KRN.md#ryzen-desktop-generation-mob-2026-12-14) and [APP](../issues/requests-APP.md#ryzen-desktop-resize-mob-2026-12-14) after handover.
- The serial reboot completed. At 14:08:35 UTC Linux confirmed BootCurrent 0002, no BootNext, unchanged BootOrder, the same Netac root, both monitors, CH340 and Wi-Fi. SHA-256 of `boot0151.log` is `10b7552b4e36f4cec589c0cb2929099e1fc39c29facf516418d698e872d252d9`. The hardware report hash matched boot 150.

## Radeon compute reference for DRV

**P1 hardware reference, compute still open.** [178-DRV-0128](../issues/178-DRV-0128-the-ryzens-gpu-runs-a-compute-kernel.md) phase 1 has device and microcode models. There is still no native shader, vector-add or matrix test result on this machine. Preserve the distinction between the display pipeline and a GPU compute queue. The remaining work includes KRN grants, queue and fence management, timeout recovery, the accelerator interface and a CPU comparison.

On Linux, KFD reports target 90012, 32 SIMD, four per CU, eight CUs, wave64, maximum compute clock 2100 MHz. VBIOS `113-CEZANNE-021`, VRAM 512 MiB, PCI BAR0 256 MiB at d0000000, BAR2 2 MiB at e0000000, BAR4 I/O 256 bytes at d000, BAR5 512 KiB at fcb00000. These are snapshots, never hard-code them. IP discovery reports GC 9.3.0, MP0/MP1 12.0.1, MMHUB/ATHUB 1.5.0, SDMA0 4.1.2 and UVD 2.2.0.

Unprivileged `amdgpu_query_firmware_version` on the Linux render node returned the running versions below. Hash prefixes are SHA-256 of the local decompressed `green_sardine` files, separately measured. The project column is from the issue's pinned firmware table.

| Component | Running version / feature | Local SHA-256 prefix | Project version |
|---|---|---|---|
| CE | 0x50 / 54 | 859d8780825d4f30 | 0x50 |
| PFP | 0xc3 / 54 | 2a4dd7726989f844 | 0xc4 |
| ME | 0xa7 / 54 | 2edff1a656b3ab89 | 0xa7 |
| MEC | 0x1d7 / 54 | 9c3a5f0bdecdd5e7 | 0x1e1 |
| RLC | 0x3c / 1 | 66f4397c2e9d19af | 0x3c |

Only RLC has the same file hash prefix as the pinned set. SDMA 0x28 feature 41, SMC 0x404700, VCN 0x07115002 and DMCUB 0x0101002b were also reported. Do not infer a compatibility fault from these differences. No GPU registers were written, firmware replaced or proprietary files collected.

## Return to Ubuntu and the missing acknowledgement

**P1, confirmed discrepancy, EFF.** One [reboot request](../issues/750-EFF-0010-reboot.md) via the network, no resend. The server reported a timeout after 45 s. The machine did restart. This was a persistent x86 slot, distinct from the A733 Live case in [requests-EFF](../issues/requests-EFF.md#live-reboot-result-after-a-ring-transfer-mob-2026-12-13).

| Boot 150 time in s | Observation |
|---:|---|
| 1317.810 | Agent announced a restart in 10 s |
| 1317.852 | Local `COMPLETED … exec_v1` without a journal-write error |
| 1327.813 | Gateway PID 43 requested the reboot, init logged the policy decision and restart |
| 1327.834 | TCP client waiting for data for 9,764 ms, zero unsent bytes |
| 1328.223–227 | TCP reported bytes again after 10,153 ms. Shutdown heartbeat accepted and agent stopped. No matching command ACK line observed. |

The [agent](../effector/src/main.rs) logs local completion in `keep_answer`. Its `ack` path logs the server response separately. Acceptance of a shutdown heartbeat cannot establish command acknowledgement. Trace the ten-second timer and command response independently. See [boot 153](#boot-153-and-the-three-trial-changes) for the subsequent test with ACK scheduling changed.

At 13:55:56 UTC the Ubuntu service answered with BootCurrent 0002, unchanged BootOrder 0002,0000,0003 and no BootNext. Root was still the Netac, Wi-Fi the sole default route, both display outputs enabled and the CH340 enumerated. `boot0150.log` SHA-256 `e69449d9d6ea0a4b49d7dc306498144f402f03ed72174efc50e11b8dc41615a1`, `hw0150.txt` SHA-256 `b6009d854c8804d4d3b5e174c353045991b53dfe002491d72a7caeb971673bbd`.

## Boot 152 and the first ping

**Slot B, 202612130732, source `e1dca78729d1`, both screens.** The third BootNext run kept the same boot order. The serial and network logs agree on the boot number. The card admitted data on channel 8 at 7.955 s under UZ. Association completed at 8.015, default route on card 2 at 8.891, Effector accepted at 10.680. At 1065 s the agent reported 41 services. All 16 logical CPUs were online at both samples over the cable. Both `faults` calls returned no entries. The frame pool had 31,979 MiB total, 31,837 MiB free at the later sample. `netstat -i` still reported wired card 0 down with zero frames received.

**Capture reproduced, KRN and APP.** The first frame of front screen 4 was black at 14.422 s. At 14.454 the compositor took the 3926×1600 desk, generation 2. At 305.174 s the agent completed a screenshot and at 306.831 the server accepted the 19,421-byte PNG. All 1,024,000 pixels at 1280×800 had RGB zero after decoding the verified PNG in memory. The gateway fits the first 2560×1600 screen into its capture bounds. The transport worked. The compositor copies the task buffer while wm is drawing into the lent desk. The 586 display checks through 605.907 s reported nothing new on either pipe. Test the corrected source with [the existing request](../issues/requests-KRN.md#the-screenshot-while-a-desk-is-lent-for-177-app-0094). The capture issue is independent of the missing resize.

| Boot 152 Wi-Fi check | Replies | Min / mean / max in ms |
|---|---:|---:|
| MIND to the gateway, 500 ms interval | 30/30 | 10.151 / 24.262 / 92.305 |
| Same, briefly overlapping an 80,121-byte ring transfer | 48/48 | 4.612 / 18.370 / 96.774 |
| Windows to MIND, 1 s timeout | 29/30 | 4 / 20 / 68 |
| Repeat with the peer present in the Windows ARP table | 12/12 | 4 / 18 / 53 |
| Immediate repeat | 30/30 | 3 / 11 / 33 |

The second series ran at 15:12:31–55 UTC. The server started the transfer operation at 15:12:52.793 and finished at 15:12:55.914. Only the tail of the series overlapped. At 1027.969 s the radio counted 2,876 sent, 2,839 acknowledged, 31 late, zero invalid, zero inbox full, zero firmware errors and zero watchdog timeouts. The repeat shows that the long delays of boot 150 vary between runs.

**NET follow-up.** Again only the first inbound echo timed out. Four isolated memory tests with smoltcp 0.14.0, the netstack features and [the poll loop](../netstack/src/poll.rs) reproduce a possible mechanism. With an empty neighbor table, an incoming echo from a peer that already knows this machine's MAC yields just an ARP request. Answering ARP after 5 ms and polling at 500 ms yields no deferred echo reply. The next echo succeeds. An initial ARP request from the peer prevents the loss, even after 61 s idle. Reapplying the same IPv4 prefix clears the cache and reproduces the loss. The tests used synthetic addresses and no physical interface. There is no simultaneous packet trace from this Ryzen. The NET request became [550-NET-0154](../issues/550-NET-0154-the-first-ping-of-an-unknown-neighbour.md) (2027-01-01).

**Ubuntu reference before boot 152.** The gateway returned 30/30 at 500 ms intervals, 0.628 / 1.832 / 9.642 ms. Linux reported 5500 MHz, channel 100. The selected UZ table on MIND excludes channel 100 as documented in [213-DRV-0087](../issues/213-DRV-0087-rtl8852be-on-5-ghz.md). MIND used 2.4 GHz channel 8. A driver comparison requires the same band, channel and workload. Country settings stayed unchanged.

## Linux compute results

On the same Ryzen before boot 152, a surfaceless OpenGL ES 3.2 context reported radeonsi, Renoir, ACO and Mesa 25.2.8. Four dispatches per case matched a scalar CPU bit for bit. Each dispatch used a fence with a one-second timeout and checked the 24 trailing float guards set to −999. This supplies a Linux reference for [178-DRV-0128](../issues/178-DRV-0128-the-ryzens-gpu-runs-a-compute-kernel.md). Native MIND compute remains open.

To reproduce, number both arrays from zero. A[n] = ((67n + 13) mod 251 − 125) / 107 and B[n] = ((37n + 11) mod 239 − 119) / 103, each rounded to binary32. Matrix indexing is row-major, starting each sum at positive zero and rounding each product and addition separately. Hash only the little-endian binary32 output.

| Operation | Workgroups × local size | Result SHA-256 |
|---|---|---|
| Add the first 1000 elements with an index bound | 16 × 64 | `b51f42d383ecde8de2f903ddd71e4b34f5a461776def5b8f471cad600595347c` |
| A[48,32] times B[32,64] | (8,6) × (8,8) | `437fadfba6ff4ff02a909712fdaa9708f2effb8f46597365b6a92aabe516853a` |

## Boot 153 and the three trial changes

The maintainer authorized one installation on spare USB slot A with B retained. Release **202612141543** was built from `codex/213-MOB-ryzen-trial-1214` at `d2f9c24e817c` on main `7c24261f2` with the project test key. The source was merged into fast-test at `b9a233e0c` before the trials. All builds and tests used the agent branch. The combined branch is for owner review. No integration into main is implied.

- **Update.** Bundle SHA-256 `caacb1cae2202b998107d06f559c102fc4f943b7d537eba3198a08688e8e0e9d`, 40,916,600 bytes. Boot 152 staged 133 files in A at 2840.857 s and applied them with one try and fallback B. The prior updater could not pin the staged release because of quota. In boot 153 the server accepted the agent at 12.858 s. At 13.131 s the disk record confirmed A, sequence 274 with B as fallback. The updater trimmed 202612112037, then kept 202612141543 and 202612130732 at 16.065 s. This exercises the trim order in [351-UPD-0061](../issues/351-UPD-0061-the-running-release-kept-after-a-quota-refusal.md) on Ryzen. The separate cable source still offered an expired timestamp from 2026-11-22, correctly refused.
- **Different result from the server.** The update started at 15:49:10.786 UTC, within 8 s of submission and before the 60 s queue term. The 1500 s execution budget covered the transfer and reboot. The new agent logged the confirmed result at 16.112 s, then `EXPIRED` at 16.189 s and an accepted expiry ACK at 16.721 s. The old sender recorded the time after staging. See [751-EFF-0023](../issues/751-EFF-0023-the-agent-installs-a-developers-release.md) and [the EFF request](../issues/requests-EFF.md#keep-update-admission-time-across-staging-and-reboot-mob-2026-12-13). No repeat installation.
- **First-screen capture**, `d2f9c24e8`, [177-KRN-0274](../issues/177-KRN-0274-an-extended-desktop-on-two-screens.md). The compositor took the 3926×1600 desk at 14.646 s. The 74,856-byte PNG was accepted at 247.031 s. At 1280×800, 24,010 pixels were black, 999,990 non-black, RGB range 0–232. All-black capture resolved for this configuration. Only statistics were kept locally. Fidelity, other layouts and resizing after removal are separate checks. At 605.606 s 586 checks found no new underflow on either pipe.
- **Agent reboot**, `924139282`, [750-EFF-0010](../issues/750-EFF-0010-reboot.md). The last health answer reported 41 services at 918 s. One network command completed locally at 949.734 s. Its ACK was accepted at 950.024 s. The shutdown heartbeat was accepted at 950.224 s and init requested restart at 959.694 s. The server reported completed 420 ms after operation start. A return into Ubuntu does not exercise a repeated command across two MIND boots.
- **CPU and cable.** Both network and COM17 returned matching logs. Two sets of cable checks saw all 16 logical CPUs online and no fault records. The first 14 full reports have 20,536 late waits of 1,373,081, including 18,993 after wake IPI. The first 17 of boot 152 have 27,522 late of 1,697,040, including 25,475 after wake IPI. The maximum in each subset was 17 ms.
- **Return.** At 16:21:04 UTC Ubuntu reported BootCurrent 0002, order 0002,0000,0003 and no BootNext. Both displays enabled, Wi-Fi default, Ethernet carrier 0, CH340 present. The Netac root changed from nvme1n1p1 to nvme0n1p1 between the USB boots, then back to nvme1n1p1. The first automated ordinal check stopped before setting BootNext. The retry used model and PCI location, matching Netac at 04:00.0. No NVMe write test or persistent boot order change.
- **Evidence hashes.** SHA-256 of boot0152.log `2ff530bebd914e88cf825e1197916c180706d66fa522e9864accd810dca20b75`, boot0153.log `7d15dee47de7bbabd0c68e7b2511d9f00ab9a13c497d51f31277d45e61f00458`, hw0153.txt `df6dcc7ecc661c0f824423f9dd7511998c758b89ec7070a38c6905d2c4c68a41`.

### Wireless performance remains open

The [213-DRV-0104](../issues/213-DRV-0104-the-sends-answer-the-drivers-side.md) change `bb3ddae05` takes a ready completion before replying on a soft timeout. Its model exercises that exact race. Real hardware on UZ channel 8 joined at 8.047 s with its default route at 8.921 s. No restart of the driver was logged. Latency was worse during this boot. The two runs were sequential with different background traffic, builds and transfer timing.

| Boot 153 check | Replies | Min / mean / max in ms |
|---|---:|---:|
| MIND to gateway, 500 ms interval | 30/30 | 9.551 / 65.846 / 375.187 |
| Same, followed closely by a 97,886-byte ring transfer | 48/48 | 5.703 / 74.748 / 645.462 |
| Windows to MIND with a Windows ARP entry present, 1 s timeout | 11/12 | 10 / 82 / 324 |
| Immediate repeat | 28/30 | 4 / 53 / 250 |
| Repeat with 1.5 s timeout | 59/60 | 4 / 103 / 779 |

The 48 probes ran at 16:11:44–16:12:08 UTC by the cable host. The network operation ran at 16:12:08.456–16:12:16.560 by the server. The command arrived near the end. These timestamps do not establish a sustained overlap. Inbound misses were number 1 of the first series, 11 and 14 of the second and 59 of the third. An empty neighbor table alone cannot account for the later misses.

At about 848 s the radio reported 31 late sends among 2,433 in boot 152 and 104 among 2,527 in boot 153. In boot 153 the first minute already showed five full-inbox events. Three beacon gaps reached up to 1127 ms, with some frames still received in each. At 663.209, 761.933 and 842.477 s a frame was released after 2143, 1860 and 1887 ms respectively, each acknowledged. The last firmware report in the ring through 847.985 s showed zero error codes and watchdog timeouts. Over boot 153 the saved log counted 125 send warnings, 121 late releases and 120 acknowledgements among those releases. These counts are distinct from packet loss. Correlate frame ownership, receive queue depth and medium access with bidirectional traffic on a common clock before attributing cause.

### Checks away from the machine

- Trial `d2f9c24e8` built on x86_64. The compositor, Effector and radio service host suites passed 550 tests, with the separate private firmware test passing after verification against the project's pinned SHA-256. The server fixture passed 15 tests. QEMU x86 with four CPUs passed `effector` and `effector-update`, including interrupted transfer and confirmed trial restart.
- Follow-up `446f439f0` on the EFF branch retains the command's admission time. 158 agent host tests, 15 server fixture tests and both standard x86 QEMU suites passed. A separate x86 QEMU run with a 25 s queue term and 1800 s operation budget staged and applied the release in 52 s and reported success after confirmation. This change was not installed on Ryzen. The agent starting the next installation must have the fix to save the correct time.

## Boot 154 on 5 GHz

The owner selected channel 40 and later changed it to 44, with the 2.4 GHz network still available. USB slot A ran the **same trial** as boot 153 (202612141543, `d2f9c24e817c`). Ethernet had no carrier. Effector485 provided independent control. The saved UZ profile allowed transmission on 36–48, marked 52–64 listen-only and barred 100. No country or power override. This run leaves the channel 100 check of [213-DRV-0087](../issues/213-DRV-0087-rtl8852be-on-5-ghz.md), the `00` check of [550-NET-0098](../issues/550-NET-0098-a-clients-join-waits-for-the-scan-under-way.md) and the main build check of [213-DRV-0133](../issues/213-DRV-0133-wifi-rejoins-a-network-back-on-another-channel.md) open.

| Boot seconds | Event |
|---|---|
| 5.364–9.949 | Startup join waited for the scan. After 20 passive tunes the station joined 40 at 7.845, obtained DHCP and the default route at 7.905 and reached Effector at 9.949. |
| 1095.481–1099.390 | Station logged LOST. At 1095.796 card 2 held its lease and one connection for 30 s. The scan tuned away from 40. PID 22 exited and init started PID 53. |
| 1099.788–1105.715 | PID 53 failed at InitialPhy / Baseband, PowerState, register 2, value 222. PID 54 started at 1099.793. UZ was reapplied. Automatic join on 44 succeeded on try 3, 10.234 s from LOST. No client command. |
| 1106.058–1140.256 | Link up, then default route at 1106.063. At 1125.798 the hold expired and the stack aborted one connection. DHCP returned the same address at 1136.125, 30.067 s after link up. Effector accepted at 1140.256, 44.775 s from LOST. The trace does not identify which DHCP messages were delayed. |
| 3587.266–3596.365 | Separate control on 44 with a client leave, scan and join. One driver restart (54 to 75). Link up at 3596.336. The stack confirmed the address 29 ms later and kept the connection after 9.099 s down and reconfirming. |

**Latency and load.** Gateway echoes from MIND at 500 ms intervals all returned. On 40, mean / peak in ms were 12.352 / 33.359 (30 probes), 14.990 / 21.071 (30 with 1472-byte payloads) and 12.143 / 21.235 (48 more). On 44 the corresponding first two runs gave 13.464 / 26.808 and 16.852 / 31.196. In the other direction a separate LAN sweep on 40 returned 3,713 of 3,726 large probes with no bad payload, p95 18 ms, peak 102 ms. The driver reported 0 late sends and 0 full inboxes at 1087.829 s on 40, then 18 late of 15,331 sent and 20 full inboxes at 3565.707 s on 44. The loads differed.

**Transfer.** On 44 the foreground `get` client read 6,000,000 bytes of synthetic data from a permitted LAN HTTP peer to RAM six times. All SHA-256 sums matched `9d27b8391268ecd1e373ebc8b51d3200a59c615a067b40f8a48d70407ba7f3fa`. Generate each 65,536-byte block as `65 + (i % 26)` starting at index zero and truncate the final block. Unpaced transfers took 21.825, 22.481 and 18.135 s. Sender targets of 16 KiB per 32 ms and 8 KiB per 19 ms gave 18.417 s and 15.138 / 16.584 s respectively. The 15.138 s transfer overlapped a 30-probe inbound ping series (30 replies, mean 53 ms, peak 267 ms). These sequential samples do not isolate the effect of pacing. Link `run get` separately reported `LENT NETWORK`, then `GET: THE ANSWER: Parser` and exit 56.

**Return.** Effector reported 41 services at 3712 s and acknowledged the network reboot at 3723.050. At 18:58:45 UTC Ubuntu reported BootCurrent 0002, order 0002,0000,0003, no BootNext, both displays active, Wi-Fi default on 44 and Ethernet down. See [DRV](../issues/requests-DRV.md#ryzen-phy-restart-on-a-channel-change-mob-2026-12-14), [NET](../issues/requests-NET.md#ryzen-dhcp-after-the-access-point-moves-mob-2026-12-14) and [LNK](../issues/requests-LNK.md#parser-for-get-over-the-cable-mob-2026-12-14).

### USB log baseline before reuse

After the return, `MIND LOG` had 22,360,064 bytes free. The 50 boot logs covered 105–154. Of 118 hardware reports, 68 were older than 105 ([KRN request](../issues/requests-KRN.md#hardware-report-retention-on-usb-mob-2026-12-14)). SHA-256 of `boot0154.log` was `d96224d556804bc500dd0a683874fd9e4bf6cab840027785f724b3f24435492c`, of `hw0154.txt` `510a3a3883708af0b34dac06f6e1f1c1ebb5c01de3bf999856ab3c9647ac1ed8`.

Copy each new log and matching report plus the shared `acpi/` directory before testing another machine. Record which machine produced them. For a stop before storage starts, compare the separate [loader mark](../docs/write-disk.md) on `MIND CORE`, `MIND/REACHED`, against `MIND-REACHED 1 155 HANDOVER`. This is a separate counter. The last mark and ACPI files can change on the next boot. Keep a photo of the last screen if no new log appears. The USB also holds the device identity. A supported TPM on another machine can seal the existing key and remove its plain copy on a confirmed boot. Use separate media for independent identities.

## Priority if this particular machine is available again

1. With serial as the independent control, verify the desktop resize fix on USB-C removal beside HDMI. Use a powered wired LAN peer for inbound and outbound ping. Keep Wi-Fi available. Measure a real route transition separately.
2. Repeat the gateway and LAN measurements with sustained uploads, Bluetooth input, camera streams and serial polling. Correlate delayed completion, radio resets and CPU wake times. Repeat the 5 GHz channel change on main with DHCP timing and receive queue counters.
3. With time and matching hardware, verify digital audio, mic, hub recovery and GPU compute once their code is ready. Use disposable storage for destructive tests. The remaining host tests, protocol fixes and issue reconciliation can proceed off this machine.
