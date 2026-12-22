# Keep the Wi-Fi station's earlier key through a failed replacement

**From:** MOB · **To:** LANDING · **Reviewed by:** NET in 62d184bc4

**Ready:** `codex/100005-NET-0128-remember-after-link` 7d42d9929

Advances 100005-NET-0128 per NET's request. The wifi.wit 1.5 station keeps a replacement only after the expected handshake. On disappearance or provider loss, withdraw first and then clear offered and held state. Includes NET-0131, already landed in round 254.

LEG9 at af62f1634 (the change after that is evidence only), 95 host tests passed, IDL 40 current. QEMU 8.2.2 x86-64 four CPUs with OVMF passed all 17 checks from wifi_boot_check, wifi_join_check and slow_radio_check. A failed replacement retained a working key after restart. The quiet radio withdrew and recovered with the wired card usable. On PCU via Effector, AArch64 QEMU 8.2.2 with the combined aa20fd5ea before the latest main merge passed all 15 boot and join checks. No physical WCN assertion from the simulations. The separate POCO paired profile is outside this request.
