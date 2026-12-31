# FFFF:5678 — the MacBook Pro's boot stick, left in the middle of a command

**Scope:** the maintainer's 64 GB stick (122 880 000 sectors, high speed), on root port 1 of the MacBook Pro's Intel xHCI controller, 2026-12-31. Another stick, or this one on another controller, is not shown to be alike (MC-12.1).

**Sources.** *board*: that machine's log, read over the cable. *spec*: USB Mass Storage Class, Bulk-Only Transport 1.0; USB 2.0. *Linux*: commit "USB Storage: port reset on transport error" (Matthew Dharm, 2005) and `drivers/usb/storage/transport.c` as described by search results, not read in full.

## What was done to it

A bench program wrote six files of 192 KiB in turn for a minute, each flushed, while `kill` ended the running `usb_storage` twice, 18 s apart. `init` starts a new instance at once, and that one meets the stick wherever the last command stopped. *board*.

| What the new instance did first (bench release) | Kills under load | The stick answered |
|---|---|---|
| TEST UNIT READY; after 30 s without an answer the class's reset (request FFh) and the command again (202612310009) | 2 | 0: silent until the machine was restarted |
| The class's reset, CLEAR_FEATURE(ENDPOINT_HALT) of bulk IN and of bulk OUT, the host's data toggles begun again (202612310158) | 6 | 5, within 1 to 156 ms. Once it stayed silent for the 33 s until the next kill, whose instance found it by the same three requests |
| A reset of the port, the device addressed and configured again (202612310219) | 10 | 10, within 0.24 to 0.25 s |

In all runs but the first the files read back had no wrong byte, and with the last two ways a kill that the stick came back from cost the writer two refused calls and at most 4.7 s.

## What it says about the stick

- **The class's reset does not end the command it is at.** In the case that failed, 13 ms after the three requests had been accepted, the stick sent a packet longer than the 13 bytes of a command's status (completion code 3, Babble Detected, on endpoint 82h). That it was the old READ's data is a *guess* from the length and the moment. After it the stick answered nothing for 30 s, a second reset in full included. *board*.
- **A reset of the port does.** *board*, ten of ten.
- **The driver's reset is accepted all the same:** the stick refused none of the three requests. So their success says nothing about its state. *board*.

QEMU's `usb-storage` ends the old command at the class's reset, so a test on it passes with any of the three ways but none at all (000-DRV-0180). It is no evidence for a real stick.

## What follows for a driver

After a driver ended while it held a stick, or when a stick no longer answers, reset its port. Linux's `usb-storage` tries the port's reset first and the class's only if that fails. *Linux*. MIND Core does so since 000-DRV-0181 (`usb.wit` 1.8, `reset`).
