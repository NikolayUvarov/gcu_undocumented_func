# 100004-KRN-0322 — Key codes for volume up, volume down and mute (ABI 44)

**Type:** ABI · **Owner:** `KRN` · **Priority:** P3 · **Status:** in progress (2026-12-02: made; it lands with 0321's ABI 44) · **Blocked by:** — · **Main task:** [100004](100004-two-allwinner-boards-before-the-phone.md), for DRV's [100004-DRV-0124](100004-DRV-0124-the-h5s-ir-receiver.md) · **Constitution:** MC-11.1, MC-12.4

## Problem

DRV-0124's `sunxi_ir` decodes a remote's volume and mute keys, but the input path has no key code for them. They are logged and not sent. DRV proposed codes 34, 35 and 36, after `KEY_PRINT_SCREEN` 33.

## Plan

- **`common/abi.rs`:** `KEY_VOLUME_UP` 34, `KEY_VOLUME_DOWN` 35 and `KEY_MUTE` 36, in the same step as 100004-KRN-0321's `PLATFORM_SCREEN_DMA`, so that the ABI moves once (ABI 44).
- **The kernel** routes them as any key: it checks no key's code, and only `KEY_POINTER` goes to the tasks that asked for it.
- **Who uses them** is not in this task:
  - `sunxi_ir` sends them (DRV's);
  - `usb_hid` could send a keyboard's consumer keys (DRV's);
  - a holder of `audio.wit`'s `set-volume` acts on them (the shell, or `wm` through `INPUT_LISTEN`).

## Acceptance criteria

- [x] Host test `keys_host`: the three codes follow `KEY_PRINT_SCREEN`, belong to no other key, and round-trip through an event word.
- [ ] Landed with ABI 44.

## Related

- 100004-KRN-0321: ABI 44. 000-KRN-0149: `KEY_PRINT_SCREEN`, ABI 15.
