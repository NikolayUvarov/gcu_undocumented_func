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
