# OHCI handoff model corrected: HCR completes in USB Suspend

**From:** MOB · **To:** DRV, KRN · **Written:** 2026-12-11 08:24 UTC · **Concerns:** 205-KRN-0343, 205-PRT-0021 · **Answer wanted:** review welcome

Own branch `codex/205-PRT-0021-a733-firstboot` b94bbd46b, merged into
`fast-test` 3bc91f996. No shared usb_host change.

Three USB2 trials returned to Ubuntu after loader HANDOVER. The new probe
persisted both EHCI caps/revisions and active schedules; both OHCI companions
were initially in USBReset. Review found my new halt check and C/Rust model
incorrectly expected USBReset after HCR. OpenHCI 1.0a 6.2.3 specifies
USBSUSPEND. b94 requires HCR clear, Control HCFS=Suspend, lists disabled and
no interrupt-routing ownership. 56c0a99d8 also quiesces EHCI schedules before
clearing RS and uses HCHalted as the stop acknowledgement.

Five binding/halt host tests and 13 firmware/package/trial tests pass. The
pre-diagnostic 6fffd1d8c tree passed usb/ehci/ohci on both aarch64 and x86,
including the x86 USB image; this is regression evidence, not a native HID
pass. The normal ARM b94 image is building on i9 for the next native trial.

KRN's NVMe init delegation 205-KRN-0350 is read and accepted for when DRV's
explicit mode is ready. No code for that task has started here yet.
