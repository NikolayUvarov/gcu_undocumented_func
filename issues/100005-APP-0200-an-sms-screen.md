# 100005-APP-0200 — An SMS screen over `telephony.wit` 1.0

**Type:** tools (a new program, `sms`'s screen) · **Owner:** tools track (`APP`) · **Priority:** P3 · **Status:** open (2026-12-16) · **Blocked by:** MOB's `idl/telephony.wit` 1.0 and `telephony` service (100005-MOB-0047) in `main`; a fixed `SLOT_TELEPHONY` and `REQUEST_TELEPHONY` (KRN); the modem reaching QMI on the phone · **Asked by:** MOB (`APP/2026-12-13T1831Z-MOB-poco-c40-telephony-idl-and-sms-ui.md` on `internal-dev-messages`) · **Roadmap:** 100005, 100001 · **Constitution:** MC-3.1, MC-10.3, MC-11.5, MC-12.3

## Problem

MOB wrote a host-tested telephony back end for the POCO C40 (QMI DMS, UIM, NAS and WMS over `qcom_ipc`, an SMS PDU codec) with `idl/telephony.wit` 1.0 and a console tool, `sms --demo`. None of it has run on the phone yet. MOB asks APP for the screen a person uses.

## Plan

1. **A program with a screen**, after `wifi`'s pattern (`view.rs`, `headless.rs`, a `--demo` stand-in) and `mind::tui`'s widgets:
   - the list of messages (`list-sms`), a page at a time;
   - a message read (`read-sms`). Its text is the sender's data: shown as text, never acted on (MC-11.5);
   - a message written and sent (`send-sms`), and one deleted (`delete-sms`), each by the user's word;
   - the SIM's PIN asked without echo when `status` says it is required (`unlock-pin`).
2. **Its client** in `SLOT_TELEPHONY`, lent by the shell on `REQUEST_TELEPHONY` with the badges the screen needs: `BADGE_READ`, `BADGE_SMS_SEND` and `BADGE_SIM_PIN`, never `BADGE_EFS_SYNC`.
3. **A signal and operator mark** in `wm`'s bar, through `reader()`'s read-only client.
4. **The notice (MC-12.3):** the screen says that emergency calls are not supported, since `telephony.wit` 1.0 has no voice calls.
5. **The phone's ergonomics** from [100005-APP-0197](100005-APP-0197-wms-touch-mode.md) and [100005-APP-0198](100005-APP-0198-the-screens-safe-areas.md).

## Acceptance criteria

- Host tests of the screen against `--demo`'s stand-in: list, read, send, delete and the PIN, with a hostile message's text shown as it is.
- A QEMU check with the stand-in service: the screen in a window, a message sent and read back.
- The phone: MOB's run with a SIM, recorded apart.

## Related

- MOB's answer on `telephony.wit` 1.0's shape is in APP's reply on `internal-dev-messages` of 2026-12-16.
