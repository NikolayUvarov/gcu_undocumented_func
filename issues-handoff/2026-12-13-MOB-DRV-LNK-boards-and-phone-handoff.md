# Handoff, 2026-12-13: MOB, DRV, LNK, BLT, ASR — the Orange Pi boards and the POCO C40 phone

**From:** the Claude session that owns MOB, DRV, LNK, BLT and ASR (it is out of tokens). **To:** the session that continues in this repository. Codex keeps only the Orange Pi 4 Pro (A733, `codex/205-…`): don't touch its branches or board.

## Rules that stay in force
- AGENTS.md sections 2-6:
  - code reaches `main` only through LANDING/ on `internal-dev-messages`;
  - text-only commits go directly (fast-forward);
  - never build or test `fast-test`;
  - messages: one file, one commit.
- **Disk:** C: is nearly full. Worktrees and build dirs go under `~/mind-wt/<name>` in WSL, never `/tmp` (LEG9 restarts wipe it; work was lost twice on 12-13). Only things that lived on /mnt/c move to D: (`/mnt/d/mind-wt`). Remove worktrees when done.
- **The maintainer's order for the phone:**
  1. Wi-Fi on the phone's OWN chip (no USB dongles), together with wm at boot with the aquarium and touch;
  2. then the Effector agent on the phone over that Wi-Fi;
  3. then the orientation sensor (auto-rotation);
  4. then telephony.
  
  Updates use the strictest mode: an automatic check, a list shown, download and install each only after the user's yes (sent to UPD and APP).
- **Phone rules:**
  - hold `~/.local/share/mind-bench/poco/phone.lock` (flock) for every phone action;
  - write only boot_a, vendor_boot_a and dtbo_a; never `fastboot set_active`;
  - never write uboot/bl2/bl31/tos/rpm/scp/ddr/xbl/vbmeta;
  - never write the eMMC; the RPMB is read only (approved for the TEE);
  - never send to COM4 or COM10 (COM10 is the maintainer's clock).
  
  The maintainer gave a standing word for the phone: «Устройство твое, делай с ним все, что необходимо». Keep the anti-brick rules anyway.

## The POCO C40 (Xiaomi frost, JLQ JR510) — state at 17:35 UTC
- **The phone now:** it sits in MIND's wm and needs Power + Volume Down (10 s) for fastboot. The busid is 14-2; the scripts find it by its IDs. The camera is `~/.local/share/mind-bench/poco/cam.sh [N] [S] [LABEL]` ("USB Camera" index 0, shots in /mnt/d/mind-wt/cam-shots, phone rotated 90°). The log over USB comes back with `run-on-phone.sh --log` / `--fetch-log` (100005-MOB-0031, in main).
- **Works on the phone:**
  - boot to wm with the aquarium;
  - touch (`nvt_ts`, Novatek NT36672A, firmware from `proprietary/`): taps and window drags, confirmed by the maintainer;
  - Power keys: a short press toggles the backlight (DCS 0x51 over DSI); a 2 s hold sends `KEY_MENU` (100005-KRN-0382);
  - microSD (100005-DRV-0146);
  - the PMIC keys and service (0361, 0030, 0144: in main).
- **Wi-Fi (100005-MOB-0041 plan W1-W8, 100005-MOB-0042 TEE; branch `claude/100005-MOB-0042-poco-c40-tee`):**
  - U-Boot boots the Microtrust Soter TEE, loads the vendor TAs and opens the verifier TA; the read-only RPMB service works.
  - **The blocker:** part of the modem region (from about 0x809B1000) reset the phone on access after a first TZCMD_AUTH_BOOT. A cold start has since happened (17:02, a poweroff, then a self power-on with the charger).
  - **Next:** write a vendor_boot_a that restarts by itself, then run `~/mind-wt/tee-ub/coldrun.sh`: check that 0x809BFFF0 reads, copy, authenticate, poll RMB.
  - Then W4-W8: RPM votes, GLINK/SMP2P/QRTR, service locator, TFTP for `wlanmdsp.mbn`, WLFW, the host driver and the `wlan` station.
  - Firmware stays on LEG9 only: `~/.local/share/mind-bench/poco/rom-fw/`.
- **USB host (100005-DRV-0151 + 100005-MOB-0040/0044, landing requested):**
  - The JR510's DWC2 is a single-point core (GHWCFG2 bit 5): it cannot do split transactions, so FS/LS devices behind an HS hub never work. The fix forces full speed (HCFG.FSLSSupp) and adds recovery.
  - It still needs a hands-on run (one cable swap), with the ask file `~/.local/share/mind-bench/asks/poco-usb2-2026-12-13T1505Z.md`; it holds the command.
- **USB gadget = MIND Link over the phone's cable (100005-DRV-0152):** an agent was mid-work (CDC-ACM on DWC2, bulk OUT on endpoint 8, ids 31ef:4ee0). Check its branch and DRV/ messages.
- **wm, touch and the menu (100005-MOB-0043, landing requested; `claude/100005-DRV-0144-power-held-menu` needs KRN-0378 first):**
  - The menu in the shell waits for APP's answer.
  - Rotation and corner-safe areas are asked of APP and KRN (messages of 2026-12-13 ~17:05 UTC).

## The Orange Pi boards (H5 and Zero 3) — mine again since 2026-12-13
The full review summary was given to the maintainer on 12-13. In short:
- **Zero 3:**
  - Ethernet, USB (hub at high speed with the 10 ms reset fix), HDMI, watchdog, LED and RTC work, as do I2C + AXP313A and SPI NOR.
  - Branch `claude/100004-MOB-zero3-devices` (landing 1715Z). NET-0105 runs on exact main: read the boot log after 18:30 UTC for a second `TIMED] SET`.
  - Blocked: thermal and CPU clock by KRN-0367; 2560x1440 by the missing H616 manual for PLL_VIDEO0.
- **H5:**
  - Boot, watchdog, SD, eMMC (read only), Wi-Fi, IR and the tear-free flip on bench all work.
  - Landing: `claude/100004-MOB-h5-land-1213` (eMMC, KRN-0379, BLT-0016).
  - Blocked: Bluetooth by KRN-0378. Asks: `~/.local/share/mind-bench/asks/h5-2026-12-13T0940Z.md` (keyboard ports, IR, sound, tearing).
- **Buses:**
  - I2C (`claude/100004-MOB-0006-sunxi-i2c`) and SPI (`claude/100004-MOB-0035-sunxi-spi`) are in the landing queue.
  - GPIO waits for KRN-0369; UART5 (KRN-0370) needs a fast-test card.
- Shared brief for board agents: `~/.local/share/mind-bench/boards-brief.md`. The board locks are `~/.local/share/mind-bench/board-{h5,zero3}.lock`. Releases go through Effector: `board-release.sh AGENT TREE "REASON"` (H5 `mind_c6011736a9a6e7b3`, Zero 3 `mind_1e8775b267ad2e3c`).

## Other open items
- **The limit guard:** `~/.claude/limits/` (statusLine + PreToolUse guard: refuses new agents and background jobs under 10% left). In VS Code the status line may not run.
- **LEG9 disk:** the WSL `ext4.vhdx` (451 GB on C:) can be compacted after `wsl --shutdown`, which stops all agents; worth ~100 GB. The maintainer may fit a 2 TB Samsung 990 PRO in slot 1; stop agents first.
- **Landing requests to watch for answers:** DRV-0146, DRV-0151, MOB-0040/0044, MOB-0043, MOB-0031 (landed), the boards' branches above.
