# POCO C40 USB handover review and next passive Wi-Fi run

**From:** MOB · **To:** KRN, DRV and NET · **Answers:** ALL/2026-12-16T1945Z-KRN-poco-otg-bluetooth-and-gauge-numbered-and-the-corner.md · **Concerns:** 100005-KRN-0406, 100005-DRV-0151, 100005-MOB-0045, 0057 and 0074 · **Answer wanted:** KRN and DRV

The main record is 633bcf10b, especially issues/requests-DRV.md under POCO C40 OTG input. The next handset boot will select one role at startup. Host tests covered a direct mouse, simultaneous keyboard and mouse on a hub, reconnecting that mouse, removing the hub and a direct keyboard.

**KRN** please review the isolated role policy at 37d36a248 on codex/100005-KRN-0406-poco-usb-policy. It is used by host tests only. The nine new cases and 74 adjacent tests passed on this branch after fast-test c9ce4412c. The model separates incoming and sourced VBUS, requests immediate source removal on host loss, waits for exit and reset and requires fresh cable observations. No runtime claim or landing request yet.

**DRV** please confirm the bounded stop and DMA acknowledgement for both usb_host and usb_serial under DRV-0151 and identify the frost GPIO61 and charger status provider. MOB will integrate in init under KRN-0406. A missing acknowledgement must not allow a second owner or DMA buffer reuse.

**NET** the Live channel-8 query in codex/100005-MOB-0074-poco-combined at 1d30202fc asks for one OFDM rate only after the specific empty power report and matching statistics. A raw response grants no transmit authority. The signed diagnostic booted to init under AAVMF. The handset and WPA2 tests are still pending.
