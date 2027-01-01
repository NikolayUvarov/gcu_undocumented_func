# Orange Pi 4 Pro A733: bring-up state

**Date:** 2026-12-13 · **Tasks:** [205-MOB-0023](../../issues/205-MOB-0023-a733-boot-and-device-baseline.md), [205-PRT-0021](../../issues/205-PRT-0021-orange-pi-4-pro-the-boot-contract.md), [205-KRN-0340](../../issues/205-KRN-0340-a733s-device-tree-in-the-kernel.md) · **Constitution:** MC-12.1, MC-12.3, MC-12.9

This is a bring-up record, not a supported-platform profile. **MIND reached
the HDMI shell, reported all eight CPUs online through Effector's USB cable,
and kept that console after a usb_host restart on 2026-12-10.**
The full handoff contract, UART trace and remaining native peripherals are unqualified.
The baseline Ubuntu is vendor 1.0.6, Linux 5.15.147-sun60iw2, from SD.
On 2026-12-12 the installed MIND Live candidate starts at 3440x1440 and
obtains native Ethernet DHCP without a manual driver replacement; see
205-DRV-0140 for exact hashes and traffic results. USB serial works on xHCI;
EHCI serial, a normal network Effector session and native NVMe remain open.

## Connectivity and media, 2026-12-16 (Claude session)

The state of each device. Host results are not board results (MC-12.1). The board has had no microSD since 12-14:
it boots SPI U-Boot, then NVMe p1's `boot.scr`. A MIND trial is armed by writing `MIND` into `UOVNEXT.BIN`. Ubuntu
on NVMe p2 is the default and runs the maintainer's recorder demo.

| Device | State | Evidence | Blocked by |
| --- | --- | --- | --- |
| Wi-Fi, AIC8800D80 on SDC1 ([205-DRV-0141](../../issues-done/205-DRV-0141-the-a733s-aic8800-wi-fi.done), [205-KRN-0400](../../issues-done/205-KRN-0400-init-gives-wlan-the-a733s-aic8800-as-its-fullmac-radio.done), [hwdocs](../../hwdocs/aic8800.md)) | **joined** the maintainer's WPA2 network in MIND (2026-12-19): `wlan` with `fullmac` over aic8800's wlanfm 1.1, the 4-way handshake on the host, DHCP, a gateway ping, Effector over Wi-Fi; `claude/205-KRN-0400-aic8800-wlan` | five bench boots of 2026-12-19, 14:23–15:12 UTC: link-up 9 ms after association, DHCP 192.168.2.187 on card 2, ping 11.5–27 ms, Effector's session on card 2 (519 frames sent there, 20 on the wired card); recovery after the AP goes away twice on 2026-12-20; from `main` on 2026-12-30, [below](#the-round-of-2026-12-30-main-on-the-board) | NET: review of wlanfm 1.1 (ALL/2026-12-16T1400Z…); KRN: review of init's diff and the safe start's mask |
| Bluetooth, the same chip on UART1 ([205-BLT-0017](../../issues/205-BLT-0017-the-a733s-aic8800-bluetooth-over-uart1.md), [205-KRN-0390](../../issues-done/205-KRN-0390-the-a733s-uart1-a-second-console-channel.done), [hwdocs](../../hwdocs/aic8800.md)) | **answers** in MIND (2026-12-31): `bt_hci` over the kernel's second channel at 1.5 Mbaud, an inquiry and an LE scan hear devices; `claude/205-BLT-0017-the-a733s-bluetooth`, waits for landing | bench image BT4: an answer 20 ms after the wake pin rose at the boot, and to the first reset after two later starts | an address of the board's own (the maintainer's choice) before any pairing |
| Native display ([205-DRV-0142](../../issues/205-DRV-0142-the-a733s-native-display.md), [hwdocs](../../hwdocs/a733-hdmi.md)) | sunxi_display reads the sink's EDID and sets the mode it names where it has rows (1080p60, 720p60), else 1080p60; re-times the firmware's output itself; a smaller mode filled by VCH0's scaler; no hot-plug | EDID and display boots of 2026-12-16 (EDID "HDMI TO USB" 1920x1080; 1280x720 set in 52 ms; the stick's frames at both); host test a733_hdmi | init's part and a 1280x720 BootInfo for a laid-out 720p (KRN request); rows for other modes; hot-plug; the maintainer's monitor |
| Audio, ES8389 at I2C7 0x10 with I2S4 ([205-DRV-0156](../../issues/205-DRV-0156-the-a733s-es8389-audio-over-i2s4.md), [es8389](../../hwdocs/es8389.md), [a733-audio](../../hwdocs/a733-audio.md)) | codec, I2S4 and tone models host-tested; not played from MIND | Linux's live words (the codec differs from the model in 21 registers; I2S4 CLKDIV 0x182, its BCLK code open); a ≤5 s tone under Ubuntu | KRN: TWI7 and I2S4/DMA grants (KRN/2026-12-16T1230Z…); the CLKDIV coding; the maintainer's ears |
| USB cameras (UVC) ([205-DRV-0157](../../issues/205-DRV-0157-the-a733s-usb-cameras-and-microphone.md), [stick](../../hwdocs/ms2109-hdmi-capture.md)) | four cameras at 640x480 at once on DWC3 and both EHCI, and the capture stick's sound beside them, on bench images of 2026-12-30; the changes wait for landing | the round of 2026-12-30 below: images Y, Z, AB | unplug and recovery (the maintainer's hands); a microphone that hears something |
| NPU, VIP9000NANODI ([178-DRV-0154](../../issues-done/178-DRV-0154-the-a733s-npu-service.done), [178-DRV-0155](../../issues-done/178-DRV-0155-the-a733s-npu-job-builder.done), [178-DRV-0183](../../issues-done/178-DRV-0183-a-trained-network-on-the-npu.done), [hwdocs](../../hwdocs/vip9000nanodi.md)) | with link.conf's `npu-job` the service runs its own check: 13 shapes and seven jobs of 64 × 64 exact against the CPU, behind page tables of its own; a test program in `nnd`'s place had jobs of its own run exact (178-DRV-0172), a trained network of 27 layers in 1.10 ms among them (178-DRV-0183); on bench images of 2026-12-30 and 31, not on an image of `main` | the round of 2026-12-30 below: images U, V, AC to AH; image AO of 2026-12-31 (178-DRV-0183) | `nnd` itself uses it for nothing yet ([178-KRN-0470](../../issues/178-KRN-0470-nnd-is-the-npus-client.md) gives it the client) |
| USB hosts ([205-DRV-0138](../../issues/205-DRV-0138-the-a733s-ehci-registers-and-split-transactions.md), [hwdocs](../../hwdocs/a733-usb.md)) | DWC3, EHCI 0 with its OHCI and EHCI 1 with a hub enumerate on every boot; isochronous streams on DWC3 and EHCI; the link's CH340 on OHCI 0 at full speed | every boot of 2026-12-16 | a key report from the Logitech receiver (the maintainer's hands); unplug and recovery |

**The Wi-Fi join from files kept on the board, 2026-12-19 evening.** At the maintainer's word, the join files live
root-only on the board's Ubuntu (`/root/mind-wifi/`), and each staging copies them into the image written to p3
(`inject-join-on-board.sh`). MIND joins the 2.4 GHz or 5 GHz network at start by itself; the one-shot LAN server below is
retired. `--remember` waits for NVMe writes (205-DRV-0137). Details in 205-DRV-0141, "second round".

**The Wi-Fi join, 2026-12-19.** The board joins the maintainer's network in a one-shot Live MIND boot with no network
name or passphrase in the image: its `autorun.msh` fetches the two lines once over the LAN from LEG9's one-shot server
(`~/.local/share/mind-bench/a733-wifi-trial/a733-join-serve.py`), writes them to `ram:`, runs `wifi join … --passphrase-file
ram:wifijoin.txt`, removes the file and logs it gone, with the name replaced in every logged line. Effector's `deliver`
cannot be used for it on a Live boot: the boot volume is read-only and the policy's roots lie under `data/`. With
`default card 2` in `netpolicy.txt` and the join before timed's first round, Effector's first connection goes over
Wi-Fi; one made earlier stays on the wired card. Details in 205-DRV-0141.

**Linux register reference** (read-only `/dev/mem` and debugfs on the running Ubuntu, 2026-12-16). Linux's Wi-Fi was
up at the time:
- **SMHC1.** CCU+0xD10 = 0x83000000 (a PLL source after tuning); +0xD1C = 0x00010001.
- **PG.** PIO+0x380 = 0x22222222: PG0..PG5 are SDC1 and PG6, PG7 UART1, all function 2. PIO+0x384 = 0x0FFFF022.
  Drive at +0x3A0 = 0x00000001. Pull at +0x3B0 = 0x555: PG0..PG5 pulled up.
- **R_PIO PM bank** (stride 0x30). Configuration at +0x30 = 0x00F0111E; data at +0x40 = 0x1A, so PM1 is high.
- **SDC1** (0x04021000). GCTRL 0x20000010, NTSR 0x01710000.
- **AXP8191** (S_TWI0, 0x36). 0x21 = 0xBE; 0x2E = 0x2F = 0x0D, which is BLDO5 and CLDO1 at 1.8 V.
- **Bank G's IO voltage** is detected by the pin controller itself (`auto_power_source_switch` in the vendor driver),
  so MIND writes no voltage-mode register for PG.

**Timed return.** A trial packaged with `package_native.py --trial` boots slot A on trial with one try. init waits
up to 600 s for the Effector server to accept the agent; otherwise init (or the kernel, at 120 s, if init never
confirms) restarts the board, and the spent one-shot gives Ubuntu. Restage p3 before the next one-shot: the loader
leaves the record with no tries. Never boot a seeded image (owner ID inside) in QEMU with networking.

## Hardware and local evidence, 2026-12-13

[Trial 11](../../issues/205-MOB-0023-a733-boot-and-device-baseline.md#native-trial-11-on-the-orange-pi-4-pro-2026-12-13)
at `2787405d717d` preceded trial 12. It reached the desktop
on eight CPUs. The HYM8563 supplied UTC over R_TWI2 before DHCP. Ethernet
negotiated 1000 Mbit/s and returned 30/30 pings after registration. The
Live heartbeat reached the server. Remote operations were unavailable.
Booting a RAM volume through firmware did not exercise the native SSD path.

### Trial 12 build and host checks

- `codex/205-MOB-0023-a733-nvme-live` at `faf8de82947c75dad508cd8fbae73cbfdf9cfd41`
  joined the previous RTC work, the desktop optics, the retained PCIe
  candidate `0f41eb393` and the SDIO identification model `82c0a3d26`.
  Merged into fast-test at `b206cb544`. All builds and runs used the track branch.
- Private ISO, 114294784 bytes, SHA-256
  `77706e0502215bd9e9781132dcc746ca6ec429cd1cebcb0d8a86d9636168b1a9`.
  Test-key manifest prefix `ff566705dea9ac4a`. The image excludes the QEMU
  fixtures. Compared all 159 payloads and eight configuration files after
  packaging. Relative to trial 11 only the two network benchmark grants
  were removed. The policy still says `agent off`. Neither storage write
  word is present. The physical run is recorded separately below.
- The aarch64 build, x86-64 kernel build and kernel budget check passed.
  The host ran 294 Rust tests in 18 groups and two extra tests using both
  private device trees. Those tests use model register reads. They select
  distinct microSD and SDIO controllers. The radio has no startup grant
  or firmware loader yet. The 19 firmware unit tests, four AAVMF probe
  cases (EL1, EL2 and two refusals) and the four-CPU ARM64 ISO suite passed.
- The same private ISO booted in a separate four-CPU QEMU virt machine
  from CD-ROM and USB, with networking disabled. Both boots verified 58
  images and mounted the RAM volume read-only. The desktop owned the
  console, so a first serial-only check missed `[INIT] READY`. Reading the
  init service log on both repeats found that line. The ISO hash was
  unchanged. The 800×600 emulated desktop went from anemone 0 to travel,
  first person and anemone 1. This supplies no A733 timing or HDMI result.
- On the PCIe branch at `0f41eb393`, the ARM64 smoke suite and the NVMe
  VFS suite passed on QEMU virt. KRN review and the full multi-machine
  gate remain pending. The separate EHCI serial proposal passed 17 EHCI
  and 11 OHCI host tests when applied to an isolated copy. It is excluded
  from candidate 12 pending DRV review.

### Trial 12 on the board and return to Ubuntu

**Ubuntu is the default.** Use a fresh one-shot command for each MIND
boot. Staging an image in `MIND-RESERVED` does not select it. The SD
wrapper clears the request and checks the readback before starting UEFI.
Keep both Ubuntu installations and their boot configuration intact.

- The installed SD wrapper SHA-256 was
  `7a4975a7fe7a1ed5f9944224f81412cca5069d8b7344d9dc94f563924a5c1b94`.
  The firmware uImage was
  `856589050d262da0b7dbb55dcaa329f0d0a595f62073fb5e84e45c5551689eb7`
  and the NVMe EFI launcher was
  `585a56e49531f839ca790a8bc900911f85c2db7395f04e6977954cf5a697c46d`.
  The 109 MiB image above, seeded locally, was read back in full from
  NVMe partition 3 before requesting one boot with `E`. Slot A reported
  `ff566705dea9ac4a` and 58 checked images. The Live volume ran from RAM.
- At 0.148 s the A733 kernel reported 1f6d:abcd, link up, 01:00.0
  10ec:5765, class 010802, BAR0 0x22100000 and Command 0x106. After
  parking bus mastering and masking INTx it refused the handoff at
  0x22100014, value 0x460001, fault 0, ESR 0. The NVMe enable bit was
  still set. The check stopped before reading CSTS. The kernel kept 40
  boot-services ranges and init started no NVMe driver. No controller
  reset, native capacity measurement or native sector comparison.
- The SD driver reported 63272960 sectors in read-only mode. HYM8563
  supplied UTC at 6.277 s. Init was ready at 6.316 s. Link up at 7.950 s
  (1000 Mbit/s full duplex), DHCP at 18.356 s, 30/30 echoes after DHCP
  (2.178/7.440/14.188 ms min/mean/max). At 22.650 s the server awaited
  activation. Operations used the xHCI CH340 cable.
- The compositor reported 3440×1440. The aquarium reached travel, fish
  view and the next anemone. Three minute windows counted 705, 553 and
  637 background frames. At 233 s all eight CPUs still reported online.
  This does not qualify sustained performance or display hotplug.
- Cable reboot 12931 returned to Ubuntu on microSD. The flag held 512
  zero bytes. The SD boot scripts, firmware, device trees, EFI launcher,
  partition layout and first MiB of the SSD matched the preflight. All
  167 original files matched the ISO. Only `MIND/RANDOM` and `MIND/REACHED`
  were additional files. The aquarium, video and ConfigAgent services
  were running with zero restarts.

### Trial 13 on the board and network return to Ubuntu

- Track build `codex/205-MOB-0023-a733-nvme-live` at
  `8d633f6346ebd0a86bcc89cff43b9f9b20860580`, merged to fast-test at
  `9fc9fddfb`. The trial included `ee6eb891b` (agent-on profile) and
  `9f99c0498` (parked controller report). The private 114294784-byte ISO
  before seeding had SHA-256
  `183b21c9529630a62f57216148ad34cdf320c8977f291781d76ca33c76cc2cdf`.
  The test-key manifest began `9e7c9653ac86d487`. All 159 payloads and
  eight configuration files matched. Compared with trial 12 only the
  agent policy and boot modes changed among those eight files.
- The track build passed the local policy, agent, packaging, FDT and
  PCI checks. The ISO booted from emulated USB and CD on QEMU aarch64,
  reached init ready and kept wm running. These checks are separate from
  the physical run below and from a full landing gate.
- Same SD boot files, device trees, EFI launcher and storage layout as
  trial 12. Only the MIND partition was staged. The one-shot selected
  the RAM volume and verified the same manifest and 58 images. The
  preferred 3440x1440 mode and wm were active. The CH340 on xHCI
  answered hello, log and shell queries. The link counted one damaged
  frame at startup. All eight CPUs were online with increased interrupts
  and context switches over a 664-second interval. CPU 6 showed no tick
  increase in that interval. This does not qualify loaded timer behaviour.
- The retained PCIe link and parked command readback passed. The
  controller reported VS 0x10400, CAP.LO 0xff0103ff, CC 0x460001,
  CSTS 1. The final read at 0x06400e0c was link status 0x13, with no
  abort. CC.EN and RDY were both set. The kernel withheld the grant and
  kept 40 firmware memory ranges. No native NVMe service or disk access.
  The SD card was read-only. No native write test on either medium.
- The RTC reported a peer error, then a UTC seed at 6.317 s. GMAC
  reported 1000 Mbit/s full duplex at 7.978 s and DHCP at 18.366 s.
  The first network attempt preceded DHCP. TLS with the pinned key
  succeeded at 21.991 s. Matched the newly generated agent ID on the
  physical cable before server activation and observed operations ready.
  Three network health operations returned exit 0 with 35 services at
  uptimes 152, 244 and 757 s. Both ring log artifacts (40259 and 49943
  bytes) matched their reported SHA-256 and contained this manifest.
  The API field is `name` for ring selection. A prior request using
  `path` received HTTP 400. The cable shell refused `effector status`.
- The network reboot completed with exit 0. Ubuntu returned on the SD
  root, with the flag back to 512 zero bytes. GPT, SSD prefix, launcher,
  device trees and boot files matched. All 167 original files matched the
  image, with only MIND/RANDOM and MIND/REACHED added. The aquarium,
  video and ConfigAgent were active. No command replay, unattended
  re-enrollment, sustained network budget or update was tested. The
  agent and gateway stated that their state was volatile.

### Trial 14 with the same agent on the same board

2026-12-13, same build, manifest, boot chain and policy as trial 13.
Before the repeat boot the previous MIND endpoint was offline, activated
and had no queued or running operations. In RAM, added only this board's
verified owner ID to `data/effector/agent_id` on a copy of its assigned
volume. Six sectors changed within the MIND partition. Read back the
entire image and checked the partition table. The original ISO has no ID.

- The cable showed the same ID taken from the owner file at 6.468 s.
  DHCP at 18.356 s, pinned TLS at 22.325 s and server acceptance at
  22.501 s. The existing endpoint reported operations ready without
  another activation. Firmware again left NVMe enabled and ready.
- Network health returned exit 0 at 43, 106 and 283 s with 35 services.
  The two ring logs (37542 and 42245 bytes) matched their hashes and
  manifest. The screenshot (128545 bytes, 1280x535 PNG) matched its
  hash and showed wm, the aquarium and clock. This is the scaled capture
  of the 3440x1440 display.
- The gateway admitted `collect_logs` with `name=boot` and returned
  `not-found`. This Live run had no saved `log:bootNNNN.log`.
  Collect `ring` early while boot messages are still present. The later
  ring, health and reboot all succeeded. No durable boot log is claimed.
- A second network reboot returned to Ubuntu on SD. The one-shot was
  clear. Boot files, SSD prefix, GPT, all 167 original files and the
  local ID matched. Only that ID, seed and boot mark were additional.
  ConfigAgent, video and the aquarium were active.

For another test keep the ID on this board only. Check the endpoint and
pending operations before switching systems. Preserve the verified owner
file when restaging the same target. Re-enroll after identity loss or a
board change. Live status, journal and audit remain volatile. This run
does not demonstrate command recovery across a crash. The grant for this
build is 3600 seconds and 64 MiB per boot, whichever runs out first.

### Trial 15 with the long-running Effector allowance

2026-12-13. Retained the verified trial 14 binaries at `8d633f634`
(slot A, manifest prefix `9e7c9653ac86d487`, 58 images). The packager
at `2bd3e344c` changed only `netpolicy.txt` among the 167 files when
given the same input and date. The test image has one pinned Effector
destination, no shared agent ID and the enabled diagnostic policy.
The owner selected 365 days and 10,000,000,000 bytes per boot for
this endpoint. The optional netbench allowance is unchanged. Built
on the track branch, merged to fast-test at `6b7306331`, then ran
47 agent and packaging host checks, 13 network policy checks and
11 Python tests on the track branch.

Staged the new policy and a fresh random seed on a RAM copy of the
assigned partition with its existing owner ID. Four sectors differed.
Read back the entire staged region and checked the partition table.
The SD boot script still selected Ubuntu except for the one-shot.

- The board reported the exact time and byte grant at 6.324 s.
  Both the cable log and the network ring log show it. The agent
  used the existing ID at 6.489 s, DHCP completed at 18.337 s, pinned
  TLS at 22.193 s and the agent was accepted at 22.356 s. No manual
  activation. Health returned exit 0 at 52 s with 35 services. The
  37,473-byte ring matched its SHA-256 and boot manifest. This short
  run checks configuration and command delivery only.
- One network reboot was requested. The server started it at
  20:46:57.633 UTC and recorded a timeout at 20:47:42.771 UTC.
  The SD Ubuntu returned with a new boot ID, the one-shot cleared
  and its own agent ready. No retry or cable reset was issued.
  Trials 13 and 14 had completed the same operation. See the
  [EFF report](../../issues/requests-EFF.md#live-reboot-result-after-a-ring-transfer-mob-2026-12-13).
- Matched the SD boot scripts, device trees, GPT, SSD prefix, EFI
  launcher, all 167 files against the updated expectations and the
  local owner file. PCIe still reported CC 0x460001 and CSTS 1.
  Firmware owned the active queues. Native NVMe remains unqualified.
- A subsequent ordinary boot again selected SD Ubuntu. HDMI, video
  and ConfigAgent started. The Ubuntu aquarium waited for the LAN
  address at 12.418 s and opened Telnet, raw ANSI and HTTP by 24.489 s.
  Both systemd units had zero restarts. Clients saw advancing frames
  on all three ports. On the Ubuntu NVMe root the application files
  and startup units were checked offline only.

### Thermal sensors and CPU clocks under MIND, trials 16 and 17 (2026-12-16)

[205-DRV-0153](../../issues/205-DRV-0153-the-a733s-thermal-sensors-in-sunxi-ths.md) has the hashes and lines. The board is now cardless: SPI U-Boot starts Ubuntu from NVMe, and `UOVNEXT.BIN` on the EFI partition requests one MIND boot. Radiators and a fan were fitted on 2026-12-15.

- `sunxi_ths` wrote the SID's calibration. The words were 0x07ee07ef 0x07f907f3 0x000007eb, exactly Linux's.
- It read five sensors: big CPUs, DDR, NPU, little CPUs and GPU. Over six minutes of the Live desktop the readings fell from 35.5–37.5 °C to 31.6–33.6 °C, and every sensor kept sampling. Ubuntu under the recorder's load read 43–56 °C. The two runs are not a matched load.
- The firmware leaves both CPU clusters at 1014 MHz (PLL N 39 from the 26 MHz crystal) and the DSU at 780 MHz. MIND changes neither. Linux runs them at 1794 and 2002 MHz.
- Trial 16 found two faults. +0x20 is a write-to-clear status, which the driver had read back as an enable; this is now fixed. The HYM8563 had its low-voltage flag set with no time server, so TLS failed and the Live agent never connected.
- For trials:
  - write Ubuntu's synchronised clock to /dev/rtc0 (`hwclock -w`) before arming;
  - package with `--time-server` so that timed can set the clock;
  - keep the effector485 cable (COM17) as the return path. The Effector server has no reboot operation for this agent.
- No thermal protection beyond logging was exercised: no trip was reached. The passive-trip load limit waits for KRN.
- **No RTC backup cell.** The maintainer's word to MOB, 2026-12-16, about 07:00 UTC, was «Батарейки нет». A cold power-off loses the HYM8563's time, so MIND needs timed's NTP servers after a cold start.
- The shared window at 10:37 UTC repeated the readings. In that build a `--trial` image kept the Live agent from connecting (`TRIAL IDENTITY REFUSED: NO KEPT AGENT ID`; changed since by 205-EFF-0043). init then restarted the board into Ubuntu 10.5 min after READY, by itself.

### Linux peripheral reference after trial 14

On this uncooled board, Ubuntu 5.15.147 exposed two cpufreq-dt
policies with the ondemand governor. CPUs 0–5 reported 416–1794 MHz
and CPUs 6–7 reported 416–2002 MHz. The CPU thermal zones reported
passive trips at 70 and 90 °C and a critical trip at 110 °C. A later
sample during Ubuntu display work reached 96.524 °C on the first
zone. No load qualification or native MIND temperature reading follows
from these samples. Use the [thermal request](../../issues/requests-DRV.md#a733-peripheral-work-after-first-boot-mob-2026-12-13)
before sustained work.

The Linux reference had VIPcore bound to 0x03600000, the GPU at
0x01800000 unbound, no DRM render node, and Cedar device nodes.
ALSA listed HDMI and I2S4 with ES8389 at I2C7 address 0x10.
Enumeration alone does not qualify media or acceleration under MIND.

### First native NVMe read, 2026-12-16

MIND's loader shut the SSD down (CC.SHN, 26 ms) and disabled it (CC.EN, 8 ms) before the handover (205-PRT-0023). The kernel then found it idle, granted it, and took back the firmware's 72800 KiB of boot-services memory (205-KRN-0375). `nvme` started read-only by init's word (205-KRN-0350). It identified HYV128X3(XT), firmware VC400618, 250069680 sectors, and read sectors 0–2047 with SHA-256 `ac459828…`, equal to Linux's. Partition 1's first MiB was equal as well, apart from Linux's one-byte mounted flag. No write was sent. The run was one one-shot boot; the return went over the effector485 cable, and the original MIND image was restored. No SSD-removed boot and no NVMe restart were tested.

### Next native read

Agree on the shutdown of enabled firmware queues with KRN and PRT before
changing ownership. Preserve refusal on a failure. Compare the primary
driver's sectors 0–2047, controller, read-only policy and size against a
fresh Linux reference. A separate run without the SSD needs a boot source
independent of it. Cold Ethernet, EHCI serial, sustained native storage
and rollback still require distinct tests.

### NPU: Linux identity reference and the native first contact, 2026-12-16

- **The board as found.** It was cardless: Ubuntu booted from the NVMe root (`uov_boot=spi-nvme`, no `mmcblk`). The SD wrapper and `/boot/mind-a733/state` of trials 11–15 were absent. The operator's selector keeps `UOVNEXT.BIN` on the ESP. The board is reserved for the Linux demonstration (`ALL/2026-12-14T2124Z-HUMAN-…`), so no MIND boot was made.
- **The Linux reference.** Read in Ubuntu, read-only, with vipcore's clocks and `pd_npu` on: model 0x9000, revision 0x9202, date 0x20230518, time 0x18222200, customer 0x1000003b, product 0x05090009, ECO 0x08000000. The PCK, CCU and R_CCU states are in [178-MOB-0024](../../issues/178-MOB-0024-a733-npu-native-path.md#linux-identity-reference-2026-12-16).
- **The path.** No NBG. VeriSilicon's MIT vipcore sources for the device, Mesa's MIT NN v8 encoding for jobs ([decision](../../issues/178-MOB-0024-a733-npu-native-path.md#path-decision-2026-12-16)).
- **The native first contact.** `npu-identity` in `link.conf` makes init power, reset and clock the NPU, read and log its identity, and stop it again ([178-KRN-0341](../../issues/178-KRN-0341-a733s-npu-memory-interrupt-and-dma.md#on-the-board-2026-12-16-inits-steps-and-the-identity-read)). No A733 boot touches the NPU without that word.
- **On the board** (window image d21bbb077, 10:37–10:49 UTC, warm reboot, the firmware's clocks): MIND read model 0x9000, revision 0x9202, customer 0x1000003b, product 0x05090009 and ECO 0x08000000, with idle 0x7fffffff, and stopped the NPU again.

## Observed Linux baseline

The captured running device tree reports a 4 GiB RAM range starting at
0x40000000, with a 16 MiB BL31 reservation at 0x48000000 and additional
firmware/display reservations. All reserved ranges must be carried through
and excluded from allocation; the BL31 range alone is not the complete list.
It names eight PSCI CPUs with MPIDRs 0x000, 0x100, ..., 0x700 and SMC.
The reader from KRN-0340 decoded those records locally; this does not test
CPU startup in MIND or validate an eventual UEFI memory map.

| Resource | Captured vendor-tree description | MIND status |
| --- | --- | --- |
| GIC | GICv3, distributor 0x03400000, redistributor 0x03460000; no ITS found | Reader finds the records; physical interrupt handling untested |
| Console | UART0 at 0x02500000, `allwinner,uart-v100`, SPI 2 through wakeupgen; no explicit stdout-path | KRN-0340 adds stride 4 / width 4, explicit forwarding and serial0 fallback; physical output untested |
| Timer | Virtual timer PPI 11, directly under GIC | Reader finds interrupt ID 27; short native cpus samples below show advancing tick counters; no calibrated timer test |
| Watchdog | `allwinner,wdt-v103` at 0x02050000 | U-Boot watchdog-only trial consumed its flag and returned to Ubuntu without its failure marker; native watchdog-test trials below also returned to Ubuntu after their deliberate CPU stop |
| PCIe / SSD | Linux discovers Realtek 10ec:5765 with the Gen1 overlay and bounded retry | Ubuntu NVMe-root boot tested; no native MIND A733 PCIe claim |
| NPU | Separate A733 NPU/DMA work | [178-MOB-0024](../../issues/178-MOB-0024-a733-npu-native-path.md), [178-KRN-0341](../../issues/178-KRN-0341-a733s-npu-memory-interrupt-and-dma.md); no native MIND execution |

The physical UART settings used by vendor Ubuntu are 115200 8N1. The saved
vendor tree does not provide `current-speed` for this console; selecting it
does not establish that MIND has initialized its clocks, pins or baud rate.

A later read-only Linux check on 2026-12-10 found the same SD boot, both
aquarium services active, the 119.2 GiB NVMe and its three partitions present,
and the 512-byte trial flag zeroed. The mounted SD root's ext4 error counter
was zero; no block-I/O or ext4 error line was found. This is not an offline
filesystem check. The vendor log does contain `wait dma hold bit clear
timeout` while retuning the SD controller at 150 MHz and the SDIO controller
at 200 MHz; tuning-window reports follow each group. It also retains the
boot-time PCIe speed-change timeout before the working Gen1 link. These
messages are preserved in the private `linux-health-final/` evidence,
not presented as either a fault-free Linux driver or a diagnosed MIND stop.

## Debug connection

The manufacturer's manual, section 2.10.1 (printed page 35, PDF page 42),
shows the three-pin DEBUG header beside USB 2.0 and the end of the 40-pin
header. The photo labels GND, RXD and TXD. Use a USB-to-TTL adapter with
3.3 V logic: GND to GND, adapter RX to board TX, adapter TX to board RX.
Do not connect an adapter power wire; the board retains its own USB-C supply.
Confirm the labels and board orientation against the photo rather than
interpreting a left/right pin order without that orientation.

[Manufacturer's manual, mirrored PDF](https://device.report/m/91197f6046cb59a7032ee5fc45f08cafa9986e213bff7a8abf2d8be2492f23ce_optim.pdf#page=42).
The maintainer currently has HDMI only and no debug adapter connected.

## Prepared firmware and storage

The pinned [EDK2 candidate builder](../../tools/a733_firmware/README.md) is in
main. Its candidate uses RAM-only variables, excludes SPI FVB/FTW and the
upstream bitmap logo driver, and passed packaging/CRC/hash checks. The uImage
is staged on the board under `/home/un/mind-a733-firstboot/artifacts/`, with
manifest and source licences. Its SHA-256 is
`55f06cd38a285c7f7a9113c1e3563ce09f2565c39a6240ed63dd025775ae0f7f`.
It was selected once by the opt-in boot script and ran the separate EFI
probe from NVMe. No SPI write was performed.

The probe at `056d11d00` completed on the board on 2026-12-10 and reset to
SD Ubuntu. The private journal is
`D:/OrangePi4/mind-port-20261209/efi-firstboot-20261210/probe-056d11d00-complete.log`,
SHA-256 `1f879fb60cbf19a624851d5068684a60aad7fcaf96113d81af546c8862a737b9`.
Its ELF/EFI execution is separate from MIND's loader and kernel.

| Observed EFI fact | Value |
| --- | --- |
| Probe SHA-256 | `231c637ba421bc4c1461a73dfcd2cc327f45ef7073807278a068f648a0c86376` |
| Entry level | EL1 |
| Installed private DT | 215204 bytes; SHA-256 `54f0995a558d072bb6c2f34de34e19ced25f4af40448820b8aa7feec7d04416b` |
| CPU descriptors | Eight, MPIDR 0x000 through 0x700; startup not tested |
| GOP | 1920x1080, stride 1920, BGR; two handles name the same framebuffer |
| Framebuffer | 0xfe000000, 8 MiB reserved by the firmware |
| DT reservations protected by EFI | 0x43000000..0x430a0000; 0x49340000..0x4a000000; 0xbbf10000..0xbc320000; BL31 0x48000000..0x49000000 |

Reserved allocations are rounded outward to the pinned EDK2's AArch64
64 KiB runtime granularity. Its first probe refused a 4 KiB-aligned base;
the older AAVMF used by QEMU accepted that base and did not reproduce the
board's refusal. The fixed probe passed valid-DT, invalid-DT and unmapped-
reservation QEMU runs (Effector `20261210115103.370772101_006629`) and then
the actual board trial. This map was captured before loading an OS; it is
not the final ExitBootServices map.

The register-reading probe at `44964f3ce` also completed on the board, with
the HDMI-retaining firmware described below. This was **probe mode**, with no
MIND child loaded. Its EFI SHA-256 is
`83552c32c61867ee658f37450899fd309b6fe77cfe399ac5df963612d68df1f8`.
The extracted journal is
`D:/OrangePi4/mind-port-20261209/efi-firstboot-20261210/probe-44964f3ce-mmu.log`,
SHA-256 `543e46b51537d557fcaf269cd18376ed5e35f5cbade9a3b16c244cae7426fbc5`.

| Register at probe entry | Observed value |
| --- | --- |
| CurrentEL | EL1 |
| SCTLR_EL1 | `0x30d0180d` (MMU enabled) |
| TCR_EL1 | `0x280803518` (`T0SZ=24`, `IPS=2`) |
| TTBR0_EL1 | `0x13ffef000` (above 4 GiB) |
| MAIR_EL1 | `0xffbb4400` |
| ID_AA64MMFR0_EL1 | `0x101122` (`PARange=2`) |

These are firmware registers before DT allocation and child loading, not
the kernel's registers. They do not identify a failing MMU transition. The
probe again protected all four reservations, installed the DT and recorded
GOP 1920x1080 BGR. Ubuntu SSH returned after 63.5 s with a new boot ID, its
root on SD and the trial flag consumed. The aquarium services were restored;
the stored mode is again `mind`, but the experiment remains disarmed.
All twelve packaging/input checks and all four QEMU probe cases passed on
UN-LEGION9 (Ubuntu 24.04 under WSL2, QEMU/AAVMF 8.2.2/2024.02): EL1, EL2,
invalid DT and unmapped reservation. The QEMU runs check the EFI application,
not A733 hardware emulation or MIND kernel execution.

The [NVMe audit](../../issues-audit/2026-12-09-orangepi4pro-nvme-boot-prep.md)
records the actual SD-loader/NVMe-root Ubuntu boot and subsequent return to
SD. The disk holds a 512 MiB EFI partition, a 59.4 GiB Ubuntu root, and an
59.4 GiB MIND allocation. The first 98,566,144 bytes of the latter now contain
an experimental Live ISO with confirmed slots; the GPT and Ubuntu partition
were unchanged. Boot without a card and a permanent
dual-boot selector are not established by that experiment.

The H5/H618 image layout must not be used: its boot partition overlaps the
A733 vendor boot package beginning at byte 16793600. A future supported
catalog entry and writer must describe and check the complete A733 layout.

## MIND loader trial

The exact `cd18692b5` kernel with the existing `watchdog-test` feature was
packaged as a signed Live ISO, including a RAM-backed volume and confirmed
slots. This avoids requiring native A733 PCIe during the first kernel trial.
The nested-partition image passed QEMU through INIT STARTED (Effector
`20261210120855.756229176_006643`); its saved result records the configuration.

The board then persisted `MIND-REACHED 1 1 HANDOVER` and returned to SD Ubuntu.
This stage precedes ExitBootServices and does not establish kernel entry.
Image SHA-256 before the loader wrote its stage record:
`b0c09fab9ce369362b9aeef7d17e9c78ed47db532cdf1573fa06527c46a12d5b`.
Private EFI chain log SHA-256:
`3f368701e372dd1d0b7621d161ba29b2c58886b0823d4756e8921a929695540d`;
REACHED record SHA-256:
`7dccad462cffe61e74b3a424f984b35fdd75cc16b5b43d029c933448e71b846a`.

The pinned platform's `SunxiHdmiDxe/HdmiOnExitBootServices` explicitly disables
the display layer and blender. The MIND candidate builder now retains this
scanout, whose GOP memory remains reserved; this is a source-level finding,
not yet a successful hardware display result. The revised candidate built locally
at `5d260ab9f`; all twelve packaging/input checks passed after its merge into
fast-test `003819c4e`, and disassembly confirms the HDMI exit callback is a
single RET. Its uImage SHA-256 is
`663da685331a3d24498e63926347932a95b84e5156fda9cdc2091ff39224e487`.
The board persisted a new `MIND-REACHED 1 2 HANDOVER` and returned to Ubuntu;
that remains loader evidence, not a kernel-entry observation.

Ubuntu's boot log identifies its SWIOTLB pool as 0xf7000000..0xff000000,
covering the MIND GOP buffer. An all-zero read after Ubuntu's restart is
therefore not evidence that MIND wrote nothing. A private diagnostic Ubuntu
DT overlay reserves 0xfe000000..0xfe800000; the next Linux boot allocated
SWIOTLB at 0xf6000000..0xfe000000 instead. The final overlay retains Linux's
linear mapping (no `no-map` property), since this vendor kernel refuses
`/dev/mem` access to its no-map range. It is loaded beside the PCIe Gen1
overlay, and does not change MIND's supplied DT or the disk layout. Its
SHA-256 is `8c37da27f63097cf7b66c5891debadf1f593cc655432a2a2b1e3caffd9ac5478`.
A bounded watchdog-only trial checked this reservation with a read-back-verified
8 MiB pattern, SHA-256
`ef99d513dd460624ef017b5dd60062d0858cde7e2d1199c68a4c4a93bc23169f`.
After reset, its hash was
`1fd4d01834e3c361a3b86cccf945f390ed75886d9ac838776e3b44652882acaa`;
no page or byte matched the pattern (alternating FF/00 regions). Thus this
reset/recovery path does not retain the tested framebuffer even when Linux's
allocator and SWIOTLB exclude it. The exact clearing stage is not established.
The temporary overlay was disabled in orangepiEnv after the experiment.
Recovered RAM is not used as evidence of a kernel message. HDMI observation
or the pending UART connection is still needed.

## Build and regression evidence

KRN-0340's implementation is `cd18692b5fafd120c868df4fd26d3fcf9e71ae0e`.
Its expanded regression record is kept privately in
`D:/OrangePi4/mind-port-20261209/build-checks-20261210/regression-matrix.json`.
At 17:05 UTC on 2026-12-10, 43 of 47 standard x86/AArch64 CI groups have a
captured successful exit. Four groups have complete passing suite transcripts
from operations that timed out later: ARM programs/shell/four CPUs, tools,
files/block store, and x86 files/block writes. These are explicitly marked
`RETAINED-COMPLETE`, not successful aggregate operations. No standard group
remains pending. ARM previous-release update (`006796`) and link-update
(`006801`) passed on x32; ARM network/TLS/Effector (`006822`) passed on i9
in 1903 seconds. Platform-specific skips remain visible in the full logs.
The record retains earlier failures, the unchanged isolated checks, exact
sources, machines and QEMU versions. It is neither the integrator's gate nor
native board evidence.

The earlier i9 network operation (`006713`) timed out after its CI shell,
Python and mcopy processes were observed stopped (state T) in a background
process group sharing the agent's controlling terminal. No QEMU remained at
that point. The originating stop signal was not captured. Its fixed deadline
and late acknowledgement recorded cleanup; later inspection found those PIDs
gone. Repeating the same group synchronously under `setsid --wait`, with a
preflight confirming no controlling terminal, passed without changing source,
assertions or timeout. The original mcopy read also passed twice in a bounded
separate session without changing its source image. These observations support
a host execution-context diagnosis, not a native MIND fix. Effector's repository
has issue 112 for terminal isolation and issue 111 for late-result output
retention; no Effector production fix is claimed here.

The completed i9, acc2 and x32 logs are archived under `i9-final/`,
`acc2-final/` and `x32-final/` in the private evidence root; terminal/process
receipts and the retry command are under `effector-terminal-diagnostic/`.

The firmware branch merged main `50fa6eb96` (round 217) as
`04f26cdb747676fd5862025fadb313e06aec5aa1`. On x32, Ubuntu 22.04 native,
QEMU 8.2.2 from qemu.org and AAVMF 2022.02, Effector build `006778` passed
x86 and ARM builds/fixtures and built the EFI probe. Fast-test `43945e803`
received this built source before check `006782`, which passed:

- the kernel budget (8790/8790), FDT (14), watchdog (4) and IR (26) host tests;
- all twelve firmware input/packaging tests and four QEMU EFI-probe cases;
- the AArch64 boot/fault-containment and U-Boot device-tree groups;
- a comparison with prior main `f6acb3de5`: vendor UART, console fallback,
  forwarded SPI and vendor watchdog fail before and pass after the change;
  PPI refusal and reserved-memory controls pass on both.

The logs and harness are in `build-checks-20261210/integration-main-217/`
under the same private evidence root. The collected 42-file archive has
SHA-256 `c9b716d5d1d156cf7d642f3c221aed21f7029e42a71480ab76eb28f04a0f7670`.
The x32-built EFI probe is `c6c65e0aa6590d616e2124575dddf04a0d9bae327b48abbc6b0ded8ebcf16985`;
it was not deployed over the native probe identified above. No build or test
ran on fast-test.

An additional diagnostic used Cortex-A53, four CPUs, 4 GiB, high memory and
entry at EL1. With ACPI disabled, both the first run (`006783`) and one
unchanged isolated retry (`006789`) reached MIND and its shell but failed the
normal suite's clock assertion. The boot log names RTC 0 and the service
correctly says no clock until it is set. AAVMF's
[PL031 client](https://github.com/tianocore/edk2/blob/edk2-stable202202/ArmVirtPkg/Library/ArmVirtPL031FdtClientLib/ArmVirtPL031FdtClientLib.c)
disables its owned RTC node in the supplied tree. The normal suite expects a
set clock; this extra configuration is not a passing suite or a demonstrated
MMU failure. The distinct ACPI-enabled configuration (`006794`) passed the
unchanged normal suite, including applications, four active CPUs, about
3997 MiB of free memory ranges, stack guards and shutdown. It narrows the
EL1/high-memory investigation but does not emulate A733 or validate its
firmware-to-kernel transition.

A private userspace timing diagnostic on the actual A733, pinned to Linux
CPU 0, ran the production `common/fdt.rs` against the exact 215204-byte
installed DTB for 32 iterations. The combined `board`, `cpus`, `reserved`
and `devices` reading took 87.95 ms median, 97.21 ms maximum; it found eight
CPU descriptors, four reservations and 85 device records. This does not
support a 16-second delay in that pure parser on this Linux configuration.
It does not measure firmware loading, kernel startup, MMIO, serial output or
the kernel's assembly of its node table. The diagnostic was built with
`rustc`, `aarch64-unknown-none-softfloat`, optimization level 3 and a minimal
Linux syscall entry; its bytewise C memory helpers differ from the kernel's
runtime. Inputs, source, binary and raw timings are retained privately in
`build-checks-20261210/dt-timing-linux/`. No boot setting or firmware was
changed for this measurement.

## Next hardware evidence

PRT-0021 still requires a captured reset-to-U-Boot-to-UEFI trace and MIND's
loader and first kernel line with exact firmware/build IDs. The EFI probe
supplies the intermediate map, installed tree and entry level. KRN-0340 then
requires a peripheral interrupt on this configuration; the native USB trial
below now records all eight CPUs online. The USB driver polls and does not
supply evidence for that interrupt criterion.
A working Linux desktop, parser tests and QEMU results do not replace those
checks. Storage, display, network and NPU support remain separately scoped;
none is inferred from the firmware candidate merely building.

## Observed MIND shell — 2026-12-10 17:32 UTC

The maintainer observed the HDMI prompt `MIND>` during the second attended
trial, requested at 17:32:34 UTC. This establishes execution through the
kernel and shell on this board with the HDMI-retaining firmware; it does not
establish keyboard input, eight-CPU operation, native storage or USB support.
The first attended trial at 17:24 UTC was missed by the observer, not a
confirmed black screen or failed kernel boot.

The unchanged kernel is `cd18692b5fafd120c868df4fd26d3fcf9e71ae0e`, built with
`watchdog-test` in a confirmed-slot Live ISO. That feature intentionally stops
the CPUs after 20 seconds, so the return to Ubuntu is part of this experiment,
not a diagnosed crash. The deployed uImage is
`663da685331a3d24498e63926347932a95b84e5156fda9cdc2091ff39224e487`, EFI probe
`83552c32c61867ee658f37450899fd309b6fe77cfe399ac5df963612d68df1f8`, and kernel
`d5a1d58ae34e04f3ab450924595ca17e0067c03f90644728e7859238b3d0c106`.
The loader persisted `MIND-REACHED 1 4 HANDOVER`; this marker alone still
precedes kernel entry. The independent HDMI observation supplies the new evidence.
Ubuntu was reachable again at 17:34:21 UTC with a new boot ID, the trial flag
zeroed and its SD root unchanged. Both aquarium services were then restored.
Private receipts are under
`D:/OrangePi4/mind-port-20261209/observed-boot-20261210T173234/`.

The maintainer then connected the USB RS-485 cable. Ubuntu enumerated CH340
`1a86:7523` as `/dev/ttyUSB0` on the integrated DWC3/xHCI at `0x06a00000`.
An eight-second receive-only check at 460800 baud collected 178 bytes, including
repeated frames naming `effector485`. The workstation daemon uses COM17 and
reports the slave offline. This shows host-to-board traffic, not a working
native MIND link or verified bidirectional reliability.

At the 17:32 trial the native binding found xHCI through PCI only; its board EHCI list
contains H3, H616 and A64 compatibles, not A733's vendor nodes. The USB path
therefore needs explicit A733 platform grants and controller/PHY initialization.
The requests to [KRN](../../issues/205-KRN-0343-a733s-usb-controllers-in-init.md)
and [DRV](../../issues/requests-DRV.md#a733-usb-host-and-ch340-link-mob-2026-12-10)
name the observed port and the qualification needed. A USB serial converter
plugged into the board is not the DEBUG UART adapter and cannot capture early
boot before MIND's USB stack starts.

A subsequent bidirectional Linux check used the unmodified `mindlink` from
this branch, statically cross-built for AArch64 GNU/Linux. The existing
Windows COM17 daemon recognized `mindlink serve on orangepi4pro`. It sent
262144 bytes in 7.315 s and fetched them in 7.078 s; byte equality and SHA-256
`434e3f0ddb7cf71c8c7227e7dcdbf3b3e0a7d643382d610a812dfe08e9821aab`
matched. This is one successful round trip, not a sustained reliability test.
The slave exposed only its temporary test directory, without `--run` or a
shell, and was stopped after the check; the local cable reservation was
released. Both aquarium services remained active. The first dynamically
linked helper did not run because Ubuntu lacks GLIBC_2.39; rebuilding that
same tool statically made the test possible without replacing system libc.
The private `link-roundtrip.json` receipt records the operations and times.

## Native USB implementation — 2026-12-10

205-KRN-0343 adds init's first platform xHCI binding: a host-mode `snps,dwc3`
node under the enabled `allwinner,sunxi-plat-dwc3` wrapper, with the exact
single page-aligned register range from the tree and the kernel's node table.
It grants that range in SLOT_DEV0 and the retained DMA allocation in SLOT_MEM;
205-DRV-0136's driver polls, so no IRQ capability is lent. PCI xHCI keeps its
existing path. Init checks the controller's address width and halts this
platform controller before clearing its retained DMA on a service restart.
A stop timeout quarantines the service and leaves the allocation untouched.

The unmodified pinned firmware's ExitBootServices callback resets USB clocks
and PHY. The first native path needs the PRT-0021 firmware variant that keeps
DWC3 powered only after a checked halt. That dependency is explicit: no native
PHY initialization, working keyboard, cable or recovery result is inferred
from this binding. DRV owns usb_host, MOB owns init and the physical tests.


## Native USB, console and eight CPUs — 2026-12-10 20:02–20:13 UTC

Two short native runs used the same confirmed-slot Live image, with the
watchdog-test kernel intentionally stopping the CPUs after 20 seconds.
Init selected DT node 49, DWC3 at 0x06a00000, 1 MiB, and passed the tree's
`maximum-speed=super-speed-plus`. The driver polled; no USB IRQ was granted.
The firmware retained DWC3 power/PHY after its bounded halt. Other USB2
controllers remained reset. This is firmware-dependent host initialization.

| Artifact | Revision or SHA-256 |
| --- | --- |
| OS build | `6095805fef8289cb93ecb956385326db313846d9`, including DRV `1ccbecd21` |
| Firmware builder | `d4996fea5`, pinned platform `408c9cb091d0aa991b78a20cc8162b4ace385a4d`, EDK2 `b03a21a63e3bd001f52c527e5a57feddb53a690b` |
| Firmware uImage | `7db98d4e27a2a8d9a6d63667cf7e9803122331f7613656ce1cce7d28a0b038c1` |
| ISO, 99,614,720 bytes | `2e1881a05aa1ff3ab482f9117d23f5507526a0b8f2ee3b82815e91b24726914b` |
| kernel.elf, watchdog-test | `d5a1d58ae34e04f3ab450924595ca17e0067c03f90644728e7859238b3d0c106` |
| init.elf | `2c7f0ff966da1b25865662eba27e616adc0da63b576f60e2ad5b7d28cb8f862c` |
| usb_host.elf | `9552c990efc1d09a4700d15c4778a84b8c4c5903ceb46ae93d3c8d64af7ffde4` |
| EFI probe | `83552c32c61867ee658f37450899fd309b6fe77cfe399ac5df963612d68df1f8` |

The first run enumerated CH340 `1a86:7523` on port 1 at full speed and
answered Effector hello and a log read. A shell request for `uptime` returned
exit 1: it names a program, whereas this interface takes supported shell
commands. The API's completed state alone was not command-success evidence.

The second run answered `cpus` and `ps` with exit 0. CPUs 0–7 were all
`ONLINE=true`, identifiers 0x000 through 0x700, each `FPU=FP/SIMD`. Tasks
were running on different CPUs. The early loader line `1 CPUS` precedes
kernel SMP startup; it is not the final online count. This short sample is
not an SMP stress test or proof of the heterogeneous cores' power management.

The same run replaced usb_host with its boot image. The log records:

```text
6.867 init: [INIT] STOPPED usb_host PID=5
6.868 init: [INIT] usb_host BACK TO ITS BOOT IMAGE
6.873 init: [INIT] STARTED usb_host PID=35
7.106 usb_host: [USB] 1A86:7523 ON PORT 1 (FULL SPEED)
7.856 usb_host: [USB] SLOT 1 ENDPOINT 5: POLLED (PACKET 32, INTERVAL 0)
8.298 shell: [SHELL] FOR THE LINK'S CONSOLE THE SHELL RAN CPUS
```

Hello and the second `cpus` request succeeded after that restart; the shell
remained PID 32. This exercises init's platform halt/retained-DMA path, driver
reinitialization and serial reconnection once on this configuration.

Both watchdog trials returned to SD Ubuntu, consumed the one-shot state,
and kept the fallback boot script. Aquarium services were restored after
Ubuntu finished starting. No SPI write or native NVMe write was involved.
The firmware's halt-failure cold-reset path passed the register-model checks
but was not fault-injected on the board.

Private receipts, operations and complete logs are in
`D:/OrangePi4/mind-port-20261209/native-usb-20261210/`, trial-1 and trial-2.
The log hashes respectively are
`8120a7feb653d9e519dce002ebd46e05b340584b170fcb9c83c0ca175fef0a9b`
and `8fb73797b22be7799405b4c07235e8e001ae442a9d0c2604b84f4bd73aa9940d`.
Long register dumps exceed logd's 200-byte record and are truncated; DRV was
notified. The complete early UART trace remains unavailable.

The combined build passed aarch64 build, boot/fault containment (352 s) and
USB image (301 s) on i9 through Effector operation
`20261210195514.741354676_006952`, Ubuntu 24.04/WSL2, QEMU 8.2.2 TCG.
Tests were unchanged. These are regression results, not native USB evidence.

At the end of the two short trials, the remaining USB acceptance was:
- A checked upload is blocked by the read-only Live volume: init cannot
  create or scope `data/link`. The [KRN request](../../issues/205-KRN-0346-links-files-in-ram-on-a-live-boot.md)
  proposes a confined volatile RAM directory, shared with init's replacement
  reader; no writable persistent-storage behavior is claimed.
- The Logitech receiver remains on the separate EHCI hub. It has not been
  enumerated by MIND on this board.
- Physical unplug/replug, sustained transfers and restart under transfer
  load remain untested. x86 USB regressions are running separately.


## Normal kernel and physical USB reconnect — 2026-12-10 20:23 UTC

The same 6095805fe services, signed for the normal kernel, passed a local
QEMU nested-partition startup check and were written only to the reserved
MIND partition. Its previous bytes, partition GUID/bounds and resulting hash
were checked. The Ubuntu partition and GPT were unchanged; the one-shot
flag retained Ubuntu as the next ordinary boot.

- Normal kernel SHA-256: `9a4a81390d5235a7afd78c404f3903378d8e910f569000e30b870614dc658cf0`.
- ISO SHA-256: `c243a5e0970e1367316169efdf664eb8bf4aa570259d2a8109cfd44933dc4634`.
- Firmware, init and USB service hashes are those of the preceding table.

The maintainer observed the persistent MIND> prompt and no visible errors,
and unplugged/replugged the cable at the board. The native log records:

```text
109.284 usb_serial: [SERIAL] THE CONVERTER IS GONE (NotFound)
109.538 usb_host: [USB] PORT 1: DISCONNECTED (PORTSC 000002A0)
112.081 usb_host: [USB] PORT 1: CONNECTED (PORTSC 000006E1)
112.261 usb_host: [USB] 1A86:7523 ON PORT 1 (FULL SPEED)
112.290 usb_serial: [SERIAL] CH340 1A86:7523 (VERSION 0x31) AT 460800 BIT/S (MAKES 461538), 8N1, NO FLOW CONTROL
```

Hello and shell time then succeeded. The daemon's endpoint poll never marked
this short interruption offline; the USB log, not that status flag, records
the physical event. The retained log's SHA-256 is
`6d38976d03a50b4cff45341ac96bbdf9c7036442e5a73557a7161c272ea0d015`.

An alternating console/log check then completed 60/60 requests in 94.37 s:
30 shell time commands with exit 0, 30 nonempty log reads, 853858 stdout bytes
in total. Shell median/max end-to-end times were 0.196/0.273 s, log
0.875/2.210 s. These include HTTP/polling overhead and are not a USB line-rate
measurement or a checked-file-transfer test. The normal kernel subsequently
survived another usb_host replacement (PID 5 to 48); cpus and ps succeeded,
all eight CPUs remained online and shell remained PID 32. A built-in program
also ran through the proper API: `run uptime`, exit 0, reported 7:23 uptime.

The board remains in MIND for attended testing. No timed watchdog-test stop
is enabled; the ordinary kernel still feeds its hardware watchdog. Evidence
is in `D:/OrangePi4/mind-port-20261209/native-usb-20261210/trial-3/`, including
operation results, timing samples, image manifest and QEMU startup log.

Checked uploads/replacement from an uploaded file still wait for the scoped
Live RAM directory. The separate EHCI receiver remains untested. Physical
replug and boot-image driver restart are now observed, but these short runs
do not establish long-term reliability or operation under storage/network
load. Native SD/PCIe, networking and the early UART trace remain separate.


### USB regression completion — 2026-12-10

The combined runtime tree 6095805fe passed the x86 build (689 s), fixture
build (342 s) and x86 USB image group (256 s) in Effector operation
`20261210201217.924383008_006967`. Its following standalone suite stopped
before guest startup because the invocation used a missing
`/usr/share/OVMF/OVMF_CODE.fd`. This was a launcher mistake, not a MIND result.

Operation `20261210203529.623878166_007004` used the CI group's existing
`/usr/share/ovmf/OVMF.fd`, then passed the unchanged usb, ehci and ohci suites
on x86 and aarch64. Both ran with four CPUs, on i9, Ubuntu 24.04 under WSL2,
QEMU 8.2.2 TCG. The tests and their waits were unchanged. This completes the
targeted USB regression set along with the ARM build/boot/USB-image checks
above; a full landing gate is still the integrator's work.


## EHCI keyboard preparation — 2026-12-11

The previous normal image remained responsive over Effector485 for more
than eleven hours. A fresh `cpus` read reported all eight CPUs online and
`ps` showed the same shell PID 32 and usb_host PID 48. This was idle uptime,
not a sustained SMP/memory qualification. The cable's reboot operation
returned to SD Ubuntu (boot ID b91bf90f-3200-404f-8ea2-993022367d66), with the
same root UUID. No physical power action was required.

The keyboard/mouse receiver is Logitech 046d:c534, full-speed, two HID
interfaces (boot keyboard and mouse), behind Terminus 1a40:0101 on EHCI1
0x04200000. The camera shares that hub; CH340 remains directly on DWC3.
Ubuntu read-only MMIO snapshots show both EHCIs HCCAPBASE=01000010,
HCSPARAMS=00001101, HCCPARAMS=0000a026 (no 64-bit DMA); each OHCI at +0x400
has HCREVISION=00000010. The USB2 binding and firmware handoff are extended
under KRN-0343 / PRT-0021; the initial image deliberately left those blocks
reset. The new firmware retains clocks/PHY only after all hosts stop DMA.
The board trial, HID input and replacement are still pending.


## EHCI receiver and normal-kernel baseline — 2026-12-11

The normal runtime `b94bbd46bbd9f08a32112a3971de8d4cb8c03796` boots with
both A733 EHCI/OHCI pairs and the DWC3. The previous failed trial exposed a
wrong handoff check: OHCI software reset completes in USB Suspend (HCFS 3),
not USB Reset (HCFS 0). The firmware and init now require reset completion,
disabled lists and USB Suspend, with bounded waits. EHCI schedules are
disabled before clearing Run/Stop, and halt completion is required before
DMA reuse. The earlier failure remains a failed trial, not a USB pass.

| Artifact | SHA-256 |
| --- | --- |
| MIND ISO, before loader markers | `ea0185c51d7e2b6f772b8375dcee726ad1008c5ffb2a1ffa66c5a7932f61d5b6` |
| Firmware uImage | `308518249ac80790d1ca9648316834aa06e9d7d4cda588a4b5aff50a90f13af2` |
| Kernel | `5bf4dd34b881fba2bb8742b44933d086643fbb76470aff4bea55af65e4071429` |
| init | `de005594d86fded379f4ce622ca8c30e1fba7d23448d17e439e8376f9f370fdc` |
| usb_host | `d8769695c7d9194c3a06e298b243bbfc8ef2bcfb135fd18375de8fa4dea1243d` |

Firmware sources remain pinned to EDK2 b03a21a63e3bd001f52c527e5a57feddb53a690b
and platform 408c9cb091d0aa991b78a20cc8162b4ace385a4d. Variables remain
RAM-only. Only the assigned MIND SSD partition was rewritten; Ubuntu remains
the next ordinary boot. MIND still uses a read-only boot volume in RAM.

Native observations, with Effector485 operation IDs retained privately:

- `e485-6b1bb440-12174`: EHCI1 enumerates Terminus 1a40:0101, Logitech
  046d:c534 and camera 046d:082c. usb_hid recognizes the keyboard interface
  (endpoint 81, eight-byte reports) and mouse interface (endpoint 82,
  report ID 2, signed 12-bit X/Y); both are polled and lock LEDs configured.
  This establishes enumeration, not yet human-confirmed keystrokes/motion.
- `e485-6b1bb463-12175`: eight CPUs online with tick/interrupt/switch counts.
  `check kernel security clock services` through link RUN (`12177`) reports
  22 passed, 2 failed, 2 skipped. Memory write/read/free, quota refusal,
  capability rights/revocation, IPC/lent pages, process lifecycle and fault
  containment pass. Both failures are the missing RTC device. RNDR and the
  boot-service test are skipped: CPU RNDR is absent and link RUN does not
  lend the lifecycle client. There is no boot RNG seed; random bytes remain
  refused, not silently substituted with an unqualified source.
- `kbench memory timer process workers --quick` (`12179`) exits 0. The
  generic timer reports 24 MHz and 41 ns resolution; 1 ms/10 ms sleeps have
  medians 1.00/10.0 ms. Allocation/free median is 70.4 us; touching/freeing
  1 MiB is 3.35 ms. Worker scaling is **not measured**: the image has no
  kbench worker allowance in memory.conf. These short samples are not
  latency guarantees or sustained SMP qualification.
- The shell launched wm through cable keyboard INPUT. `12189` shows wm
  PID 75 in the foreground, shell PID 32 alive, HDMI 1920x1080 inherited
  from GOP. Physical picture, mouse and keyboard confirmation is pending.
- `12190` replaces usb_host with its boot image, PID 5 to 77. Log `12191`
  records lost interfaces, bounded controller stop, DWC3/CH340 and both
  EHCI HIDs re-enumerating. The cable answers again; `12192` confirms the
  original shell and wm survive. No uploaded-file replacement is claimed.

The host's old effector485 lacked the console API. The existing host source
was built (17 unit tests passed) and deployed to the same reserved COM17
service, API 1.2, executable SHA-256
`45108a5dbff942df2d45f470cdb0c22acd02780ed81299c9a71a17c19207a040`.
Native link has no channel-1 terminal (`offered:false`); SHELL/RUN/INPUT/log
remain its supported operations. INPUT is the explicitly granted cable
keyboard capability. Foreground check output not captured from HDMI is not
counted as a passing test. Checked file exchange and retrieving screenshots
still wait for the KRN-0346/LNK Live RAM scope changes.

Effector operation `20261211082639.350570816_007392` passes unchanged usb,
ehci and ohci suites on aarch64 and x86, plus the x86 build, fixtures and USB
image group, on the b94bbd46b tree. ARM build/package operation 007386 and
the local QEMU normal-image startup pass too. Host reset/DT tests and firmware
packaging/probe checks pass. Remote configuration: i9, Ubuntu 24.04 under
WSL2, QEMU 8.2.2 Ubuntu, TCG, four guest CPUs. A full landing gate is separate.

Native storage, Ethernet/Wi-Fi, HDMI mode changes/hotplug and NPU remain
unqualified. The compositor also reports late wakeups and busy copies under
wm; these are recorded for measurement, not dismissed by the USB successes.
The RTC and entropy gaps are requests to their owners. Evidence lives under
`D:/OrangePi4/mind-port-20261209/native-usb-20261211/trial-4/`.


### Operator confirmation, aquarium and temporary time — 2026-12-11

The maintainer confirms physical keyboard typing, mouse control/window
movement and the native aquarium moving on HDMI, after the USB replacement.
The b94bbd46b image omitted wm.conf from its final payload despite the file
existing in the staging directory. Thus the first wm was the default abstract
background; the maintainer selected the aquarium in Settings. This omission
is fixed by PRT-0021's checked native packager, not by changing wm.

With aquarium motion `aquarium`, intelligence off, density setting 3 and a
10 FPS target, wm PID 75 records 22 fish and 171 KiB of scene state. Two
60-second windows report 623/602 frames, mean raster times 30/36 ms and
maxima 44/41 ms; the scene reports zero dropped simulation milliseconds.
Food counts advance (4 then 14 eaten). This is the stationary camera only;
fish-eye, travel, showcase, intelligence and NPU remain distinct tests.
Process-log receipts are e485-6b1bb9c1-12197 and e485-6b1bb946-12195.

While the aquarium ran, kbench's syscall/IPC/capability/memory/timer/process
quick groups reported 21 measurements, zero failed in 1.60 s (12201).
Representative medians: empty syscall 684 ns, IPC roundtrip 24.5 us, a
lent-page roundtrip 62.4 us, 1 MiB touch/free 3.28 ms, loader start 15.6 ms.
The log records quota reclamation and the measured spread; these short
measurements are not a scheduling bound or an eight-worker load test.

The desktop originally had no wall time because rtc had no device or initial
date. `date set` set the current UTC in the existing memory clock at 08:52:43;
`time` advanced and the maintainer confirms the desktop clock appeared.
This time disappears on reboot. The hardware RTC request remains open; a
working memory clock does not close its persistence criterion.

### Configured Showcase and bounded CPU decisions — 2026-12-11

Runtime `3d1b323c4c07e93f91b75495da9946f70ddda419`, normal kernel SHA-256
`5bf4dd34b881fba2bb8742b44933d086643fbb76470aff4bea55af65e4071429`,
uses the checked packager's explicit wm/memory configuration. ISO SHA-256
`384b48db19466a46f07cdf449fa3e02f50fa1c6e173b4e5853817cd305252e2a`.
The ELF hashes and configuration readback are in the manifest. The nested
Live image also reaches `MIND>` in the local QEMU startup check. Native wm
is PID 42; the aquarium grid is 240 × 67 at 1920 × 1080, raster 960 × 540,
target 20 FPS, seed 2026, Showcase, initially intelligence off.

The maintainer confirms that the transitions look normal on HDMI. Two
60-second windows give 1180/1184 frames, mean draw 28 ms, maxima 72/88 ms,
10–13 fish, 318 KiB scene memory and zero simulation milliseconds dropped.
Later samples remain at 1116–1202 frames per 60 seconds while traversing
anemone, travel, fish-eye and return phases. The user separately reports
unnatural light with the third-person moving camera and requests independent
water/sand colour switches; these are [requested from APP](../../issues/requests-APP.md#aquarium-watersand-switches-and-travelling-camera-light-correction-mob-2026-12-11).
Good transitions do not imply acceptance of that lighting.

The memory allowance permits `kbench workers --quick`: two measurements,
zero failed; worker-start median 2.37 ms and call/reply median 24.9 us.
This benchmark has one worker at a time. `memtest alloc 128` holds 128 MiB
with intact contents, refuses an allocation beyond its quota, then frees it.
It does not establish eight simultaneous workers or sustained load.

Enabling CPU intelligence through Settings records steering-v1, at most
four decisions per fish per second, 16 decisions per step and 2000 us.
The following log reports 437 decisions, none put off or waiting, 174 us
mean decision-step time and 351 us maximum. Its surrounding 60-second frame
sample includes the switch from off to on, so it is **not** a paired 60-second
CPU-on/off performance comparison. Scene memory grows from 318 to 340 KiB.
Choosing NPU explicitly refuses: no NPU backend on MIND yet; the fish use
their rules. No native accelerator execution or CPU fallback is claimed.

The cable's normal reboot returned to Ubuntu boot ID
`07c30550-dbf2-4181-9a0e-9cde6c8606aa`, SD root unchanged, trial disarmed,
GPT unchanged. The [SD handoff](orangepi4pro-a733-mmc.md#observed-firmware-handoff--2026-12-11)
was read from the EFI log. Receipts, manifest and checksums are retained in
`D:/OrangePi4/mind-port-20261209/native-usb-20261211/trial-5/`.

### Seven workers, fault containment and USB under load — 2026-12-11

Trial 6 reuses runtime `3d1b323c4c07` and the preceding ELF hashes, with
`memtest 160` added to memory.conf. The checked package has ISO SHA-256
`e1bdbb2d13e75b3c0dba22dc39b0a4a64d0bef1b2c715094a9d0a7f98f5556e8`
and memory.conf SHA-256
`c9f55453102c19b54efda44fb57eed332cd3b4021fe2bfb0e4c646addbd5dc43`.
It was written/read back on the same MIND p3; GPT was unchanged.

`memtest workers 7` starts seven workers and all count 200,000 increments
on their shared page, each ending Code(0), operation 12223. The three-worker
fault variant ends one with Fault(36); the other two count 200,000 and end
Code(0), operation 12224. This is a deliberate access fault, not a board crash.

The shell then starts `run memtest workers 7 hold &`. Parent PID 47 is on
CPU 0, workers 48–54 on CPUs 1–7 respectively. Under this roughly one-minute
load, all CPUs report online with advancing busy/timer/IRQ counters. The
parent sleeps; this is seven busy workers and their parent across eight
CPUs, not eight simultaneously busy compute loops or a sustained soak.

While those workers run, replacing usb_host returns in 2.29 s (operation
12229); PID 5 becomes 57. The next process snapshot still contains all the
workers and original shell PID 32. Driver logs show CH340 1a86:7523 and
Logitech 046d:c534 behind the Terminus hub re-enumerated, with both HID
endpoints polled. This is controller/service recovery under load; physical
typing after this particular replacement was not asked of the maintainer.

`kill 47` succeeds. The next snapshot has neither parent 47 nor any worker
48–54 (42 tasks before, 34 after); shell, link and the replacement usb_host
remain available. Native receipts 12223–12235 and the image manifest are in
`D:/OrangePi4/mind-port-20261209/native-usb-20261211/trial-6/`. The ordinary
reboot returned to Ubuntu boot ID `034e04ab-563c-49d7-a83c-30083a3bb2d6`.
The trial is disarmed, GPT and the checked SD sectors match trial 5, and
the Ubuntu aquarium and viewing services were restarted for the maintainer.

## Native checkpoint — 2026-12-12: display, read-only SD and Ethernet

The maintainer confirms 3440x1440 HDMI output is clear, fills the monitor and
is not stretched (205-DRV-0142, firmware bec87b908). Native mode changes and
hotplug remain open. The native read-check build reads six SD sectors twice
and matches the earlier Linux hashes (205-MOB-0025); no write or flush claim.

Driver 92ac1eed6 initializes the YT8531 external 125 MHz clock missing from
the first MIND attempt. Native DHCP, DNS, 600/600 inbound 1472-byte echoes,
10/10 outbound 1400-byte echoes and a verified TLS 1.3 HTTP 200 response from
the owner's Effector server passed. 205-DRV-0140 records exact hashes and
receipts. Driver replacement stops DMA and restores the shared ring and link.
This supersedes earlier absent-network checkpoints, without establishing
long-term reliability, physical reconnection, Wi-Fi or network-agent updates.

The Live volume is read-only in RAM. The original image lacked writable
private Effector state. The joint trial below uses private RAM directories.
Native PCIe/NVMe and permanent slot updates remain separate milestones.

### Ethernet under load on the earlier cable-only image — 2026-12-12

The SD boot chain starts the one-shot NVMe Live image. Use the 3440x1440
firmware mode, the CH340 on the DWC3/xHCI port, and the Logitech receiver
through the EHCI1 hub. The trusted cable is still needed to set UTC and
control the session. The cable-only image omits the network agent because
its private state and audit paths failed on the read-only Live volume.
Ubuntu remains the default at the next normal boot.

On fc21ab225 the driver negotiated gigabit at 6.622 s and DHCP completed
at 16.680 s. Wait for the lease before testing IP. Two normal 16 MiB runs
gave 14065–14126 KiB/s received and 2756–2757 KiB/s sent. Heavy uploads
still delay echoes up to 1664 ms. See [the measurements](../../issues/205-DRV-0140-the-a733s-gmac-for-native-effector.md#loaded-transfers-and-receive-pressure)
and [the NET comparison](../../issues-done/205-NET-0120-a733-loaded-latency-and-netbench-accounting.done).
Physical Ethernet reconnection and serial through the EHCI hub are open.

### Joint Live agent trial, 2026-12-12

[Trial 8](../../issues/205-MOB-0023-a733-boot-and-device-baseline.md#native-live-agent-on-the-a733)
at efc9e9103 boots once via SD and NVMe. Ubuntu stays the default.
After UTC was set over the xHCI cable, native Ethernet acquired DHCP
and the agent established pinned TLS. The server saw repeated heartbeats
during [bidirectional traffic](../../issues/205-DRV-0140-the-a733s-gmac-for-native-effector.md#live-agent-under-load).
The agent was awaiting activation with remote jobs disabled. It keeps
its identity and audit only in RAM. A restart of the GMAC service retained
gigabit and reattached the ring. Cold start, cable removal, unattended UTC,
native NVMe access and persistent updates remain separate tests.

### Aquarium palette references — 2026-12-12

The maintainer compared the MacBook Pro running `71de696925e6` (2880×1800)
with this board running `efc9e9103398` (3440×1440). Their names for the two
looks are **bright** (MacBook Pro, the requested default) and **soft**
(Orange Pi). These are independent of the numerical brightness setting.
The MacBook screen capture shows the water at `#0B2135` outside the shafts
on row 11. We have the board's boot log and settings, without a matching
capture of its framebuffer. Neither panel's physical output was measured.

The following reference values come from a host replay of both revisions
on both grids. Use Showcase, seed 2026, density 3, speed 5, brightness 90,
water and sand enabled and intelligence off. Sample 60 frames at steps
0, 10, …, 590 (50 ms steps). On each frame sort the background cells of
row `floor(rows / 5)` by `21R + 72G + 7B` and take zero-based index
`floor(95 × cols / 100)`. Average those RGB samples per channel and round
to the nearest integer. This measures the light in the upper water.

| Reference build | 180×56 | 430×90 |
| --- | --- | --- |
| MacBook Pro `71de696925e6` | `#0C263F` | `#0C253E` |
| Orange Pi `efc9e9103398` | `#173B5B` | `#153857` |

At the same grid dimensions both builds have the same unlit water and
sand gradient. Near four fifths of the way down the screen, the background
before the light pass averages `#1F1D19` at 180×56 and `#1A1A19` at 430×90.
The viewing angle affects the apparent distance to the sand. Compare the
two palettes at a fixed camera pose and grid when checking a new build.

## Working with the board without a microSD (2026-12-16)

This is the procedure the A733 sessions used on 2026-12-16, under the maintainer's word to MOB of that day: «Батарейки нет. Камеру использовать можно, устройство твоё, работай с ним полностью». Trials 16 and 17, the shared window and the first native NVMe read followed it. The facts each run learned are in [hwdocs/a733-ths.md](../../hwdocs/a733-ths.md), [hwdocs/a733-pcie-nvme.md](../../hwdocs/a733-pcie-nvme.md), [hwdocs/a733-cpu-clocks.md](../../hwdocs/a733-cpu-clocks.md) and [hwdocs/hym8563.md](../../hwdocs/hym8563.md); these four come with the branch `claude/205-PRT-0023-a733-nvme-stop`.

### The boot chain since 2026-12-14

- **SPI U-Boot reads NVMe p1.** It starts Ubuntu from p2 unless `UOVNEXT.BIN` at the root of p1 begins with the bytes `MIND` (512 bytes long).
  - In that case U-Boot zeroes the file, reads it back, and starts `boot/mind.img` (the EDK2 uImage) with `boot/mind.dtb`.
  - The launcher `EFI/BOOT/BOOTAA64.EFI` then starts MIND from p3.
- **The HDMI menu.** Key 2 in the initramfs menu arms the same flag; with no key, the menu chooses Ubuntu after 7 s.
- **A one-shot from running Ubuntu** writes the marker the way the menu's script does:
  1. check that `TRIAL.MODE` is `mind`, that the files exist and that `UOVNEXT.BIN` is 512 zero bytes;
  2. write `MIND` and 508 zero bytes with `conv=notrunc`, `sync`, and compare;
  3. `systemctl reboot`.
- The microSD is out of the board. Ubuntu on p2 runs the recorder demo.

### A trial, step by step

1. **Take the lock:** `~/.local/share/mind-bench/board-a733.lock` (flock). One agent at a time; release it as soon as the original image is back.
2. **Set the clock first.** Check that chrony has synchronised Ubuntu's clock, then `hwclock -w --utc -f /dev/rtc0` and read it back. The board has no RTC cell. Without valid time, MIND's TLS fails and its Effector agent never connects, as in trial 16. Package the image with `--time-server` too.
3. **Back up and record:**
   - back up the region of p3 the new image will cover, **at the new image's full size**. On 2026-12-16 a 112 MiB image overwrote 2 MiB that had not been saved; the original image ends at 109 MiB;
   - record `sfdisk -d` and the hashes of the EFI partition's files.
4. **Stage:** write the image to p3 only, read it back at its full size, and compare the partition table.
5. **Arm, then reboot.** The MIND agent (`mind_977ec0c936dff058`, the board's owner ID added to the private copy only) came online about 42 s after the reboot.
6. **Collect** the ring log with Effector's `collect_logs name=ring`.
7. **Return.** Without the cable (it has been off this board since 2026-12-30): the MIND agent's `exec` of `reboot`, or a `reboot` at the end of the image's `autorun.msh`. With the effector485 cable on COM17:
   - The Effector server refuses `reboot` and `system_restart` as operation kinds for this agent.
   - First `hello` and `log`, to confirm that the A733 is on the bus; then `reboot`. Ubuntu was back 40–50 s later.
   - The cable's `get` fetches files the boot left in `ram:link/` (the camera's still and clip in the window).
8. **Restore and verify.** Write the original image back (manifest `8d633f634`, SHA-256 `d2d58401…` for 114294784 bytes, then its saved tail) and read it back. Compare:
   - the partition table;
   - the EFI files;
   - `UOVNEXT.BIN`, which must be 512 zero bytes;
   - unorangevideo, ConfigAgent, ascii-clownfish and ascii-aquarium-telnet, which must all be active.

   Then release the lock.

### When the cable is silent (the NPU's twelfth boot, 2026-12-16)

**What was seen.**
- At 17:04:40 UTC an armed one-shot was started with `systemctl reboot`.
- After that, the Ubuntu agent's last state on the Effector server was `shutting_down` (17:04:45).
- The board's address answered ping (TTL 64), and every TCP port was refused (22, 23, 46171).
- COM17 received nothing. The daemon's received-byte count rose by 1 between 17:02 and 18:15, through an Ubuntu cold start and two MIND boots, while its sent count kept rising.
- systemd's forced reboot did not come within 35 minutes.

**What it was.** The board had not hung in Ubuntu's shutdown.
- MIND booted at about 17:05, and its own network answered the ping and refused the ports.
- Its agent `mind_977ec0c936dff058` was online until 18:04:07.
- The maintainer's power cycle at about 18:04 lost that boot's ring log. Ubuntu was back at 18:04:58.
- After the cold start, Ubuntu's clock came up 3593 s behind and chrony stepped it at 18:04:50. `hwclock` read correct after the restore (18:15:24.81 against 18:15:24.49).

**What to do when COM17 is silent:**
1. Look at the MIND agent on the Effector server before reading anything into the Ubuntu agent's last state. The Ubuntu agent's state is not updated once that agent stops.
2. Take MIND's ring log with `collect_logs name=ring`. The re-run did so at 18:11:32, 29 s after the agent came online.
3. Return the board with the MIND agent's `exec` of `reboot` (run as `service`). The re-run's agent went down at 18:13:36, and Ubuntu was back at 18:15:10. The operation itself is not acknowledged.
4. Ask for the maintainer's hands only when neither agent answers. A `systemctl reboot` from Ubuntu can still hang, and then hands are the last resort.
5. Note the cable's state for the maintainer. The daemon's endpoint (`127.0.0.1:8485`) shows `online` and the byte counts.

### `--trial` and the timed returns, as seen on the board

- An image packaged with `--trial` boots slot A on trial with one try. The kernel restarts the board if init has not confirmed it within 120 s.
- init confirms at READY and then waits for the Effector agent. It restarts the board when no heartbeat is accepted within 600 s, plus 30 s.
- **The Live agent works on a trial boot** since [205-EFF-0043](../../issues/205-EFF-0043-a-live-boot-on-trial-keeps-the-owners-identity-in-ram.md): it keeps the owner's identity in `ram:system/effector`, and the server's acceptance of its heartbeat confirms the trial, 3 to 4 s after READY in the round of 2026-12-30. Before that change it refused (`TRIAL IDENTITY REFUSED: NO KEPT AGENT ID`), and init returned the board about 10.5 min after READY (2026-12-16 10:37).
- So a `--trial` image is the safe form for every run: a boot that does not reach the server is back in Ubuntu by itself. A confirmed one stays until its script or the agent's `exec reboot` ends it.

### What the runs of 2026-12-16 showed

- **Trial 17** (22fefb477): `sunxi_ths` wrote the calibration words Linux writes on this chip and read five sensors for six minutes. The firmware leaves both CPU clusters at 1014 MHz.
- **The window** (d21bbb077):
  - The NPU's identity matched VIP9000NANODI PID 0x1000003B.
  - The HDMI capture stick 534D:2109 streamed with no error, but its picture was black.
  - The AIC8800's SDC1 refused the driver (`SDC1 NOT IDLE OR NOT V5P3X`).
- **The NVMe run** (e4b9c8fa0):
  - MIND's loader stopped the SSD (26 ms shutdown, 8 ms disable).
  - The kernel granted the idle controller and took 72800 KiB of the firmware's memory back.
  - `nvme` read sectors 0–2047 read-only, equal to Linux's. No write was sent.

### The round of 2026-12-30: `main` on the board

Twelve Live boots, each a one-shot from Ubuntu, on trial (`--trial`, slot A, one try), with four time servers and the Live policy. Eleven left a log; W's boot ended before its log was read, so it is evidence of nothing, and W2 is the same build with a pause at the end. No cable: the logs are MIND's ring through Effector's `collect_logs`. They hold the site's network names, so they stay private on LEG9 (`~/.local/share/mind-bench/a733-round1230/`). The firmware is the board's own chain above. Everything here is evidence for this board and these builds only (MC-12.1).

| Image | Bench tree | What it adds to `main` 87ea347ca | Went (UTC) | Ring's SHA-256 |
|---|---|---|---|---|
| M | `b8db2e7d1` | 100005-DRV-0162, 205-DRV-0163 | 09:57 | `230dedbc994883842d8d0bf3266b7e232246bb09a78773f776657c4c0d9a4418` |
| S | `28f6e304e` | M, `init`'s part of 205-KRN-0449; bench only: a run mark put by the loader, one foreign address asked by `rtc` | 10:26 | `b9c2090ed5e3db3ac95732f1cd1b171460ef309592fdc3cd202debf5f1c6ec28` |
| T | `28f6e304e` | S's build; bench only: R_TWI2 marked `fail` in the loader's copy of the tree; `default card 2` in `netpolicy.txt` | 10:55 | `3884633715c8eb20ae445c40c6d18fc1cba4358e7fa6287f4e8f8c74eb6706c6` |
| U | `98337e3b2` | the NPU's service from `main`; bench only: its whole check at each start | 11:22 | `fd94ac5c94f9471941b917b62a052330fc8e67da965a1bc06cf79c17768bf1f2` |
| V | `c02abeaa9` | U, 178-KRN-0341's restart; `video_gw` of 205-DRV-0166, `audio_gw` of 205-DRV-0164 | 12:30 | `bb8bd33a142745feec4ba3a0ef24682511d994d8ca5d8d977d2c22e07cb3e5b0` |
| W2 | V's tree | `usb_host` of 205-DRV-0167 at 80340c8bb | 13:14 | `cb7c9b6802bdf50aceffb933ff40cb6813f17ed48af6445b075a7a15b209c9dc` |
| X | `c8a2f6f53` | W2, 205-DRV-0168's first form | 13:37 | `ece24e481b2c07e46846d0bd4f65d1c40c81a4a4bf8373acd39e6b54326d9eb7` |
| Y | `55e9ad0c2` | 205-DRV-0167 and 0168 at 8ff933956; bench only: the speed of loads from DMA memory | 13:47 | `dd66dfec14d08db30ff39f965400fe16bb7d85c8c871bb47a665527316f859c3` |
| Z | `60e6e1046` | 205-DRV-0167 and 0168 as requested for landing, 205-DRV-0169 at e838dbe21 | 14:02 | `733b77ffe6be159de1b9f2ef598edfb0996792b2ae1d8ddfda845def9b41c596` |
| AA | `034176655` | Z, 205-KRN-0345's kernel behind a watchdog armed before the switch | 14:16 | `3be52fbd2aeb9a8f82d7b2e1ab267f7c42bf9d1c578efd903181b5ef89333a75` |
| AB | `9a8627fdd` | AA, 205-DRV-0170 at 70394c8f2; bench only: `init` starts `audio_gw` where there is no codec | 14:38 | `6a3b3d9a0a3ec0e930ed4f0977db75ecd4d41f3fb86c5adeb620dccc06493aa5` |
| AC | `fc7b06fc9` | AB, 178-DRV-0154's page tables for the NPU | 15:10 | `7eead57d333f4451483059cc6d8dc7f6877440b358be89901aca5999e63f4d7e` |
| AD | `58dd9aabb` | AC, the tables on multiples of 16 KiB, 178-DRV-0155's layers of 64 × 64; bench only: `init`'s pool for them, 0x10d000 bytes | 15:52 | `3ba9371093819e79183dc9c0898351688d5ce79cc00d45cfff14db3fdcc6ecf8` |
| AE | `51885ad47` | AD, 000-KRN-0469's `memcpy`; bench only: its speed out of the NPU's pool | 16:02 | `22f5dbcc4797eed333b8e9be2f534423ef133f36813420ccdd11e623025cc5d1` |
| AF | `0768fdfd9` | AE without its measuring, `npu.wit` 2.0 (178-DRV-0172) and `init`'s client for `nnd` (178-KRN-0470); the test program `npu_stub` as `nnd.elf` | 16:33 | `768438597f8dea94174914a071e2c0fd300036bfa2236a533d3bf277b673a063` |
| AG | `4037abef6` | AF, two faults of the test program mended | 16:41 | `f3b7a64bb7d41de013188d5dab0da5541efe83044a666cf7024ad6ad57b9da82` |
| AH | `6337a09f6` | AG, the NPU's output read by wide loads (178-DRV-0173) | 16:50 | `b6605f3f74e67987361f2161907781202b4fbe3aa88db3562106876f2683732a` |
| AP | `bffca84e8` | 835afdd57 (AO's tree); 205-DRV-0186's `sunxi_ve` and `video_gw`, 205-DRV-0169's `usb_host`; bench only: `init` starts `sunxi_ve` in the NPU's place, `video_gw` compares with the software | 2026-12-31 07:02 | `c789ceba104a61573042f187e5ba18ae8e2b4d4c1b74fe1a5ef029b488c3e745` |
| AR | `15872810e` | 205-DRV-0186's branch with 205-KRN-0476's cached memory and 205-KRN-0477's start from `init`; bench only: every 15th picture in software too, the time of `DMA_SYNC` | 2026-12-31 11:48 | `6f48720ff5879b9ef597f4b12169b67e3d089a54adb23c0543e8572c226953c2` |
| AT | `bc6b6a6c2` | AR; bench only: `DMA_SYNC` over lines written by loads and stores, pictures started without the drop | 2026-12-31 11:56 | `c5a0d21c059eec128ef03fd432a54d0a2528c68f5f6f25c84bc6b230d828a402` |
| AS | `caf84991a` | AT; bench only: every 5th picture compared, no limit on the restarts of `sunxi_ve`, which a script kills three times a second | 2026-12-31 12:04 | `7635b379db1b5b298fe3d7b1df81e8b7cd0f99963dc46905caee13c0512d5565` |
| AU | `d5d34a406` | AS without the kills; bench only: camera 0 alone five times for a minute, every 2nd picture compared, the blocks of a picture that parts logged | 2026-12-31 12:23 | `ac010b1353f447e030d04d57e153a71779c832d6dd44c387f27219a9ca9d4d46` |
| AW | `121adf0a9` | AU's drivers with APP's shared camera (205-APP-0195, d9bb19db6f) merged; bench only: a second `camera` takes a still and records beside a running recording, on cameras 1 and 2. AV before it was the same image; its files went to the read-only boot volume and it showed nothing | 2026-12-31 13:16 | `d63bfec0f806078d949283faae74362a5ae779aa5e3884fbaf58016e65b07ca7` |
| AX | `121adf0a9` | AW's build, another script: a recording of 8 s at 15 pictures a second alone (120 pictures), then beside `wm pixwin -c 1,` on the same camera (121) | 2026-12-31 13:21 | `0687c1e5f7f801ec714f6b510a6a7008100988bf4052eeb145910361f977bf1f` |

**What was seen:**
- **The trial and its return.** Each trial was confirmed by the server's acceptance of the agent: 3 s after READY on M and S, 17 s on T, whose clock had first to come from NTP before TLS could start. And each script's own `reboot` brought Ubuntu back. After each boot p3, its tail, the partition table and the EFI files were as recorded.
- **The start marks (M).** `EVERY START OF THE SAFE START'S LIST SETTLED` at 37 s, `A MINUTE PAST READY: THE RUN'S MARK CLEARED` at 67.5 s.
- **A safe start (S).** The mark of two runs cut short left out `aic8800` and `display`; `aic8800` was started again by itself 120 s past READY. The firmware's variables do not survive a reset here, so the loader wrote the mark's bytes: what is shown is `init`'s answer to the mark, not that two real power cuts leave one.
- **The clock chip (M, S; its bus refused on T).** [205-KRN-0360](../../issues-done/205-KRN-0360-a733s-r-twi2-in-init.done) and [205-DRV-0143](../../issues/205-DRV-0143-the-a733s-hym8563-rtc-over-i2c.md).
- **The SSD (M, S).** Read-only, sectors 0 to 2047 equal to Ubuntu's own read ([205-KRN-0375](../../issues/205-KRN-0375-the-a733s-pcie-configuration-reads.md)).
  - With today's `init` a restart of `nvme` loses it: `QUIESCE FAILED … DMA RETAINED, NO RESTART` (M).
  - With 205-KRN-0449's part, two restarts and a `kill` each brought it back within 0.12 s with the same hashes (S).
- **Wi-Fi at 5 GHz (M).** The access point on channel 52 was heard in every other scan. The third join held 28 s, then the access point deauthenticated the board (reason 1). It was in no scan after 164 s, nor in Ubuntu's three scans on this board at 10:51 UTC, while other 5 GHz networks were. So its going was the access point's, and says nothing of the driver. Channel 52 is a radar channel: the driver only listens there.
- **Wi-Fi at 2.4 GHz (S, T).** Joined on the first try both times, a gateway about 5 s after the join began. On S three group rekeys, 300 s apart, were answered and the new key installed.
  - On T all the pings went over Wi-Fi: 205 of 205 answered, one every 5 s from 65 s to 1101 s of uptime, while card 2's sent count grew by one or a little more for each. The rekeys at 247.6, 547.6 and 847.6 s were each answered and the new key installed. No `LINK DOWN`; `wlan` took 224 to 301 frames a full minute and dropped none.
  - The five pings right after the join took 13.6 to 114 ms.
- **A trap.** With two cards on one network, MIND's stack sends through the wired one unless `netpolicy.txt` says `default card 2`. So the pings of M and S say nothing of Wi-Fi's data path; T was made for that.
- **The NPU's service restarted (U, V).** On U every restart was refused (`A733 NPU NOT STOPPED: Io(Rights)`), as `init` no longer held the right to stop the NPU's clock. With 178-KRN-0341's change (V) two restarts and a `kill`, one of each in the middle of a check, were followed by the whole check passing: the first job, 13 shapes of 13, the timeout's reset and a job after it.
- **Four cameras (Y, Z).** Each at 640x480 YUY2, counts alone, no picture kept. 205-DRV-0167, 0168 and 0169 have the full tables.

  | Camera | Controller | Alone: good / broken | All four at once: good / broken |
  |---|---|---|---|
  | 26E0:6203, isochronous | DWC3's xHCI | 193 / 0 in 8 s (Y) | 192 / 1 in 20 s, asked 10 a second |
  | 0471:A6CD (IR), bulk | EHCI 0 | 290 / 0 in 10 s (Z) | 577 / 1 in 20 s |
  | 534D:2109, isochronous | EHCI 1, behind the hub | 139 / 0 in 14 s (Y), one program following | 199 / 1 in 20 s, asked 10 a second |
  | 0471:A6CA (V), bulk | EHCI 1, behind the hub | 98 / 0 in 6 s (Z) | 165 / 0 in 10 s |

  - Before those changes 26E0:6203 gave no frame at 640x480 (V), and the two bulk cameras' frames were nearly all broken (W2, X).
  - A second program followed the first one's stream on 26E0:6203 and on the capture stick (Y, 205-DRV-0166).
  - **At 1280x720 in Motion JPEG, with every picture decoded (AY, AZ, BA of 2026-12-31):** 26E0:6203 lost up to all of its pictures while the services computed, as its ring of 4 ms ran dry behind another service's time slice. With 16 ms it gave 4214 whole pictures and no broken one in four phases ([000-DRV-0190](../../issues/000-DRV-0190-an-isochronous-ring-outlasts-a-time-slice.md) has the table).
- **The capture stick's sound (V, AB).** The board's only USB microphone is the capture stick's, on EHCI 1. On V a video with sound (`camera -t 10 -a`) ended at once with 0 frames: `usb_host` kept one isochronous stream a controller, and `audio_gw` is not started on a board without a codec.
  - With 205-DRV-0170 (AB) the sound ran at 48000 frames a second with no error and nothing dropped: alone, beside the stick's own video whichever started first, and beside the camera V's stream too (10003 to 10005 packets in 10 s).
  - The board's HDMI carried no sound, so what was captured is silence: the stream is shown, not what it holds. The descriptor's format is wrong; what the stick sends goes into `hwdocs/ms2109-hdmi-capture.md` with that change.
- **The NPU behind page tables of the service's own (AC, AD, AE).** At each of nine starts of the service the whole check passed with them on. Three jobs aimed past the pages the NPU is given were each stopped by its MMU, with nothing written: an output in the tables, an output over a page it may only read, an input in the tables.
- **Layers of 64 × 64 on the NPU (AD, AE).** Seven jobs, each output equal to the CPU's integer simulation at all five starts, nothing written past them. The fastest of five runs of each, from the submit to the event:

  | Job (uint8, 64 × 64 points) | Time, µs | Multiplications |
  |---|---|---|
  | 3×3 "same", 32 to 64 channels, ReLU | 480 | 75.5 M (157 a nanosecond) |
  | 5×5 "same", 16 to 32 | 344 | 52.4 M |
  | 1×1, 64 to 64 | 290 | 16.8 M |
  | 3×3 at stride 2, 16 to 64 | 145 | 9.4 M |
  | 3×3 without padding, 3 to 64 | 271 | 6.6 M |
  | depthwise 3×3, 64 | 377 | 2.4 M |
  | depthwise 3×3, then 1×1, 64 to 64 | 647 | 19.1 M |

  The input was in the pool before the submit: the copies into the pool and out of it are not in these times.
- **Another program's jobs on the NPU (AF, AG, AH).** `init` gave `nnd`, or the test program in its place, the one client of `a733_npu`. Its weights, inputs and outputs went through memory it lent for each call.
  - AF: the calls answered `Peer` until the service ran, 0.8 s later, and memory lent to be written was refused, as the program had not given its copy the right to grant. Both were the test program's faults.
  - AG and AH: three jobs of one to four layers, 262144, 262144 and 1568 bytes of output, each equal to the CPU's simulation. All 12 checks of what the service must refuse passed, and a run nobody waited for held nothing up. After `svc restart a733_npu` the first job was exact again.
  - The 3×3 layer of 32 to 64 channels took 6.2 ms from the call to the answer on AG, 5.4 of them the copy of 256 KiB out of the pool. On AH that copy took 1.9 ms and the whole 2.9. The core itself takes 0.49.
- **Copies out of uncached memory (AE).** 64 KiB out of the pool from odd offsets take 1.32 to 1.83 ms with 000-KRN-0469's `memcpy`, 10.0 to 14.1 ms with the one before. From an aligned offset both take 1.3 to 1.8 ms.
- **The kernel's switch of the memory attributes (AA).** The firmware enters at EL1 with MAIR `0xffbb4400`, TCR `0x280803518`, SCTLR `0x30d0180d`. With translation off while MAIR and TCR change (205-KRN-0345) the board started as before: 45 tasks over 8 CPUs, whole frames from three cameras. One start.
- **A kernel whose start may hang needs a way back armed first.** The kernel arms the board's watchdog only after its own page tables. For AA the bench kernel armed it before them, after asking the firmware's tables for its page with `AT S1E1W`: a write to an unmapped address would have hung in the firmware's handler.
- **Temperatures.** 31 to 33 °C idle by the five sensors (M, S, T).
