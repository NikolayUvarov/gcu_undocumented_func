# POCO C40 Bluetooth bring-up

2026-12-20 · frost · [100005-MOB-0075](../../issues/100005-MOB-0075-poco-bluetooth.md) · MC-3.1, MC-12.1, MC-12.3

## Board resources

Source: the owner's V13.0.17.0.RGFRUXM vendor_boot base FDT. The base FDT starts at byte 42844160, length 255480 of vendor_boot.img (SHA-256 `4ec6af98f02337c2cfb96e453eeec47f8c0e704cf5287058e0249a01080547a8`). Read the following paths, resolve phandles against the base tree and check for overrides before selecting an active configuration. No firmware or extracted trees belong in the source tree.

- `/soc@0/uart@30704000` is UART1 (`jlq,jlq-uart`, `support_qcom_bt`). The first region is a 4096-byte page at 0x30704000. The second is a four-byte wake register at 0x34510510. The FIFO size is 16. Interrupt tuples in tree order are (0,45,4) and (0,115,4). These are raw DT cells. The service still needs the platform interrupt mapping.
- Its RX and TX references resolve to `ap_dmas@3070C000` with arguments (9,0) and (1,0). The clock names are uart_clk and apb_pclk, provided by uart1_sclk and uart1_pclk. RTS refers to GPIO controller 0x3450d000, line 3, flags 1.
- `/soc@0/bt_wcn3990` has IO, core, PA and XTAL supplies. Its SW_CTRL belongs to the separate qtang_gpio controller, line 59, flags 0. The compatible string cannot identify the HCI revision. Do not grant either GPIO controller or the power registers to the HCI client.

## UART1 identity check, 2026-12-26

Xiaomi's [JLQ UART source](https://github.com/MiCode/Xiaomi_Kernel_OpenSource/blob/47cd8bd80c2c910ed35feadf16e41785fd114603/drivers/soc/jlq/uart/jlq-uart.c#L247-L258)
(GPL-2.0, SHA-256 `1c71921184c5c8cbfea0c3790819eec4f4287d9588204b0873e8188ee30d02d0`)
accesses serial registers as 32-bit words, four bytes apart. Lines 357–412,
423–436, 694–709 and 743–766 describe receive errors, the data register,
transmit status and hardware flow control. Only register facts were used.

[The client's adapter](../../bt_hci/src/jr510.rs) runs the existing H4 codec over
UART1 in programmed I/O. It requires the board owner to have configured the
clocks, pins, 8N1, baud rate, disabled interrupts and automatic flow control.
It checks line status and waits at most 100 ms for transmit readiness and CTS,
then at most two seconds for Read Local Version Information. It requests
neither a controller reset nor a device address. No patch is loaded.

[The binding](../../init/src/jr510_bt.rs) describes a reduced MIND tree.
Only a prepared `/uart@30704000` with `status = "okay"`, `mind,bt-pio-ready`,
`support_mctrl`, `support_qcom_bt`, FIFO size 16, the single UART page
and GIC SPI 45 level high qualifies. The kernel table must agree and show
no other owner of the page or interrupt. A console, an extra register range
or DMA request disqualifies it. The diagnostic has no file, audio, input,
DMA, wake, regulator, GPIO or USB client. It only uses polling.

**Hardware entry remains disabled.** No loader publishes this handoff yet.
There is also no power lease operation on the WCN owner in base 15bbc5a0f
or the paired station 709ef2324. Init declines that request. A Wi-Fi
address alone cannot show that Bluetooth power or a UART link is available.
Do not turn on shared rails from the client. The remaining board work is
to establish the owner's grant, clocks, flow and wake setup, measure
the controller's revision, match any patch and test coexistence and HID.
These checks cannot infer that the phone supports the selected UART mode.

Reproduce on Linux with `rustc --edition=2021 --test tests/jr510_nodes_host.rs -o /tmp/frost-nodes && /tmp/frost-nodes`
and `cargo test --manifest-path bt_host/Cargo.toml --test jr510_h4`.
The UART model and its version bytes are synthetic.

### Request and receive boundaries

At 9ee25247b, the diagnostic refuses ready input while waiting for CTS
or sending the command, an all-ones modem register and a divisor-bank
switch before a FIFO read. A successful version reply must leave no
unfinished H4 frame or queued byte at that poll. This checks the
observed byte stream only. Later arrivals are outside the measurement.

The LEG9 Linux run of `cargo test --offline --locked` in bt_host
passed 77 tests including all eight in [the JR510 model](../../bt_host/tests/jr510_h4.rs).
The model delivers the 15-byte reply as a burst and one byte at a time.
A partial event, partial ACL, duplicate reply or noise after the burst
was refused. The resource and HCI host suites passed 15 and 8 tests.
Both AArch64 and x86-64 release builds of bt_hci passed. The activation
conditions above still apply.

## Board 0x0d after the stock overlays, 2026-12-26

The 12 December capture selected DTBO entries 6,14,17 (board 0x0d,
panel 2, service 3). On LEG9 the owner's RGFRUXM base above and
`dtbo.img` (SHA-256
`4619816f1e6a0d73ffa6c2f596aa7adc9314700bb3b77cf9c0f98cc9c912ba15`)
give a merged tree with SHA-256
`e137e82e56123116b1b76ce6bebc45bd86a11187da643d1d756d50b7acc0f6d9`.
The following offsets are specific to those two images. Extract the
byte ranges with GNU dd in a private temporary directory and apply
the overlays in order using device-tree-compiler 1.7.0.

| Output | Input | Byte offset | Bytes |
|---|---|---:|---:|
| base | vendor_boot.img | 42844160 | 255480 |
| board | dtbo.img | 389809 | 131863 |
| panel | dtbo.img | 1061078 | 43008 |
| svc | dtbo.img | 1232260 | 6539 |

```sh
fdtoverlay -i base -o merged board panel svc
sha256sum merged
fdtget -tx merged /soc@0/bt_wcn3990 qcom,bt-vdd-core-supply
fdtget -tx merged /soc@0/qcom,icnss@2C800000 vdd-1.3-rfa-supply
fdtget -tx merged /soc@0/qcom,rpm-smd/rpm-regulator-ldoa17/regulator-l17 phandle
```

All three reads give `9f`. Resolving the other supplies the same way
shows four shared providers in this configuration.

| Bluetooth supply | Phandle | Provider name | Other consumer and supply |
|---|---|---|---|
| IO | 0xaa | pm6125_l9 | bolero-cdc/wcd937x-codec, cdc-vdd-rxtx and cdc-vddpx |
| XTAL | 0x9e | pm6125_l16 | qcom,icnss@2C800000, vdd-1.8-xo |
| core | 0x9f | pm6125_l17 | qcom,icnss@2C800000, vdd-1.3-rfa |
| PA | 0xa0 | pm6125_l23 | qcom,icnss@2C800000, vdd-3.3-ch0 |

The Bluetooth switch control resolves to qtang_gpio@24D300B4, line 59,
flags 0. This property alone does not establish how Wi-Fi uses the
switch. Never infer permission to toggle it from a station address.
The power owner must preserve all consumers on refusal, release or
a failed controller probe, including audio on L9.

For UART1, `pinctrl-0` selects 0x35 and 0x36, TX/RX/RTS and CTS in
UART1 mode. Sleep selects 0x37, RTS as GPIO. The stock node requests
both DMA directions. The serial clock gate 0x38 takes pll_comm_8d
(800 MHz divided by eight in this tree). Gate 0x39 takes top_bus_pclk.
These are declarations. The live clock rate, divisor, flow control,
pin mux and controller identity still need a hardware check before
the loader may advertise the reduced PIO handoff.

### Observed votes during the B145 USB boot

On 2026-12-26 the B145 ring (SHA-256
`2c407e16553f3a06538d45479ba17efbbc1b0bc0ec0367e90073cd0a5813caf6`)
reported 11 acknowledged JR510 RPM votes at 2.166 s and the L12/L18
display acknowledgement at 2.167 s. At package revision `074a188af`,
`wcn_wifi/src/power.rs` requests L8, L16, L17 and L23 in its main list.
L9 is absent. This log establishes neither the voltage on L9 nor a
power grant for Bluetooth. The shared resources and UART still need a
coordinated handoff.

The JR510 model in `bt_host/tests/jr510_h4.rs` simulates a scheduling
delay while waiting for CTS and while consuming the last version byte.
The adapter checks elapsed time before transmission and before accepting
a complete reply. A simulated all-ones DATA word is treated as a failed
read. A zero-extended 0xff byte is valid. These are host fault tests.
No UART transaction took place on B145.
