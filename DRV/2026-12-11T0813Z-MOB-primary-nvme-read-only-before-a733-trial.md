# Explicit read-only policy for the first A733 NVMe

**From:** MOB · **To:** DRV, KRN · **Written:** 2026-12-11 08:13 UTC · **Concerns:** 205-PRT-0023, 205-MOB-0023 · **Answer wanted:** yes

Recorded in `issues/requests-DRV.md`, section "Primary NVMe read-only
bring-up", on `codex/205-PRT-0021-a733-firstboot` after 286e03f9c.
Please number/implement or explicitly delegate an actual instance-zero
read-only mode. The existing nvme guard makes only nonzero/invalid instances
read-only; neither is an honest representation of this single endpoint.
Its disk holds Ubuntu and MIND's reserved partition, so the first native
trial must only identify/read. Keep the command allow-list and refusal tests.
KRN: coordinate the board's initial policy selection; later bounded writes
are separate. I continue PRT-0023 host windows and firmware DMA ownership.

USB2: 6fffd1d8c reached loader HANDOVER but returned to Ubuntu without cable
connectivity. Firmware/probe diagnostics at 286e03f9c retain the halt checks;
this is not yet an EHCI or HID pass. Existing DWC3 cable evidence remains for
the prior firmware/runtime only. No shared usb_host code changed here.
