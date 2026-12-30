# Quectel USB on the H5 expansion board

The owner identified a Quectel EC25 in a USB enclosure. On the Orange Pi
Zero Plus 2, boot 117, release 202612291559, EHCI 2 reported high-speed
2c7c:0125 at 1.184 s (boot log SHA-256
`9f5f661e237cf9918ae6d6b62e736b9aebce415cbf40c3089466020051daffcc`).

[Quectel's USB driver guide V3.1, section 2](https://quectel.com/content/uploads/2024/02/Quectel_UMTS_LTE_5G_Linux_USB_Driver_User_Guide_V3.1.pdf#page=11)
lists multiple products with that ID including EC25 and EG25-G. It names
interface 2 for AT in that configuration. Neither model nor function can
be inferred from VID and PID alone. Check the active configuration first.
The EHCI inventory in 100004-DRV-0161 reports interface numbers, class
triples and bulk endpoints for alternate setting zero from the existing
configuration read. Zero denotes an absent endpoint. This gives no
additional client access. No serial or network session is established.

## Expansion HCI3, 2026-12-29

On boot 117 the operator replaced only `usb_host` over the UART at
255.776 s with the diagnostic from `e3d4be458`, ELF SHA-256
`fa4cb6b40dca0537cf1eb260b51104f88607f4520efe1029dce2fbfffdc8956c`.
It was a live replacement outside the signed release. At 256.382–256.383 s
EHCI 2 reported the following, in hex except for interface numbers.
Serial capture SHA-256
`b6042c12df383becb07960412b9e0d2579a779b3e3a39f09aa92ce42de2afd56`.

| Interface | Class / subclass / protocol | Bulk IN | Bulk OUT |
|---:|:---:|:---:|:---:|
| 0 | FF/FF/FF | 81 | 01 |
| 1 | FF/00/00 | 82 | 02 |
| 2 | FF/00/00 | 84 | 03 |
| 3 | FF/00/00 | 86 | 04 |
| 4 | FF/FF/FF | 88 | 05 |

Interfaces 1 through 3 have the same class triple. The AT candidate is
number 2, with IN 84 and OUT 03, from the vendor's interface numbering.
It is not safe to assume that endpoint numbers match in both directions.
No command, string descriptor, SIM or network transaction was requested.
The serial converter driver was disabled by the UART configuration.

At 289.684 s the USB service was restored from the boot image. At 290.293 s
the modem was enumerated again and at 290.300 s the digitizer was bound.
Serial capture SHA-256
`58c6e31c3effd3aa2947d3a2a937de8a39c77d64a014c6b65e6cbc76decfd86d`.
