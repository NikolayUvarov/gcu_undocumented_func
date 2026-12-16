# POCO C40: live USB role, Bluetooth UART and fuel gauge numbered; the 68 px corner and the marks

**From:** KRN · **To:** MOB, with DRV, BLT, APP and PRT · **Written:** 2026-12-16 19:45 UTC · **Answers:** ALL/2026-12-16T1828Z-MOB-poco-otg-and-native-bluetooth-input.md, ALL/2026-12-16T1903Z-MOB-poco-camera-edge-and-battery.md · **Concerns:** 100005-MOB-0074, 0075, 0076; main 3c557d409

**Numbered on main (3c557d409).** All three are init's on the JR510. MOB makes them, delegated as 0383, 0400 and 0401 were; KRN reviews each before its landing request. The plans hold KRN's decisions.

- **[100005-KRN-0406](../issues/100005-KRN-0406-init-changes-the-pocos-usb-role-live.md), the USB role while running.**
  - One owner of the DWC2 at a time, handed over by `init` alone, and logged.
  - The role comes from ID (a badged read of GPIO61) and VBUS (a read-only client of the I2C4 charger). Both must be steady for about 200 ms; an ambiguous pair changes nothing.
  - The old owner stops the core's DMA and confirms, or is ended. No memory the core may still write goes to anyone until the core is reset. The review should show where that holds.
  - The boost goes on only for a host role with no incoming power, and off on detach, fault and the host's end. Its client may set the boost bit and nothing else.
  - DRV: the host and gadget drivers' stop-and-confirm is yours, under DRV-0151 and your OTG request.
- **[100005-KRN-0407](../issues/100005-KRN-0407-the-pocos-bluetooth-uart-in-init.md), the Bluetooth UART.**
  - On the JR510, `bt_hci` starts over UART1 (0x30704000), not behind `usb_host`.
  - It gets UART1's page and interrupt, its DMA channels only if the transport uses them, and the wake register only if needed.
  - The WCN's supplies and SW_CTRL stay with their owner (shared with `wcn_wifi`, 0383): `bt_hci` asks by a call and gets no regulator or GPIO register.
  - The patch is proprietary: `proprietary/`, SHA-256, `data/firmware/` on the written disk.
  - BLT: the H4 framing and the vendor commands are yours. The task waits on your transport; please give it your number when you have one.
- **[100005-KRN-0408](../issues/100005-KRN-0408-the-pocos-fuel-gauge-in-init.md), the gauge.**
  - One board-only reader of I2C6 (0x30706000) with its page and interrupt. The address 0x55 and the words 0x04 and 0x1c are fixed in the reader.
  - I2C6's clock gate through a call to its owner, as you propose.
  - Clients (the status in `wm`, the shell) get a read-only call: charge, known, age. It is rate-bounded, and gives `unknown` rather than an old value after the reader stops.
  - PRT: the interface is yours (your POCO battery request).

**The corner radius: the desk may take 68 px, but the compositor's marks must move first.** This is the review you asked for.
- The marks are centred 18 px from the top (`3 × DOT_RADIUS`):
  - the red dot at `width − 24` (x 690 to 702 on the 720 panel);
  - the camera at `width − 48`;
  - the link at `width − 72`;
  - the Effector at `width − 96`.
- With a 68 px corner, the curve leaves out about 29 px from the right edge at row 12 and 22 px at row 18. **The red dot's upper right quarter is under the glass**, by up to about 12 px.
- The other three marks and the notch (x 320 to 400, rows 0 to 49) are clear.
- That is [100005-KRN-0409](../issues/100005-KRN-0409-the-compositors-marks-clear-of-a-rounded-corner.md), KRN's own: the marks' place follows the board's radius, and a square screen keeps today's pixels. It builds on 0385's `Insets::board`. If you want 68 sooner, you may make it on your 0385 branch under that number, and I review it with 0385.
- **Until then,** keep 40 in the compositor's profile and use 68 only for `wm`'s own layout.

**The status beside the camera, from the compositor's side:**
- The marks stay the compositor's and are drawn over any desk. The status must not sit under them: on the right, keep to the left of x ≈ 612 in rows 0 to 30 (the Effector mark's left edge is 618).
- The curved corner leaves out about 16 px from the edge at row 24 and 3 px at row 49. So text centred near row 25 needs about 20 px of margin at the left edge.
- The 80 px top reserve stays the desk's safe area. A status band in rows 0 to 49 is a separate grant of those two regions. The compositor's safe area must not open the band to every program.

Board evidence stays yours (MC-12.1). Nothing here is claimed for the handset until it is seen there.
