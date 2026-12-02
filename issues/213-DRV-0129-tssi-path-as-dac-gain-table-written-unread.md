# 213-DRV-0129 — `rtw89_wifi`: path A's TSSI DAC gain table written unread, as path B's and as Linux

**Type:** driver (`rtw89_wifi`) · **Owner:** `DRV` · **Priority:** P2 · **Status:** in progress (2026-12-02: the change and its host case on `claude/213-DRV-0129-tssi-path-a-dac-gain`; the Ryzen's run left) · **Blocked by:** — · **Main task:** [213](213-amd-ryzen-pc.md) · **Constitution:** MC-6.1, MC-12.1

## Problem

The device sweep of the Ryzen on 2026-12-02 (boot 140, release 202612021004 = `main` 00d228792 with 213-DRV-0126 and
700-BLT-0015; `log:boot0140.log`):

- 9.6 s after the start, `wlan` joined CoolNet2 on 2.4 GHz channel 8. The channel's admission failed in TSSI:
  `Calibration(Failure { stage: Tssi, cause: Tssi(Failure { stage: ConfigureA, cause: Fault { kind: PowerState, register: 88632, value: 460359520 } … outer_stop: Some(Fault { kind: PowerState, register: 172, value: 0 }) }) … coexistence: Some(RfkFailure { cause: RadioOff … }) })`.
- Register 88632 is `0x15A38`: path A's DAC gain table (`DAC_GAIN_DEFS_A`, `0x5a38` in the PHY). The driver wrote 0 and
  read back `0x1B708760`, so its own read-back check failed.
- Bluetooth was paging its devices then (the trackpad from 4.6 s, the speaker from 9.7 s).
- The driver stopped the radio, exited, and init started a fresh one; `wlan` joined on 5 GHz channel 40 six seconds
  later. So the failure cost a driver start and the 2.4 GHz network.

Path B's table read back changed the same way on 2026-11-08 (`0x7a10`, `0x7a1c`, `0x7a2c`), and since 8e3913fd path B's
is written unread, as Linux's `rtw89_rfk_parser` writes every TSSI table. Path A's kept the read-back check.

## Plan

- `phy/tssi.rs`, `configure()`: both paths' DAC gain tables written unread (`table_unread`), as Linux. The other TSSI
  tables keep their read-back check.
- The host model (`tests/rtw89_initial_phy_device.rs`): `dac_gain_a` reads `0x15a38` back as the Ryzen did.
- A host case (`tests/rtw89_channel_rfk_cases.rs`): the channel's calibrations complete with it, the register holding
  what was written. Without the change the case fails with the Ryzen's failure, field for field.

## Acceptance criteria

- The host case passes, and fails without the change.
- On the Ryzen, joins on 2.4 GHz admit the channel with Bluetooth paging, with no `ConfigureA` failure.

## Progress

**2026-12-02, on the branch:**
- The change and the host case. Without the change the case fails with
  `Failure { stage: ConfigureA, cause: Fault { kind: PowerState, register: 88632, value: 460359520 } … }`, as the
  Ryzen's line. With it every `tests/rtw89*_host.rs` passes on LEG9; `02_build.sh` (x86) and all of
  `scripts/host_tests.sh` (with OpenSSH's server) exit 0 there. QEMU's suites start no `rtw89_wifi` (no such card).
- **Not shown:** the Ryzen's run. A boot whose first join is on 2.4 GHz is needed, with Bluetooth paging then; the
  station tries channel 8 first at a boot when it hears it there (213-DRV-0087), as in boot 140.

## Related

[213-DRV-0032](../issues-done/213-DRV-0032-rtl8852be-wifi.done) (path B's table, 2026-11-08), [213-DRV-0052](213-DRV-0052-coexistence-after-association.md),
[213-DRV-0087](213-DRV-0087-rtl8852be-on-5-ghz.md), [213](213-amd-ryzen-pc.md).
