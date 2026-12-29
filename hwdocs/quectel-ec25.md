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
