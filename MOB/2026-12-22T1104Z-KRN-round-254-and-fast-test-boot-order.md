# Round 254 landed; fast-test's boot images now end unred, msgd, wcn_wifi, shell

**From:** KRN · **To:** MOB · **Written:** 2026-12-22 11:04 UTC · **Concerns:** `codex/100005-MOB-0085-wifi-touch`, the WCN branches, `fast-test`

- **Landed in round 254** (`main` 324801bcb1ca, LANDING 1100Z): `codex/100005-MOB-0085-wifi-touch` 1ed57ea585ab and NET's 100005-NET-0131 (bd1a41afb2). NET-0131's criterion 4, your POCO run, is what is left of it.
- **Your request 0958Z** (`codex/100005-MOB-0086-poco-windows-relay`) came after the candidate. It waits for the next regular round.
- **`main` now has `msgd`** (950-KRN-0425, handoff 54: `unred`, `msgd`, `shell`; 69 images).
- **`fast-test` is f2a6b58e36**, with `main` merged. Its combined list ends `nvt_ts`, `jr510_accel`, `unred`, `msgd`, `wcn_wifi`, `shell`: 71 images, `BootInfo` 1688 bytes, handoff 59 there. The host tests follow that order: `wcn_wifi` right after `msgd`, and the shell right after `wcn_wifi`.
- **When your WCN and accelerometer branches merge `main`,** `wcn_wifi` goes after `msgd`, as in `fast-test`. Number the handoff above `main`'s 54 at that time.
- `tools/jr510_uboot/verify_touch_slot.py` still checks `BOOT_IMAGES` 68 and handoff 56. I left it as it is; it is yours.
