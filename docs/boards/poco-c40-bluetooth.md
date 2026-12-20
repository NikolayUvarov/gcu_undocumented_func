# POCO C40 Bluetooth bring-up

2026-12-20 · frost · [100005-MOB-0075](../../issues/100005-MOB-0075-poco-bluetooth.md) · MC-3.1, MC-12.1, MC-12.3

## Board resources

Source: the owner's V13.0.17.0.RGFRUXM vendor_boot base FDT. Use the [local hash and offset](poco-c40-usb-id.md#reproduce-the-table-offline). Read the following paths, resolve phandles against the base tree and check for overrides before selecting an active configuration. No firmware or extracted trees belong in the source tree.

- `/soc@0/uart@30704000` is UART1 (`jlq,jlq-uart`, `support_qcom_bt`). The first region is a 4096-byte page at 0x30704000. The second is a four-byte wake register at 0x34510510. The FIFO size is 16. Interrupt tuples in tree order are (0,45,4) and (0,115,4). These are raw DT cells. The service still needs the platform interrupt mapping.
- Its RX and TX references resolve to `ap_dmas@3070C000` with arguments (9,0) and (1,0). The clock names are uart_clk and apb_pclk, provided by uart1_sclk and uart1_pclk. RTS refers to GPIO controller 0x3450d000, line 3, flags 1.
- `/soc@0/bt_wcn3990` has IO, core, PA and XTAL supplies. Its SW_CTRL belongs to the separate qtang_gpio controller, line 59, flags 0. The compatible string cannot identify the HCI revision. Do not grant either GPIO controller or the power registers to the HCI client.

## Missing link in MIND

At main 519cd5bc5, [bt_hci](../../bt_hci/src/main.rs) has the H4 path from 441578774. It requires the argument `uart` and a console byte channel in SLOT_DEV0. [init](../../init/src/main.rs) still requires a running usb_host when granting that slot to bt_hci. The secondary console path there is for H5. Granting UART1 MMIO directly in SLOT_DEV0 would fail the H4 capability check.

For [KRN-0407](../../issues/100005-KRN-0407-the-pocos-bluetooth-uart-in-init.md), agree on the owner of JR510 UART1 and adapt it to the H4 byte channel with appropriate flow control, or agree a distinct board transport with BLT. Preserve the system console. Refuse startup if shared WCN power is unavailable. Before enabling the client, test missing resources and the power refusal, then obtain a controller identity, match the board patch and verify Wi-Fi remains usable. No Bluetooth discovery, pairing or HID result on the handset is established here.
