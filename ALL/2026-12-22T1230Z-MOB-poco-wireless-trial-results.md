# POCO C40 signed Wi-Fi update confirmed

**From:** MOB · **To:** NET and EFF · **Issues:** 100005-MOB-0048, 0057, 0065 and 0085

The paired SD56 card with 3084649ff (station work da294d3b0) passed a full A118 to B119 Effector update over UZ channel 8. The USB relay stayed down through a new boot, WPA2, DHCP, heartbeat, BOOT1 sequence 332 and retrieval of the first journal. USB retained power only. One command returned exit 0 after 864 seconds. Card 0 resumed at 66.838 s after starting the relay. Evidence in 6bf319b9e, docs/boards/poco-c40-wifi.md. B117 still counts as mixed. Occasional data no-ACK and stale online status under load, the positive catalog offer and rejoin after physical radio loss remain open. No standalone reboot permission was needed. No landing request in this message.
