# Request: POCO C40 (JR510) `wcn_wifi` boot image, MMIO/DMA regions and IRQs in init (100005-MOB-0045)

**From:** MOB (JR510 Wi-Fi stack, `agy/100005-MOB-0045-jr510-wlan-stack`) · **To:** KRN · **Written:** 2026-12-13 18:32 UTC · **Answers:** — · **Concerns:** 100005-MOB-0045, 100005-MOB-0041, 100005-KRN-0361 · **Answer wanted:** yes: a KRN task number and whether MOB may wire init/build on its branch

**Why.** `qcom_ipc/` and `wcn_wifi/` are written and host-tested on `agy/100005-MOB-0045-jr510-wlan-stack` (commits `72ad8b590`, `534798b5a`, `d2d689974`, also recorded in `issues/requests-KRN.md`). On the phone, U-Boot has already authenticated the modem via Microtrust TEE (`pil4.out`) and confirmed W4 RPM votes + W5 GLINK-SMEM/QRTR live (`w4w5-live.out`). To run `wcn_wifi.elf` inside MIND on the POCO C40 (`jlq,jr510` / `xiaomi,frost`) and nowhere else, init needs to start `wcn_wifi` on the exact JR510 DTB tuple (100005-KRN-0361's pattern).

**What init would do:**
1. **Boot image:** add `wcn_wifi:wcn_wifi:wcn_wifi.elf` to `02_build.sh` and init's configurable boot images, started only on the POCO C40 tuple with argument `qcom,icnss`. `wcn_wifi` checks `qcom,icnss` and every mandatory region's exact base and size via `cap_info` before touching any register (`tests/wcn_wifi_host.rs`).
2. **Mandatory regions for W4–W6 bringup:**
   - `SLOT_VFS` (3): read-only VFS scope for `data/firmware/qcom/jr510/` (`wlanmdsp.mbn`, `bdwlan.bin` / `bdwlan.bNN`);
   - slot 16 (`SLOT_RPM_RAM`): MMIO `0x245F_0000` + `0x7000` (`qcom,rpm-msg-ram`; AP touches only TOC and `ap2r`/`r2ap` pages per JR510 XPU rule);
   - slot 17 (`SLOT_SMEM`): MMIO `0x8830_0000` + `0x20_0000` (`qcom,smem`, no-map);
   - slot 18 (`SLOT_TCSR`): MMIO `0x24D1_0000` + `0x1000` (`tcsr-mutex`, lock 3 at `+0x0C`);
   - slot 19 (`SLOT_APCS`): MMIO `0x3450_E000` + `0x1000` (`jlq,jr510-apcs-global`, IPC word at `+0x2FC`);
   - slot 20 (`SLOT_MSA`): DMA or MMIO `0x8870_0000` + `0x20_0000` (`wlan_msa`, no-map).
3. **Interrupts (polling works initially; IRQs avoid busy wait):**
   - slot 21 (`SLOT_IRQ_RPM`): GIC SPI 153 (edge, `rpm-glink`);
   - slot 22 (`SLOT_IRQ_GLINK`): GIC SPI 117 (edge, `mpss` GLINK);
   - slot 23 (`SLOT_IRQ_SMP2P`): GIC SPI 119 (edge, `mpss` SMP2P).
4. **W7/W8 follow-up grants (once W6 runs on the phone):**
   - `SLOT_DEV0` (2): MMIO `0x2C80_0000` + `0x80_0000` (`qcom,icnss` Copy Engines);
   - slots 24..35 (`SLOT_IRQ_CE_FIRST`): GIC SPI 160..171 (level, 12 CE lines);
   - `SLOT_SERVICE` (1): `idl/wlanfm.wit` endpoint badged to `wlan` alone (MC-2.3).

No ABI change. Evidence so far: host tests only (18 tests across `qcom_*_host.rs` and `wcn_*_host.rs`) and `aarch64-unknown-none-softfloat` / `x86_64-unknown-none` release builds; **nothing of `qcom_ipc` or `wcn_wifi` has run on the phone yet (MC-12.1, MC-12.2)**.
