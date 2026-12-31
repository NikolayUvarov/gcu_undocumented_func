# 700-BLT-0018 — `bt_hci` starts over when its USB controller, or its endpoint, is gone

**Type:** service (`bt_hci`, `bt_host`) · **Owner:** `BLT` · **Priority:** P2 · **Status:** in progress (2026-12-30: made and host-tested) · **Blocked by:** — · **Main task:** [700](700-bluetooth.md) · **Constitution:** MC-6.1, MC-6.5, MC-12.1

## Problem

Found on 2026-12-30 by reading, with [000-DRV-0177](../issues-done/000-DRV-0177-a-polled-endpoint-that-failed-on-the-older-hosts.done). `bt_hci` polls its controller through `usb_host`. When a packet of that poll is lost three times, `usb_host` answers that the endpoint is gone, and `bt_hci` said `THE CONTROLLER IS GONE: STOPPED` and slept for good. A burst of noise on the bus ended Bluetooth until the machine was restarted: the paired keyboard, trackpad and headphones with it.

`bt_hci` cannot simply go on polling: events were lost, so its picture of the links and of the controller's buffers is no longer true.

## What was done

- `bt_host`'s driver tells a gone controller (`Next::Gone`) from a stop (`Next::Idle`).
- `bt_hci`, when it is gone: lets go the keys and buttons its devices held, gives the audio sink and the USB interface back, and ends. `init` starts it again within its restart budget. It claims the controller, resets it and brings its links up as at boot; the pairing keys are in `data/bluetooth`.
- A controller that is really unplugged is not found again within the claim's time, and `bt_hci` sleeps as before. One that keeps failing meets `init`'s budget and its growing pauses.

## Acceptance criteria

- [x] A host test: a controller gone in the middle of its work ends the loop with `Next::Gone` (`bt_host/tests/driver.rs`, `a_controller_gone_is_told_from_a_stop`).
- [x] `bt_hci` builds for both architectures with no warnings.
- [ ] The QEMU suites that start `bt_hci` (it finds no controller there) and all host tests.
- [ ] A real controller: the endpoint fails, `bt_hci` is started again, and a paired device comes back.

**Not covered:** a failure during the bring-up itself still ends in sleep (`BRING-UP STOPPED`), and so do 50 failed polls in a row with the endpoint alive.

## Related

[000-DRV-0177](../issues-done/000-DRV-0177-a-polled-endpoint-that-failed-on-the-older-hosts.done), [213-DRV-0131](213-DRV-0131-a-failed-polled-endpoint-is-polled-again-for-its-next-owner.md), [700-BLT-0005](700-BLT-0005-connections-carry-data.md).
