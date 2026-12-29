# POCO C40 frost BOE peripherals

2026-12-29, [100005-MOB-0096](../../issues/100005-MOB-0096-poco-peripherals.md).
These are local observations of one owner's MIUI V13.0.17.0.RGFRUXM
images for board 0x0d, panel 2, service 3. Do not redistribute the images,
extracted trees or calibration. No probe here writes a device register.

## Reconstruct the board description

Use the owner's vendor_boot.img (SHA-256
`4ec6af98f02337c2cfb96e453eeec47f8c0e704cf5287058e0249a01080547a8`)
and dtbo.img
(`4619816f1e6a0d73ffa6c2f596aa7adc9314700bb3b77cf9c0f98cc9c912ba15`).
In a private scratch directory, set ROM to the directory of these
images. The offsets are specific to these hashes. The slot capture
selected overlays 6, 14 and 17 in that order.

```sh
dd if="$ROM/vendor_boot.img" of=base iflag=skip_bytes,count_bytes skip=42844160 count=255480
dd if="$ROM/dtbo.img" of=board iflag=skip_bytes,count_bytes skip=389809 count=131863
dd if="$ROM/dtbo.img" of=panel iflag=skip_bytes,count_bytes skip=1061078 count=43008
dd if="$ROM/dtbo.img" of=svc iflag=skip_bytes,count_bytes skip=1232260 count=6539
fdtoverlay -i base -o merged board panel svc
sha256sum merged
fdtget -l merged /soc@0
fdtget -tx merged /soc@0/galcore@30300000 reg /soc@0/vipcore@30300000 reg
fdtget -tx merged /soc@0/vipcore@30300000 npu-priv-mem /reserved-memory/npu_reserved@0x98300000 phandle
dtc -q -I dtb -O dts merged -o owner.dts
```

LEG9 produced SHA-256
`e137e82e56123116b1b76ce6bebc45bd86a11187da643d1d756d50b7acc0f6d9`.
Resolve each supply or memory reference by matching its numeric phandle.
A declaration does not establish the silicon fitted or a MIND grant.

## Resources under /soc@0

| Function | Observation in the merged tree | Consequence for bringing it up |
|---|---|---|
| NPU | galcore and vipcore both enabled, reg 0x30300000 length 0x1000, interrupt cells 0 6 4. Clock lists 85 86 87 and 86 85 87 in hex. | Treat as one resource. Refuse simultaneous bindings. Resolve clocks by name. |
| NPU memory | vipcore npu-priv-mem resolves through 0x88 to 0x98300000 length 0x500000. Its supply resolves to PM6125 smpa3. The OPP table lists seven points from 100 to 800 MHz. | Check the reservation in the actual handoff and isolate DMA before use. OPP entries alone give no active frequency. |
| Graphics | gpu@30400000 is Mali-G52 Bifrost. display@30600000 is Mali-D32 with DW MIPI-DSI at 30620000. | Preserve current scanout during the first offscreen render. |
| Video | mali-v500@30500000 with interrupt cells 0 4 4. | Separate decode, camera capture and display checks. |
| Cameras | qcom,cci0 has qcom,cam-sensor0 through 2. Three CSIPHY nodes and CSID530 at 25c6e000, 25c75000 and 25c7c000. | Establish power order, lane map and actual sensor identity before capturing. The node count alone identifies no lens. |
| Sound | bolero-cdc has WCD937x codec and RX/TX SoundWire slaves. The standalone PCM I2S nodes at 340e8000 and 340e9000 have status disable. | Resolve the DSP route and L9 shared with Bluetooth before enabling sound. |
| Power | SH366101 on I2C6 at 0x55. I2C4 declares SGM4154xad at 0x3b and SD7601ad at 0x6b. RTC under PM6125. | Read charge separately from charger control. The two possible chargers require identity checks. |

## Handset and host evidence

See the [A146 and B147 rings](poco-c40-journal.md#a146-and-b147-on-the-replacement-2026-12-29).
On A146 the accelerometer service reported DesignWare I2C5 at 400 kHz,
SC7A20 at 0x18 with ID 0x11 at 4.061 s, then -17, -56, 984 mg at
4.399 s. PM6125 PON returned 65. Init reported no device for battery,
audio_gw, usb_host, usb_hid and bt_hci. This was the PC cable case.
The [dedicated gauge](../../issues/100005-KRN-0408-the-pocos-fuel-gauge-in-init.md)
remains separate from the loader's charge screen.

At 0bf8fb3dd on LEG9, build each tests/NAME_host.rs with
`rustc --edition=2021 --test` and run the resulting host binary.
There were 27 wifi and 5 wifijoin cases, including local visibility and
editing after a failed saved join. The 93 wm cases included the
on-screen arrows, launcher and a minute of simulated sleep without
advancing the reef. Also passed 9 poco_touch_wm, 59 aquarium,
15 jr510_accel, 9 battery, 5 panel_turn and 4 panel_grid cases.
These runs do not measure power, touch latency or sensor orientation
on an active phone. A screen cutout and both landscape directions
still require a physical check.

## Cable control and remaining hardware checks

The A146 control ring captured at 10:18:22 Tashkent on 2026-12-29
(SHA-256 `225245eccad2cf33db5614c2cc1275c30b7622d051b66430b95895c8c3e46735`)
covered 39 complete passive GPIO61 windows through 1,175,076 ms uptime.
The windows reported 11,528 high samples, zero low, output, unstable
or gap reports. This is a partial trace with the PC cable present.
It does not establish an OTG role. The 18 observer tests at c9d2939ce
exercise missing, mixed and incomplete evidence. Before sourcing VBUS
compare an empty port and each orientation of a passive adapter.
Verify keyboard and mouse separately and behind a hub only once the
role and disconnect path are established.

At 3d7f37de0 on LEG9, 80 bt_host cases passed, including the synthetic
JR510 H4 transport, as did 15 jr510_nodes, 12 jr510_usb_role,
11 spmi_pmic and 9 pmic_keys host cases. In the board tree WCD937x
shares PM6125 L9 with Bluetooth. ICNSS shares L16, L17 and L23.
The A146 WCN log acknowledged 11 votes at 2.192 s, which does not
establish the Bluetooth IO supply. Keep the UART client inactive until
the power and pin owners grant it. There is no physical HCI identity,
keyboard, mouse or coexistence result from this run.

A148 (paired 2fc7aeb51) still reported no device for usb_host,
usb_hid, battery, audio_gw and bt_hci. The SC7A20 returned 5, -44,
980 mg at 2.156 s. The charge word tests under KRN-0408 at 82e22c5cf
were on a separate host model. Do not present them as a running battery
service. The mobile desktop still needs real touch input, manual
screen-off and orientation changes on this release.
