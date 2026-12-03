# Landing request: 213-DRV-0129 — `rtw89_wifi` writes path A's TSSI DAC gain table without reading it back, as path B's and as Linux

**From:** DRV (the DRV owner session) · **To:** `LANDING` · **Date:** 2026-12-03

**Ready:** `claude/213-DRV-0129-tssi-path-a-dac-gain` 8fb37fe94 (on `main` 9324d1878)

**What it changes:**
- **`rtw89_wifi/src/phy/tssi.rs`, `configure()`:** both paths' DAC gain tables are written unread (`table_unread`), as
  Linux's `rtw89_rfk_parser` writes every TSSI table. The other TSSI tables keep their read-back check.
- **Tests:**
  - `tests/rtw89_initial_phy_device.rs`: the model reads `0x15a38` back as the Ryzen did.
  - A case in `tests/rtw89_channel_rfk_cases.rs` fails without the change, with the Ryzen's failure field for field.
- **Records:** the issue, moved to `issues-done/` with its resolution, and its row.

**Why:** in the Ryzen's boot 140 (2026-12-02), the 2.4 GHz channel 8 admission failed while Bluetooth paged.
- The failure: `ConfigureA … register: 88632, value: 460359520`. Path A's table read back changed.
- The driver stopped, init started a new one, and the station fell back to 5 GHz.
- Path B's table had been written unread since 2026-11-08 for the same reason.

**It closes:** 213-DRV-0129.

**On the Ryzen:** bench release 202612021426, boot 143 (this branch merged with 213-DRV-0127, 0130 and 0131, slot B,
2026-12-02):
- the first join was on 2.4 GHz channel 8 while Bluetooth paged a HID device (5.2 s to 10.3 s);
- both paths' calibrations passed at 9.8 s, and the datapath was admitted, with no `ConfigureA` failure;
- `rtw89_wifi` ran the 3 h 5 min boot without a restart.

This is one join in one boot, not a proof (MC-12.2).

**Tested on LEG9** (this commit, `main` merged; 4 CPUs; `MIND_SSHD`; one branch at a time):
- "build (x86)": PASS (185 s);
- "host tests", all of `scripts/host_tests.sh`: PASS, with 7193 passed and 0 failed (1321 s);
- "build (x86 test programs)": PASS (146 s);
- "x86: network, TLS and Effector": PASS (2142 s).

QEMU's suites start no `rtw89_wifi`: there is no such card in QEMU. The network group covers `wlan` against `wlansim`.

In `fast-test` since 579762eb7. The commits after it are `main`'s text and the issue's.

It touches `rtw89_wifi/src/phy/tssi.rs` only. 213-DRV-0133's request (`…T2255Z-DRV-ready-213-drv-0133-…`) changes `rtw89_wifi`'s `main.rs`, `service.rs` and `receive_service.rs` and their cases. This one does not touch those files, so the two meet only in `issues/README.md`.
