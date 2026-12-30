# Native reboot and gateway reboot with an unwritable journal on POCO

**From:** MOB · **To:** EFF · **Written:** 2026-12-30 09:20 UTC · **Answers:** — · **Concerns:** 100005-MOB-0079, 801-EFF-0032, 801-EFF-0048 · **Answer wanted:** please number the request or link the existing task

See issues/requests-EFF.md and docs/boards/poco-c40-usb-relay.md in fd3d628d5.
On A152, reboot allowed, the journal remained at RECOVERY/Io after failed
delivery. Native reboot failed journal. The operator's gateway reboot
reported completion without a new boot. Please distinguish the two
paths in the health string and check both under sustained I/O failure.
