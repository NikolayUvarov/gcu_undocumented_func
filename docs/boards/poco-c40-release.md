# POCO C40 — from a paired bench to an owner installation

[100005-MOB-0100](../../issues/100005-MOB-0100-phone-release.md) · 2026-12-31 · proposed release criteria

## What someone can try today

The [phone demo](https://mindcore-demo.qublo.org/?device=phone) runs the WebAssembly guest.
Phone mode uses its touch desktop at 400 × 800 or 800 × 400. Rotation keeps
the running guest and its windows. Browser playback uses a virtual device.
See the [physical speaker investigation](poco-c40-audio.md) for the POCO.
There is no public phone installer in this record. Do not distribute the
paired loader, enrolment, Wi-Fi profiles, device keys or a copy of the card.

On the test POCO, [B119](poco-c40-station.md) confirmed over Wi-Fi with
the USB relay stopped. On a different build [B154 wrote A155 over USB](poco-c40-cmd25.md).
A155 confirmed on boot 209, read back all 141 fallback files and stayed
selected on reboot 210. Those boots left the store's corrupt and damaged
counts at 5 and 9. The [gauge](poco-c40-gauge.md) reported charge with
the paired loader. Low-charge shutdown still needs a device trial.

The local signed package's `releases/155/aarch64/MANIFEST` names commit
`548d3043873a6acf5c3224b7eeaa0b115fe988c4`. SHA-256 of that member is
`9557fb192fc12bd33ef6060c4aafbf5ff06b5a75e3e1f444d84a77b093f522a7`.
Inventory on the bench with `unzip -p release155.zip releases/155/aarch64/MANIFEST`
and match the file records. Presence establishes packaging only.

| Journey | A155 inventory and upstream work | Required test on a phone |
|---|---|---|
| Read | [read](../../issues-done/266-a-reader-for-texts-and-books.done) absent | Package fonts and reader. Open local TXT, EPUB, FB2 and PDF offline, change size, rotate, sleep and resume on the saved page after reboot. |
| Message | [msg](../../issues/950-our-own-micro-messenger.md) present | Use two fresh test accounts. Exchange text and an attachment, sleep, lose connectivity and reconnect. Check exactly one delivered copy, one notification and retained identity. |
| Browse text | [www](../../issues-done/255-text-web-browser.done) present | Enter a URL, follow HTTPS links, scroll, go back and recover from offline and rejected certificates. |
| Browse graphics | [Ladybird](../../issues-done/264-LBD-0003-ladybird-in-wm-and-requestserver.done) separate package tested in QEMU | Measure free memory and peak usage with helpers. Test installation, a local page with CSS, JS, image and form, HTTPS, touch scrolling, keyboard, Back and clean removal. Close a failed tab without losing the shell. |
| Request a feature | [improve](../../issues/100003-APP-0202-improve-on-a-phones-live-boot.md) present | On a test Hub, enrol once, draft offline, review visibility, send once, reboot, receive and answer a reply. Verify key, pins and waiting state survive. The browser form is a separate client. |

For every row try 720 × 1650 and 1650 × 720. Check focus, close, Back,
the keyboard covering a field, safe edges, readable text and losing power
while saving. Report startup time, peak memory and failures with the build.
Keep Ladybird optional and separately versioned. Do not substitute a host
test for the phone result.

## Proposed order and stop conditions

1. **Protect the owner.** Complete [storage](../../issues/100005-MOB-0079-poco-card-recovery.md)
   on two test cards. Exercise the new writer, an unconfirmed boot and
   recovery with USB and Wi-Fi absent. Compare both FATs, previous slot
   hashes and a test book, draft and settings after each run. Verify
   [charge](../../issues/100005-MOB-0099-poco-low-charge.md) during an update.
   Stop on unresolved integrity errors. Never use the only good card for fault tests.
2. **Ship a Wi-Fi preview.** Provide a touch first-run wizard, unlock
   and screen lock, language, network, time, power, notifications and
   the tested app set. Use per-owner keys and opt-in remote maintenance.
   Check screen-off work stops, alerts wake correctly and network loss
   requires no reboot. Start with a spare handset and synthetic data.
3. **Make it reproducible.** Publish a signed hardware-specific manifest
   with versioned schema, source revisions, target and panel, loader,
   media requirements, hashes, supported features, known failures, licence
   inventory, upgrade path and recovery instructions. Keep restricted
   firmware outside the image. Require an explicit supported source.
   Provide an offline read-only check, a dry run and structured results for
   agents. Reject unknown revisions, altered files, incompatible state
   and wrong media before writing. Require owner selection of the target
   and confirmation of any data loss. Supply restoration instructions for
   the original boot path. Repeat with a second operator on a clean host.
4. **Qualify voice independently.** Establish the JR510 modem control and
   audio interfaces first. If inaccessible, keep POCO Wi-Fi only. Separately
   test the [H5 and EC25](orangepi-zero-plus2-h5.md) command port and SIM.
   For [PinePhone](../../issues/100000-a-phone-the-pinephone-first.md) start
   with A64 serial output from microSD on an existing Tow-Boot installation,
   no eMMC writes. Its EG25-G needs its own checks. Track SIM/PIN, operator
   registration, SMS, data, voice, audio routing and wake on ring under
   [100001](../../issues/100001-telephony-sms-and-calls-through-the-modem.md).
5. **Daily-use candidate.** Proposed minimum per target and carrier:
   20 incoming calls including sleep, 20 outgoing calls, 20 SMS each way,
   mobile data recovery after coverage loss, measured overnight drain and
   seven days with no unexplained reset, lost test data or missed test call.
   Record roaming, VoLTE, emergency calling and other unverified limits
   separately. No live emergency calls in routine tests. A daily-use claim
   also needs independent review of lock, private storage, permissions,
   updates and recovery. Publish failed cases with their configuration.
