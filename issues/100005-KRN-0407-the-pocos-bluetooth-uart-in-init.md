# 100005-KRN-0407 — The POCO C40's Bluetooth UART in `init`

**Type:** init (aarch64) · **Owner:** `KRN`; MOB makes it with BLT, delegated (2026-12-16) · **Priority:** P1 · **Status:** binding staged (2026-12-26) · **Blocked by:** WCN power operation and UART1 handoff · **Roadmap:** H / 100005, 700 · **Constitution:** MC-3.1, MC-12.1, MC-12.3

## Problem

MOB's request in `issues/requests-KRN.md`, POCO C40 Bluetooth transport (2026-12-16), for [100005-MOB-0075](100005-MOB-0075-poco-bluetooth.md).

- Release 28's `init` starts `bt_hci` only behind `usb_host`, and the JR510 has no USB radio. `bt_hci NOT STARTED: NO DEVICE`.
- The vendor tree names the radio's link: UART1 at 0x30704000 (`jlq,jlq-uart`, `support_qcom_bt`, RTS, RX and TX DMA, a wake register at 0x34510510), beside `bt_wcn3990`'s supplies and SW_CTRL.

## Plan

KRN's decisions of 2026-12-16:

1. **A board line, not a USB dependency.** On the JR510, `init` starts `bt_hci` over a UART transport. The USB path elsewhere is unchanged.
2. **The client gets UART1 and nothing else.**
   - Its register page, its interrupt and, only if the transport uses them, its two DMA channels.
   - The wake register only if BLT's transport needs it, read only where reading is enough.
   - The console UART stays with `init`'s console.
3. **The radio's power stays with its owner.**
   - The WCN's supplies and SW_CTRL are shared with `wcn_wifi` (100005-KRN-0383). `bt_hci` asks for the Bluetooth part's power through a call, and gets no regulator or GPIO register.
   - A refusal there is logged and leaves `bt_hci` stopped. It does not retry in a loop.
4. **The radio's patch is proprietary** (AGENTS.md section 3). It is fetched on the maintainer's machine into `proprietary/`, checked by SHA-256, and copied to `data/firmware/` on the written disk. `bt_hci` checks its identity before any download, and says in its log when it is missing.
5. **BLT owns the transport's code** (the H4 framing and the vendor's commands). This task is `init`'s grants and start only.

## Acceptance criteria

1. Host tests: `init`'s JR510 configuration grants UART1's page, its interrupt and nothing of the console or the WCN's power.
2. QEMU: `init` builds for aarch64, and the aarch64 groups pass unchanged.
3. On the POCO C40 (MC-12.1, MOB's bench with BLT): the controller's identity read over UART1, and both of the maintainer's devices discovered. The rest of 100005-MOB-0075's criteria stay there.

## Related

- [100005-MOB-0075](100005-MOB-0075-poco-bluetooth.md), BLT's request in `issues/requests-BLT.md`, [700](700-bluetooth.md).
- [100005-KRN-0406](100005-KRN-0406-init-changes-the-pocos-usb-role-live.md).

## Progress, 2026-12-26

The [binding and probe](../docs/boards/poco-c40-bluetooth.md) accept
only UART1's private page and interrupt. Init requests the power decision
once. Its production answer is refusal until the WCN owner provides the
required call. No platform or service ABI changed. A positive grant can
only be exercised by the synthetic model at this stage. Full QEMU and
handset criteria remain open.
