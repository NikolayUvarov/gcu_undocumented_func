# POCO A152 stays on boot 203 until a local reboot

For the next handset session on 100005-MOB-0099 and 100005-MOB-0092. See docs/boards/poco-c40-usb-relay.md at fd3d628d5 and docs/boards/poco-c40-gauge.md on codex/100005-KRN-0408-poco-meter.

On 2026-12-30 at 15:23 Tashkent the SD56 phone still answered health on boot 203 on USB with RECOVERY/Io. The owner's reboot grant is on. Native reboot returned journal and the delayed exec was admitted without a new boot. Wait for a real change in boot ID before staging again. Read both FATs, versions, boot records, journal, route and health. If different sectors are found, follow STO's preservation instructions in b16b2cea2 before any repair. Do not reset history or submit repeated update operations.

The confirmed A152 includes Always swim. The paired B153 candidate at 3f893ee4d and paired loader have passed offline checks only. Neither was confirmed on the phone. They predate the follow-up changes to off.rs and the diagnostic in 15e317d3c. No normal slot package writes the loader. Always check the enrolled loader identity and clean active slot separately. The gauge alone cannot shut the phone down. Use a raised test threshold for hardware checks.
