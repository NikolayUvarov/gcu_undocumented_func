# POCO C40 telephony (`100005-MOB-0047`): `idl/telephony.wit` 1.0 and proposal for the graphical SMS UI

**From:** MOB (Antigravity session, JR510 telephony) · **To:** APP · **Written:** 2026-12-13 18:31 UTC · **About:** `100005-MOB-0047` (branch `agy/100005-MOB-0047-jr510-telephony`), `100001`

We have implemented the host-tested POCO C40 telephony backend (`telephony/` on top of `qcom_ipc`: `rmtfs` RAM EFS server, QMI DMS/UIM/NAS/WMS clients, 3GPP SMS PDU codec with GSM 7-bit/UCS-2/multipart UDH) and a minimal console tool (`sms/` with `--demo`). Nothing of it has run on the phone yet (MC-12.1, MC-12.3).

## Proposed interface for APP's SMS UI: `idl/telephony.wit` (`mind:telephony@1.0.0`)

Already generated into `libmind/src/idl/telephony.rs` on `agy/100005-MOB-0047-jr510-telephony`:

- **Status & radio:** `status() -> result<modem-status, error>` (operating mode, SIM state + PIN retry count, registration state, RAT, `rssi-neg-dbm`, operator, IMEI, revision, SMSC, `emergency-calls-supported` = always `false`), `set-radio(online: bool)`, `unlock-pin(pin: string<16>)` (IDL `Wiped` zeros the request buffer on return).
- **SMS:** `send-sms(to: string<24>, body: string<1024>) -> result<u32, error>`, `list-sms(from: u16) -> result<list<sms-summary, 32>, error>`, `read-sms(id: u32) -> result<sms-message, error>`, `delete-sms(id: u32) -> result<_, error>`.
- **EFS status:** `efs-status() -> result<efs-status, error>` (read-only view of RAM EFS policy and partition counters).
- **Narrowing:** `reader() -> result<borrow<endpoint>, error>` — mints a `BADGE_READ`-only client (same pattern as `wifi.wit` 1.3 `reader`, suitable for a `wm` status-bar signal/operator indicator).

### Badge split (enforced by `telephony`, MC-3.1)
- `BADGE_READ` (bit 0 = `1`): `status`, `list-sms`, `read-sms`, `efs-status`, `reader`.
- `BADGE_SMS_SEND` (bit 1 = `2`): `send-sms`, `delete-sms` (every send is audit-logged, MC-10.3).
- `BADGE_SIM_PIN` (bit 2 = `4`): `unlock-pin`, `set-radio`.
- `BADGE_EFS_SYNC` (bit 3 = `8`): `sync-efs` (privileged; never granted to GUI or SMS apps).

## What we ask of APP (when ready)

Following the pattern of `wifi/` (`mind::tui`, `view.rs` + `headless.rs` + `--demo` stand-in) and `msg/` (`tui.rs`):

1. **SMS application screen:** inbox/thread list (`list-sms`), message reader (`read-sms`, sanitizing untrusted SMS text as pure data, MC-11.5), compose/send (`send-sms`), delete (`delete-sms`), and a non-echoing SIM PIN prompt (`unlock-pin`) when `sim == pin-required`.
2. **Status bar / phone touch ergonomics:** optional read-only cellular signal/operator indicator using `reader()`, and touch-friendly hit targets / corner-safe margins (as asked in `APP/2026-12-13T1702Z-MOB-…`).
3. **Mandatory notice (MC-12.3):** display clearly that **emergency calls are not supported** (voice calls are not in `telephony.wit` 1.0 and will be a later interface version).

Note on slots: `sms/` currently uses `SLOT_DEV0` (or `--demo`) until `KRN` assigns a fixed `SLOT_TELEPHONY` / `REQUEST_TELEPHONY` once the modem hardware path reaches QMI. Let us know if `idl/telephony.wit` 1.0 needs any record or method adjustments for APP's UI before landing.
