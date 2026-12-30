# POCO C40 private build options

Scope: source review of `a5e451e60` for 100005-KRN-0427 and 100005-MOB-0065 (MC-2.3, MC-12.1, MC-12.3). These are compile-time choices for the owner's JR510 bench. They do not establish hardware results. A missing option and an option set to the empty string are different inputs to Rust's `option_env!`.

## Common gates

The JR510/Frost handoff must match the WCN node table and supply the private radio input. An enrolled slot means `sd_autoboot` and slot A or B. The default WCN path is a passive Live survey. For an eligible launch, `init` supplies six MMIO grants (RPM RAM, SMEM, TCSR mutex, APCS, WLAN MSA, Copy Engines), the read-only node table (36), a 324 KiB DMA pool, a 3 MiB window into a second DMA allocation (38) and read-only input objects of 6 MiB and 4 MiB (37, 39). This path polls. It gives WCN no filesystem or disk client. The service and updater endpoints are separate, conditional grants below.

Sources: `common/jr510_nodes.rs` (`autonomous_slot`, `WCN`, `passive_wcn`), `init/src/{radio_input,services,main}.rs` (`wcn_allowed`, `comparison_trial`, the `wcn_wifi` and `wlan` arms), `wcn_wifi/src/main.rs` (mode, endpoint and input checks).

## Option table

| Build or host input | Additional conditions | Effect and limits |
|---|---|---|
| `MIND_POCO_WCN_STATION=1` | AArch64, scan option absent, Live or enrolled boot. The driver requires station mode, its endpoint, private input and absent rate, scan and UZ trial options. | Starts WCN before `wlan`. Grants WCN its service endpoint, passes `station24` and lets `wlan` use the selected FullMAC radio. No permission to send on an arbitrary channel. |
| `MIND_POCO_SCAN_BENCH` | No station for a working survey. Live for `1`, `tune8`, `rx`, `peer`, `power8`. Non-Live enrolled slot and station option absent for `sd-power8`. See the next row for `sd-compare8`. | Respectively repeats the passive survey up to three times, tunes to channel 8, checks receive, checks a local peer or queries the UZ channel 8 power path. `sd-power8` uses the same power mode and enables PMIC key observations and a touch GPIO observation on the matching LV wiring. Neither power profile exposes a station endpoint. Invalid SD combinations fail. Other unrecognised values select the default passive mode in init. |
| `MIND_POCO_UZ_TRIAL=B54` | AArch64, scan `sd-compare8`, USB network `1`, station and rate absent. Non-Live enrolled **trial B**. The driver also requires matching radio and private input, survey completion and updater confirmation of running version 54 in recorded slot B with no staged version. | Only here does WCN get `BADGE_UPDATE_READ` (status, metadata and kept, no staging or confirmation). The driver checks status again before its one bounded UZ channel 8 comparison at 5 and 2 dBm. No station, association or user data. See `wcn_wifi/src/startup.rs` and `device/policy/comparison.rs`. |
| `MIND_POCO_USB_NET=1` | JR510 DWC2 gadget ready. The gadget needs a matching controller and inactive host. | Passes `usb-net` to `usb_serial`, selects it for the wired stack if present and disables the Link service. On a non-autonomous boot it can also select the handoff's bench UTC. No Wi-Fi endpoint by itself. See `init/src/main.rs` (`jr510_usb_net`, `wired_cards`). |
| `MIND_POCO_RATE_PROBE` | Power-check mode. The `panel-*` stops additionally require `sd-power8`, USB network `1`, trial B and absent station, UZ trial and unit pin. | `ofdm6`, `ofdm6-low`, `vdev2`, `vdev5`, `vdev-step`, `pdev-step` select rate, vdev or pdev checks. The ordinary fallback is a power check. The panel selectors stop at a named RPM, QRTR, locator, storage, I/O, TFTP or discovery boundary. An unknown `panel` prefix is refused. No extra grant. The exact list is `wcn_wifi/src/startup.rs::panel_stop`, with `panel_allowed` and `wcn_wifi/src/main.rs`. |
| `MIND_POCO_B54_UNIT` (private pin) | Station and USB network `1`, scan/rate/UZ trial absent. The station requires private input, matching chip, board, firmware and radio identity, completed scan and an idle compatible transport. | Enables the measured-unit check. A mismatch aborts station service. A match binds the measured policy once, with UZ channel 8 at 5 dBm and fresh cap checks before a peer. No new capability. See `wcn_wifi/src/{station_service,device/policy/measured}.rs`. |
| `MIND_POCO_JOIN_COUNTRY=UZ` | Init selects WCN, station enabled, non-Live enrolled slot, USB network active and pin present. `wlan` checks the exact AArch64 argument `fullmac paired-uz8`. Actual pin validation remains in WCN. | Uses UZ as an unsaved fallback only for a successfully read empty country. An explicit country or a failed read prevents fallback. Narrows transmission to UZ channel 8 with cap at most 5 dBm. See `init/src/services.rs::paired_country` and `wlan/src/fullmac.rs::{initial_country,narrow_uz8}`. |
| `MIND_POCO_DSI_VOTE=frost-dsi` | Station and USB network `1`, pin present, PLL observer `frost-ldo`, valid WCN startup. An unmatched DSI setting aborts driver startup. | Adds L12 and L18 active enable votes through the existing RPM path before the later radio identity check. No PMIC client. See `wcn_wifi/src/{main,power}.rs`. |
| `MIND_POCO_PLL_OBSERVER=frost-ldo` | SPMI PMIC service, DSI vote `frost-dsi`, station and USB network `1`. The PMIC gate itself does not check a pin. | Bounded read samples on slave 1 after client requests, up to ten scheduled points through 45 seconds. No new writer or client. See `spmi_pmic/src/{main,pll}.rs`. |
| `MIND_POCO_PANEL_GRID=1` | Phone, trial boot, empty wm arguments, no supplied run. | Starts screen calibration in wm. The explicit `panelgrid` command remains independent. No radio or input grant. See `wm/src/main.rs`. |
| `MIND_POCO_LOCK`, `MIND_POCO_BUSID` | Host shell only, in `tools/jr510_uboot/{run-on-phone,uboot-session}.sh`. | Select the host lock file and USB bus ID. No target capability. Keep them local to cable commands. |

On [B54, UZ channel 8](../../issues/100005-MOB-0045-jr510-wlan-stack.md#paired-receiver-comparison-on-uz-channel-8-2026-12-17-utc), median received levels were −59 and −63 dBm at the 5 and 2 dBm settings. The linked section gives both log hashes. This comparison is relative and specific to that handset and firmware.

## Keeping the test phone separate

Normal builds, manifest signing, USB and ISO packaging, staging, publication, bundles and release artifacts refuse the presence of any `MIND_POCO_*` variable, including an empty or unknown one. Verification remains available. Use the ordinary build in a clean environment and rebuild old trees of unknown origin.

For the private USB network test only, use a clean tree with no configured signing keys. Scope options to the compiler invocation, for example `ARCH=aarch64 MIND_POCO_USB_NET=1 ./02_build.sh --poco-bench`. Move the resulting `code_handoff/poco-bench/` directory intact to private storage before a second build. The builder refuses an existing directory. Run `tools/jr510_uboot/sd_releases.py` in a clean environment with two such directories, as described in its [README](../../tools/jr510_uboot/README.md). This produces local fixtures signed with public test keys.

The `.poco-bench` file marks private working directories, outside the shipped manifest. Keep it with each directory. This detects accidental reuse after clearing the environment. It cannot authenticate the origin of arbitrary imported binaries or detect a stripped marker. No approved distribution may use outputs of such a build.

Checks: `tests/poco_release_test.py` and the existing manifest, release, ISO and USB tests. Recheck this table when `git grep -n MIND_POCO_ -- '*.rs' '*.sh'` changes.

## Aquarium input on the paired POCO C40, 2026-12-29

On SD56 A148 (`2fc7aeb51`), the owner reached Steering at the foot of
Settings → Background and confirmed that tilt worked after removing USB.
The private pre-update Effector ring, SHA-256
`0243ce83c0cf8ee60026ab7884cf4b6b27de367955790b357cad2ab289688432`,
identifies the SC7A20 at 0x18, ID 0x11. Summing the 133 complete
`[JR510_ACCEL] TILT n FRESH REPORTS IN t MS` windows gives 32,904 reports
in 666,023 ms (49.40/s, individual windows 47.80–50.01/s). These count
samples accepted by the compositor during active use, not rendered frames.
The rate with the screen dark was not measured in this run.

A148 has no Horizon setting. On the B149 image (`c81d19082`), choose
aquarium under Picture, then open the Motion page and swipe up to the
last row, Horizon, directly below Steering. Swipe right from screen to
level. Keep Steering off to turn only the view, or keep the chosen tilt
control. The setting is `aquarium-horizon = level` in `data/wm.conf`.
The water and sand counter-rotate when the phone rolls. The information
overlay stays aligned with the screen. A nearly flat phone provides no
stable direction across the panel, so the last angle is held. Losing
the sensor for a second lets the picture return to screen alignment.
See [APP-0214](../wm-aquarium-background.md) and the
[handset checks](../../issues/100005-MOB-0073-poco-gravity.md).

## A150 touch desktop and wireless update (2026-12-29)

[100005-MOB-0097](../../issues/100005-MOB-0097-poco-desktop.md) uses two distinct source configurations. The paired SD56 release `104ebc306` retained the installed boot contract. The current integration branch includes the later APP whole-screen support. Do not put its executable alone on SD56.

On the same paired POCO C40 without USB, the signed update from B149 to A150 was submitted at 17:32:09 and acknowledged at 17:40:51 Tashkent time. The two locally generated bundles were identical, SHA-256 `1a880b356adc9e376c18aa75427cc24e2b675032d328999bfb0c157f3c7c258e`. The AAVMF test ran the trial once and recovered B149 both after a missing confirmation and after a changed trial executable. Only the successful update was attempted on the handset.

- Private Effector boot ring, SHA-256 `37a702861b66b29921afb5b9f4c35fb29212c4918a16fc755bd1492b99e8cdaf`. Init verified manifest `6f05de18b1f13b7d`, FAT16 copies agreed and were clean. Shell reported wm PID 39 at 10.099 s. The compositor selected that screen. Card 2 became the default at 16.453 s. The agent's heartbeat confirmed the trial at 24.892 s. Record 419 confirmed A with B fallback. The paired observer read three radio files, both old pins (148, 149) and the 141 fallback files. The store retained 150 and 149.
- A later ring, SHA-256 `c7bc26a889e27724dd6a6b0e5ea69d18291660bc1881c2b62f4691bdab7b9fe2`, contained 5,946 accepted accelerometer samples in 24 complete windows totalling 120,201 ms. The same boot passed Effector health with exit 0 at 17:41. The monitor checks the shell's WM start and the compositor PID because the ring may have no wm process prefix. Startup and sensor counts do not establish visual behaviour.
- In the host renderer at 45×51 cells the pinned surface remains responsive even at 100 percent fade. Holding an entry pins it without applying it. In the first build the non-reef transparency control reused Water's index and left selection on Complexity after changing the picture. The paired release uses a single fixed index before the scene-specific rows. The later compact footer wording on the integration branch is outside A150.

### Fitting the digital information in B151

The 5b797186b x86 QEMU VGA check reproduced a blank Text surface at 720×1650 with 200% scale. The saved settings contained all five requested fields. At full resolution a 24-character row at four pixels per glyph pixel takes 768 pixels before either margin. The old layout returned no rectangle at all. At 20a7129e3 the digital block fitted the portrait screen but the on-screen keyboard button covered the first characters of the traffic legend. The touch desktop on e3a2ed8c1 reserves the bottom button row in portrait. The digital face uses smaller integer glyph scales only if its full block would overflow. Returning to a larger area uses the configured sizes again.

On e3a2ed8c1 a QEMU VirtIO tablet and VGA at 200% opened Backgrounds, pinned Text by holding it, applied it by touch, changed Icon fade to 50%, closed Settings by touch and switched to Blobs fast and Aquarium + tilt. Screenshots showed the clock, date, processor, memory and network legend clear of both buttons. Serial log SHA-256 at 720×1650 was `e5a98c7c46d3a8d3223af871f33864ae14c9b60705359c8ca778856b951789e1` and at 1648×720 was `5f189ce3be0b5eafa2ec13e79d4ebca494683f6222db1bacec158159d192eef7`. The VGA width follows [the QEMU width note](../../knowledge/30-qemu-vga-widths.md). These are simulated displays. The notch, sensor response and physical touch require a handset check.

### B151 on the handset, 2026-12-29

The paired SD56 build `15d75c7d1` includes the compact status hints, digital layout and bottom button correction. Its signed bundle SHA-256 was `52d9b21be66580e39f256722bb08a89ed3c3d6865008c72f5ab8a0f0f0271992`. As for A150, the two builds matched and both failure cases went back to A150 in AAVMF. There was no deliberate failure on the handset.

The wireless operation was submitted from A150 at 18:11:17 and confirmed B151 at 18:20:27 Tashkent time. The boot log (private Effector ring, SHA-256 `e1dba121a92888d9d81ff5033b092ae459ef207c8b05caf08a335a4f702cc512`) reports the 720×1650 panel, verified manifest `cf159ef84790c3e5`, FAT16 copies clean and equal, wm in front and PID 39 started at 10.270 s. WCN confirmed its keys at 14.491 s, card 2 became the default route at 15.433 s. Record 422 confirmed B with A fallback. Readback passed in 55,304 ms including 141 A150 files. Store versions 151 and 150 remained.

A second ring (SHA-256 `9b05f8dea13a651185c4f05778e6262c1e4f1c157f805c666f345741f5607d79`) contains 5,450 fresh SC7A20 tilt reports over 110,120 ms. The health operation returned 0 on the same boot at 18:21 with USB still absent. The phone's physical appearance has not been verified for this revision.

### Desktop integration check, separate from the handset

On LEG9, x86_64 QEMU, 4 vCPUs, OVMF, 1280×800, integration source
`a9a6b27dc`, the `x86: the window manager` group ran for 1302 s.
It passed panelgrid, 19 background settings and the reactions to all 91
menu entries, including all three presets. After detach, kill, restore,
close-all and task reaping the kernel heap check failed. Four initial
readings were 124368 bytes and 42 final readings were 124824 bytes.
The SHA-256 of the serial log is
`6dbae4d610a5dc08bc26563a86b93c5c1fcfaa927dbce4ae77fbc660b6414440`.

Two controls used the same executable with a writable data directory and
the suite's wintest warm-up. All eight cycles returned to 124368 bytes.

- Two empty sessions and three sessions switching through all three
  presets, restoring none and closing wm. Serial log SHA-256
  `99ddd278d419acde70059aafdce601d783fc84466c15d6a945cd43518378324d`.
- Three sessions with fm, clock and top, including two with all presets.
  Each detached, killed a replacement wm, restored the three windows
  and closed all. Serial log SHA-256
  `3cb5d06e74834548b62efe8f5f8c71f19cb2b228048b96c0c253c0185a2edf8e`.

The first control setup lacked data/ and correctly reported NOT SAVED.
The controls used a writable directory on the rerun. The difference in
the broad run has no established cause. No heap assertion was changed.

## 2026-12-30 — Tilt steering and A152 bench checks (100005-MOB-0098)

On LEG9, integration branch through `d0e1a8306`, the aquarium, wm and
POCO touch host suites passed 68, 111 and 9 tests respectively. The first
runs exposed stale expectations for the complete default config and the
Motion row sequence. Both assertions now cover the new field.

A host replay on that branch used 8 fish at most, seed 77, tilt-forward,
level horizon, one gravity reading (0, 707, 707), then no further samples.
On both 45×51 and 103×22 grids, across 1,200 steps of 100 ms, Travel had
300 unchanged camera positions with Always swim off and zero with it on.
Fish-eye had zero in both cases. A second fish-eye replay with 60 seeds
also found no stationary step in either mode. The Travel stops came from
the anemone schedule. These runs do not establish the cause of a perceived
fish-eye stall on a handset. See `tests/aquarium_host.rs` (`always_swim_*`).
Replay log SHA-256 `c40616a2ee175ec263fa8276f4548a7cee791a6922ceeafdad7df39288c1aa80`.

With tilt-back, seed 42 and speeds 1–10, 6,580 changes to steering or
Always swim produced no reverse step or step over 6,000 Q16 units per
50 ms. Speed 0 held position. Aquarium and Showcase simulation digests
matched with and without the option over 150 s.
Log SHA-256 `371bb4d12d7be5dd9d2bacf72fc25333b80e16a2253e9f11b56a1932e90ee687`.

The x86_64 `02_build.sh` desktop ran in OVMF/QEMU with four vCPUs and
a virtual tablet at 720×1650 and 1648×720, touch on and scale 200%.
The initial config set fish-eye, tilt-forward and level but omitted
`aquarium-always-swim`. Settings → Motion showed Steering, Always swim
[x] and Horizon in that order. Two taps saved off, then on, preserving
the other two settings. The first readback after a tap was obscured by
the pointer. Moving it away before reading each frame verified both
states at both sizes. Result log SHA-256, portrait then wide

- `74a14f75edfb3dfe3c328a18e005eed228a6f8496983f5af7e68957707cb7c9b`
- `1269c2f57e0c73acb7af32cdc9b7193601f10c2ef4e2f048dc7584b326cdfe1d`

The separate SD56 source `23bb5bca5` for the installed loader passed
363 host tests and 92 wcn_wifi library tests. The signed A152 ZIP
SHA-256 is `377434aa02cd2e262ea3c7bb92dd617065a6f4ad70878f05d937d4858965f463`.
Changing each of 15 payloads individually with the ZIP CRC recomputed
failed verification. AArch64 QEMU/AAVMF reached the kernel in A152
on trial, returned to B151 on exhausted tries and also returned to B151
on a changed effector.elf. The volume check passed. Boot log SHA-256
`2d842e3a953abee4f63a37f20e26085b2a0a8d25998b54eec75af1db03c2e3c1`.

On 2026-12-30 at 13:08 Tashkent, USB Effector confirmed the A152
trial on the enrolled handset. Record 425 selects A with fallback B.
The log shows both FAT16 copies clean and matching at 0.352 s, no
battery device at 0.584 s and SC7A20 on I2C5 at 4.089 s. The updater
kept 152 and 151. The external camera showed the desktop. A still
frame cannot verify swimming through a station with the phone held
still. The trial ring SHA-256 is
`f77ee6c944c26e28ab32a259658c178975d5b1c6a63b963ce0a20bfcb282e4cc`.
