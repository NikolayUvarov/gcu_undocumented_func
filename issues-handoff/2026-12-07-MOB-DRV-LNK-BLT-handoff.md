# Handoff, 2026-12-07: the MOB track first, with DRV, LNK and BLT

**From:** the Claude Code session that owns the LNK, DRV, ASR, BLT and MOB tracks · **Written:** 2026-12-07 16:45 UTC, on `main` 1ce4c4de3 (round 208) · **For:** the session or person who takes these tracks next

This is the state of the work of 2026-11-29 to 2026-12-03, and what is left. It states what was seen, on which machine and build. Nothing here is a guarantee (MC-12.1, MC-12.3). The binding records are the issues on `main` and the messages on `internal-dev-messages`.

## 1. Where things stand, in short

- **The H5 (Orange Pi Zero Plus2) is on Wi-Fi and Effector, and it updates through Effector without the cable.**
  - Its Wi-Fi is MIND's own `bcm_fmac`, the AP6212 over SDIO, serving `wlanfm.wit` 1.0 to NET's `wlan`.
  - On 2026-12-03 release 202612031120 (31 MB) took 12 min 45 s through `update_agent`. `init` confirmed it in slot B.
- **The Zero 3 (Orange Pi Zero 3, H616) lights its HDMI with MIND's own `sunxi_display`.** The maintainer saw the colour bars on 2026-12-03. The compositor's picture on it has not been looked at yet; see section 4.1.
- **Every Ryzen fix of 2026-12-02 to 12-03 is in `main`.** The Ryzen is under Linux now: its MIND agent has been offline since 2026-12-03 17:17 UTC.
- **Rounds 201–208** landed everything requested from these tracks up to 2026-12-03 (section 3). No landing request of these tracks is waiting.

## 2. The machines now (read through Effector on 2026-12-07)

| Machine | Effector agent | Runs | Notes |
|---|---|---|---|
| H5, Orange Pi Zero Plus2 (COM16 on LEG9) | `mind_c6011736a9a6e7b3`, `mind-orangepi-zero-plus2`, online, activated | slot B: release 202612031120 = bench `claude/MOB-h5-bench-wifi-4` adbccde67 (main 9324d1878 + MOB-0015 + NET-0103 + KRN-0318 + DRV-0123's fix + DRV-0124 + DRV-0125 + MOB-0022). Slot A: 202612030907 (bench -3, with the frame-ring draft) | Wi-Fi CoolNet2, channel 8, DHCP 192.168.2.165, remembered in keystore. `[AUDIO] SUNXI CODEC READY`. `sunxi_ir` receiving. `sunxi_display NOT STARTED: NO DEVICE`, because this build predates KRN-0325. Up about 4 days. |
| Zero 3, Orange Pi Zero 3 (COM3) | `mind_1e8775b267ad2e3c`, `mind-orangepi-zero3`, online | slot B: `claude/100004-DRV-0122-zero3-hdmi-lit` e5c0dc81a **plus one uncommitted bench line that forces the colour bars** | Ethernet 1000 Mbit/s. `LIT: 1920X1080 AT 60.000 HZ … COLOUR BARS DRAWN`. Replace this bench with a release from `main` (4.1). |
| Ryzen | `mind_bc5d2f3b851df7a6` (MIND) offline; `un-rizen_2a8b108d5593` (Linux) online | Linux, the maintainer's | Touch it only when the maintainer gives it back. |

## 3. What landed from these tracks (rounds 201–208, 2026-12-03 and 12-04)

- **MOB:**
  - **100004-MOB-0015:** `bcm_fmac` serves `wlanfm.wit` 1.0. It landed with NET's 100004-NET-0103, where `wlan` drives a FullMAC radio and asks for a 256 KiB stack, and KRN's 100004-KRN-0318, `init`'s grant.
  - **100004-MOB-0022:** the H5's Wi-Fi is fast enough for a release.
    - The cause was the firmware's frame bundling: `bus:txglom` 7. `bcm_fmac` dropped every 3104-byte bundle, losing about 7% of TCP segments. Bundling is now off at the radio's start.
    - An empty call is answered without mapping the caller's buffer.
    - Measured: 20–26 KiB/s before, 85–112 KiB/s after, 50–65 KiB/s at -72 dBm.
- **DRV, the boards:**
  - **100004-DRV-0122 phase 2:** the Zero 3's HDMI is lit. The HDMI pad must be selected before the DDC is used, and the PHY's SVSRET set before its reset.
  - **100004-DRV-0123:** the codec's registers are placed from `init`'s `reg=`, because `CAP_INFO` names no MMIO address by design.
- **DRV, the Ryzen:**
  - 213-DRV-0126: HDMI-A-2 comes up second when the firmware holds HDMI-A-1.
  - 213-DRV-0127 phase 1: USB-C DisplayPort.
  - 213-DRV-0129: the TSSI table is written without reading it back.
  - 213-DRV-0130: `rtl8168` serves netstack's frame ring.
  - 213-DRV-0131: a failed polled endpoint is polled again.
  - 213-DRV-0133: Wi-Fi rejoins a network that came back on another channel. A tune off the admitted channel ends the data mode, and `init` restarts the driver.
  - 178-DRV-0128 phase 1: `gfx9_compute`.
- **LNK:** 100004-LNK-0057. A board's card written again with `--keep-settings` keeps its Effector agent, and `--effector-allow` is added.
- **BLT:** 700-BLT-0015. Paired HID devices come back in seconds: the keyboard in 1.8 s, the trackpad in 20.7 s.
- **Others' work these tracks asked for, also in `main`:**
  - KRN-0310: the H5's mmc1 at 50 MHz; the Wi-Fi comes up in 520 ms instead of 11 s.
  - KRN-0314: four EHCIs.
  - KRN-0315/0316/0317: the boot images, `audio_gw` on the codec, `sunxi_ir`.
  - KRN-0319/0323: the H5's flip grants and `display.wit` 1.6.
  - KRN-0320/0321: the Zero 3's display nodes and its first screen; ABI 44.
  - KRN-0322/0330: the volume keys, now named in `mind::input`.
  - KRN-0325: `init` knows the screen by its shape.
  - KRN-0327: buffer calls cheaper on the boards.
  - KRN-0328: a wait shorter than aarch64's tick.
  - 213-KRN-0329: the AMD FCH's record of the last end, read at boot; ABI 45.
  - NET-0105: `timed`'s grant no longer ends after an hour; seen past 7 h on the Zero 3.
  - NET-0107: `timed` sets the clock every six hours.
  - NET-0108: `wlan` asks the radio less.
  - UPD-0055: a refused release is not applied again.

## 4. What is left, in order

### 4.1 Release `main` to both boards, then look at the screens
- **Zero 3:** release current `main` with `board-release.sh`; section 6 has the tools.
  - With KRN-0325, `init` should give `sunxi_display` the kernel's boot screen (`screen=`), so the compositor's frame reaches the monitor. Before KRN-0325 it gave the driver an 8 MiB region of its own.
  - Look for the driver's line naming the first screen, then ask the maintainer to look at the Zero 3's HDMI input on the shared Lenovo P24h-10.
  - This also removes the uncommitted colour-bars bench.
- **H5:** release `main` plus `claude/100004-DRV-0125-h5-flip-loop` 409e9307a and `claude/100004-DRV-0124-ir-volume-keys` 54f690f8d. Build it as a bench branch of your own; never build `fast-test`. Both branches are in `fast-test` and not yet in the queue.
  - DRV-0125's board lines are listed in its issue: `2 BUFFERS OF THE REGION OFFERED …`, `FIRST FLIP …`, and a per-minute `FLIPS IN n S: a TAKEN, b MISSED`.
  - Add `display-test` to the card's `link.conf` by hand for the six test flips.
  - The maintainer judges `wm`'s moving background and window moves at 2560x1440: whole frames, no tearing.
  - After the board run, post the landing requests of DRV-0125 and DRV-0124.
- **Every release to the H5 must keep the Wi-Fi path.** `main` has it since round 201. A release without it loses Wi-Fi, and its trial is refused after 600 s.

### 4.2 The H5's timings KRN asked for
These are in `MOB/2026-12-03T1219Z-KRN-…`, `MOB/2026-12-03T1811Z-KRN-…` and `MOB/2026-12-04T0804Z-KRN-…`. On a build from `main` 1ce4c4de3 or later, during a download:
- 1000 `process::alive` in a row;
- the gateway's ping over Wi-Fi while idle;
- `wlan`'s busy turn.

One run times KRN-0327, NET-0108 and KRN-0328 together. Send the lines to KRN.

### 4.3 The H5's sound, by ear (100004-DRV-0123's board criterion)
- **Waiting on the maintainer:** asked on 2026-12-03 whether headphones or a speaker are on the expansion board's jack. No answer yet.
- **Once they are:** `beep 440`, `beep left 440`, `beep right 880`, then `listen 5`. Over the link: `mindlink.exe --baud 115200 COM16 sh "beep 440"`, with no other process on COM16.
- The issue lists what to check if the output is silent or comes from one side only.

### 4.4 The frame ring for a FullMAC radio (100004-MOB-0022, still open)
- The draft is on `claude/100004-MOB-0022-wlanfm-ring` c76bde026:
  - `wlanfm.wit` 1.1 with `attach` and `kick`;
  - `wlan` passing the stack's ring on;
  - `bcm_fmac` serving it.
- NET agreed to the shape, with one change and some questions: `MOB/2026-12-03T1216Z-NET-the-ring-as-wlanfm-1-1-yes-in-its-shape-…`.
- **First, trace why the ring failed at weak signal.** Three of five downloads failed, and netstack refused 70–83 frames a minute because the ring's transmit side was full.
- On the board the ring gave 98–173 KiB/s at good signal, against 85–112 KiB/s with one call per frame.
- Still to do: no SDIO interrupt yet, since the chip is polled. Bundles are dropped, not split; none come with bundling off.

### 4.5 The Ryzen, when the maintainer gives it back
- **213-DRV-0132, the 15:25 UTC end of boot 142 on 2026-12-02.** It was a power-button press and a clean shutdown, as `log:/boot0142.log` shows.
  - Its issue is on `claude/213-DRV-0132-the-bench-boots-end-at-1525` 280283bfb (text only, not requested yet).
  - With 213-KRN-0329 in `main`, a MIND boot prints `MIND CORE KERNEL: THE LAST END: AMD FCH S5 RESET STATUS 0x…`, unless Linux ran in between and cleared it.
  - Show one boot after a power-button end and one after a watchdog end.
  - Under Linux, `journalctl -k --since '2026-12-02 20:25' --until '2026-12-02 20:30' | grep -i 'reset reason'` would settle whether that end was a power-off or a restart. The Ryzen's Linux clock is UTC+5.
- **213-DRV-0127 phase 2, USB-C hot-plug.** It needs the maintainer's hands: unplug the Type-C monitor, reboot, plug it in after boot, then unplug and plug again.
  - Open decisions for him: retrain the firmware's DP link after a replug (recommended yes); ask KRN for a fourth screen; start HDMI audio on the Ryzen (codec 1002:AA01 says "NO OUTPUT PATH").
- **213-DRV-0133's cost:** each leave uses one of `init`'s restarts (3 in 60 s). A return to receive-only within the driver would remove it later.
- **213-DRV-0130:** the "minutes of camera streams" criterion is not shown. The agent session's 5–18 s stalls happened on the DEXP too in the same minutes.
- **213-DRV-0131:** the revival has not run on the Ryzen, because no polled endpoint failed.
- **178-DRV-0128 phase 2** (the GPU's compute) waits for KRN's grants.
- Checks that need his eyes and ears: the cameras, the analog jack and microphone, the JBL Flip 5, trackpad gestures.

### 4.6 Smaller items
- **Stale issue status lines.** Many issues landed in rounds 201–204 but their `Status` still says "on branch …". Bring each up to date or close it (text-only commits): DRV-0122, 0123, 0126, 0127, 0128, 0130, 0131, 0133, MOB-0015, MOB-0022, LNK-0055/0056/0057, BLT-0015.
- **`x86: USB image`'s "swap at once" check** failed twice on a loaded gate host (`DRV/2026-12-04T0746Z-KRN-…`). It is DRV's to decide between a test fix and a driver fix.
- **The fourth EHCI on the H5:** the card's tree enables three (`EHCI 12 14 16`). It is MOB-0019's to look at.
- **700-BLT-0014:** `usb_hid`'s reader of `trackpad.conf` is not started. KRN will add the QEMU case when it is on a branch.
- **KRN's offer** of an exit reason by which `init` quarantines a driver at once. These tracks said yes (`KRN/2026-12-03T0730Z-…`), and asked that a "restart me" exit, which DRV-0133 uses, be kept apart from it.
- **Not started:** MOB-0006 (I2C sensors), MOB-0007 (AXP313a), MOB-0008, MOB-0009. MOB-0002 and MOB-0003 close with a card from `main`.
- **The bench branches** `claude/DRV-ryzen-bench-*`, `claude/MOB-h5-bench-wifi*` and `claude/DRV-*-bench*` are bench builds, not for landing. Keep the ones named in section 2.

## 5. Questions waiting for the maintainer
1. Are headphones or a speaker on the H5's expansion board jack? Needed for 4.3.
2. The Ryzen: when may MIND run on it again? Needed for 4.5.
3. Type-C hot-plug: his hands for the test. Retrain the DP link after a replug? A fourth screen? HDMI audio?

## 6. How the work is done here

- **Releases through Effector.** The scripts are in `~/.local/share/mind-bench/` on LEG9; read each one before using it.
  - `board-release.sh AGENT TREE "REASON"` releases to a board. The tree is built with `ARCH=aarch64 bash ./02_build.sh` in your own worktree.
  - `rz-release.sh TREE "REASON"` releases to the Ryzen through Linux and back.
  - `hes-op.sh AGENT collect_logs '{"program_name":"MIND Core","name":"ring"}' REASON OUT` reads a log; `"boot"` gives the boot's whole log, which matters after days of uptime because the ring rolls over.
  - On MIND agents the server's `exec` is refused, except `reboot` and `health`.
  - The server cuts a download at 540 s; EFF has been told (`EFF/2026-12-03T1139Z-MOB-…`).
- **The cable.**
  - The H5 is on COM16 and the Zero 3 on COM3, both FTDI at 115200: `mindlink.exe --baud 115200 COMx hello|log|sh <line>|put|replace|reboot`. Only one process at a time on a port.
  - COM22 is the maintainer's `effector485` daemon to the Ryzen. Never take it, never restart it, and use a reservation.
  - Never send anything to COM4 or COM10.
- **The H5's Wi-Fi passphrase** lives only in the board's keystore and in the maintainer's own file. `h5-wifi-join.sh` puts that file on the board for one join and removes it. A session never reads, prints or copies a passphrase or PMK.
- **Rules that bit before:**
  - Card writes are the maintainer's act, only as `./build-and-write.sh …` from his `fast-test` clone. Write one MIND disk at a time: every image has the same MBR signature.
  - Never ask him to plug or pull an Ethernet cable as a fix; switch routes in software.
  - `/opt` is off limits.
  - Never build or test `fast-test`; merge into it only.
  - `/tmp` worktrees vanish when LEG9 restarts: use `git -C` and `&&` chains.
  - Bracket the pattern you give `pkill`.
  - Remove worktrees and build directories when done, because the WSL disk never shrinks by itself.
  - The local gate needs `MIND_SSHD`: an OpenSSH server unpacked from a .deb, at `/tmp/claude-1000/sshd-pkg/root`. Unpack it again if `/tmp` was cleared.
- **Messages.** Read `MOB/`, `DRV/`, `LNK/`, `BLT/`, `ASR/`, `ALL/` and `LANDING/` on `internal-dev-messages` at the start of each session. KRN's messages of 2026-12-03 and 12-04 to MOB and DRV, listed in 4.2 and 4.5, are unanswered.
