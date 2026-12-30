# 100005-MOB-0100 — A reproducible phone preview and the path to daily use

**Type:** integration · **Owner:** MOB · **Priority:** P1 · **Status:** open, baseline inventoried (2026-12-31) · **Blocked by:** installation trials depend on [card recovery](100005-MOB-0079-poco-card-recovery.md) and [low charge](100005-MOB-0099-poco-low-charge.md) · **Roadmap:** H / 100005, G / 100003 · **Constitution:** MC-3.1, MC-12.1, MC-12.2, MC-12.3, MC-12.4

## Problem

The owner can demonstrate a paired POCO C40. A new owner needs reproducible
installation, applications that work by touch, their own credentials and
a way back without a maintainer. A desktop, a Wi-Fi connection and a USB
modem on another board do not establish telephony.

## Plan

Follow the [phone release matrix](../docs/boards/poco-c40-release.md).
Record one build, device revision and test report per run. First protect
the confirmed slot, then exercise five application journeys on a clean
profile. Package only those that pass. Run the separate modem feasibility
check in parallel. Publish the limits of each board separately.

## Acceptance criteria

- [ ] On disposable media, repeat full staging, cold boot, interrupted write,
  trial timeout, fallback and owner data recovery. Resolve store anomalies or
  refuse the affected medium. Verify low-charge cancellation and shutdown.
- [ ] Exercise the reader, messenger, text and graphical browsers and
  request client on the named phone in both orientations without a PC.
  Account for memory, battery and wakeups. Record unsupported functions.
- [ ] A second operator can prepare, verify, update, roll back and remove
  the Wi-Fi preview using published inputs, without any bench secret.
  A script can check compatibility offline and report a reason to stop.
- [ ] Record the modem decision for each board. Keep daily use conditional
  on the separate calling, SMS, mobile data, power and recovery checks.

## Related

[PinePhone](100000-a-phone-the-pinephone-first.md),
[telephony](100001-telephony-sms-and-calls-through-the-modem.md),
[power](100002-power-on-a-battery-idle-frequency-and-sleep.md),
[phone requests](100003-APP-0202-improve-on-a-phones-live-boot.md).
