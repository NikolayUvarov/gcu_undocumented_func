# Phone selection history and recommendations for MIND Core (simple to high-NPU)

**Scope & honesty (MC-12.1, MC-12.3):** This note records the project's phone selection history (2026-10-25 to 2026-12-16) and engineering recommendations for future hardware purchases. Only the bench machines explicitly marked as **verified in MIND Core** (Orange Pi boards, X-Prime A15 Max, POCO C40) have hardware evidence in this repository. All unacquired phones below are **survey findings and plans, not guarantees**; every item must be verified on a real unit before a platform profile claims it.

---

## 1. History of phone and mobile stand-in choices

| Date | Device / Platform | Role in MIND Core | Outcome / Lessons |
|---|---|---|---|
| **2026-10-25** | **PinePhone** (Allwinner A64, 4×A53, 2–3 GiB, Tow-Boot UEFI) | Initial target in [100000](../issues/100000-a-phone-the-pinephone-first.md) | Cleanest open boot (microSD first, UEFI + DTB, UART in headphone jack, USB Quectel modem, physical kill switches). Limits: no IOMMU, slow CPU, 2–3 GiB RAM, no NPU. Also surveyed QCM6490 (Fairphone 5 / SHIFTphone 8) as second step, SDM845 (OnePlus 6/6T, Poco F1), and Liberux NEXX (RK3588S, shipping unconfirmed). |
| **2026-11-10** | **Orange Pi Zero Plus 2 (H5)** & **Orange Pi Zero 3 (H618)** | Allwinner stand-ins ([100004](../issues/README.md)) | Proved AArch64 U-Boot UEFI, HDMI, Ethernet, Wi-Fi (`bcm_fmac`), I2C/PMIC, SPI NOR, USB hubs, watchdog, thermal (`sunxi_ths`), and Effector OTA updates. |
| **2026-12** | **X-Prime A15 Max** (MediaTek MT6737M tablet) | Mobile-UI test stand ([100005](../issues/100005-the-x-prime-a15-max-tablet-a-mobile-ui-test-stand.md)) | Proved chainloading AArch64 U-Boot (`tools/mt6737_uboot/`) + simplefb over a vendor MediaTek LK bootloader (`100005-MOB-0026`). |
| **2026-12** | **POCO C40** (Xiaomi `frost`, JLQ JR510, 4 GiB, eMMC + microSD) | First real Android phone bring-up stand ([100005-MOB-0041..0047](../issues/README.md)) | **Verified in MIND Core:** U-Boot chainload from `boot_a`, `wm` + aquarium + `nvt_ts` touch + `spmi_pmic`/`pmic_keys`, microSD (`100005-DRV-0146`), DWC2 USB gadget MIND Link (`100005-DRV-0152`), DW I2C5 + Silan SC7A20 accel (`100005-MOB-0046`), and **live Qualcomm-derived modem + WCN3990 Wi-Fi bring-up without Linux** through Soter TEE, PIL auth, 9 RPM votes, SMEM/SMP2P/GLINK/QRTR/RMTFS/TFTP (`wlanmdsp.mbn`), and `WLFW FW_READY_IND` (`100005-MOB-0041/0042`). Built reusable `qcom_ipc/`, `wcn_wifi/`, and `telephony/` crates (`0045`, `0047`). Limit: entry-level SoC with no high-TOPS NPU. |
| **2026-12-16** | **Redmi 15C** (4G `dew` Helio G81-Ultra MT6769 / 5G `tornado` Dimensity 6300 MT6835) | Evaluated at maintainer's question | **Not recommended as a next phone:** HyperOS bootloader unlock quotas + 72 h wait; MediaTek `conninfra`/`wlan_drv_gen4m` Wi-Fi and CCCI modem share nothing with MIND Core's Qualcomm `qcom_ipc` stack; closed MediaTek APU; 5G variant also uses UFS 2.2. |
| **2026-12-16** | **NPU-capable phones** (Fairphone 5, SHIFTphone 8, OnePlus 8T / 11 / 12 / 13 / 15) | Evaluated for running a local AI / LLM ("Culture Mind") in MIND Core | Identified Qualcomm Snapdragon Hexagon cDSP/HTP (+ open Adreno GPU compute) as the strongest architecture due to `qcom_ipc` reuse, open FastRPC over GLINK, LLVM upstream `hexagon` (HVX) backend, and `Unsigned PD` support on supported generations. Detailed tiered ladder below. |

---

## 2. Technical criteria that decide whether a phone works for MIND Core + NPU

1. **Bootloader unlock & recovery (EDL):**
   - Must unlock cleanly via standard `fastboot flashing unlock` / `fastboot oem unlock` without regional quotas or account-approval gates.
   - Offline recovery (microSD-first boot, or unauthenticated EDL like older OnePlus `MSMDownloadTool`) greatly lowers bring-up risk; phones with authenticated-only EDL + anti-rollback require strict anti-brick rules (`boot_a`/`vendor_boot_a`/`dtbo_a` only, never `set_active`, never touching XBL/ABL/TZ/RPM/vbmeta).
2. **Mainline Linux & UEFI/U-Boot maturity:**
   - MIND Core's AArch64 bootloader is a UEFI application consuming a device tree (DTB) and GOP framebuffer.
   - Platforms with upstream U-Boot (`qcom_defconfig`, Tow-Boot) or UEFI chainloaders (`Mu-Silicium`) and mainline DTB documentation cut bring-up time from months to weeks.
3. **Storage & microSD:**
   - MIND Core has SD/eMMC (SDHCI/MMC) drivers, **no UFS driver yet** (as of 2026-12-16). Phones with **microSD** can boot and store data immediately; UFS-only flagships initially boot from RAM/`vendor_boot` (as on POCO C40) until a UFS driver is written.
4. **Radio & IPC reuse:**
   - Qualcomm Snapdragon platforms reuse MIND Core's `qcom_ipc` (`SMEM`, `GLINK`, `SMP2P`, `QRTR`, `QMI`, `RPM`, `TFTP`, `rmtfs`).
   - Note Wi-Fi generation split: older/mid-range integrated radios (WCN3990 / SNOC) match `wcn_wifi` closely, whereas flagship Wi-Fi 6E/7 chips (`WCN7850` / FastConnect 7900, `ath12k`) sit behind **PCIe + MHI**, requiring PCIe RC + MHI support in MIND Core.
5. **NPU programmability without Android / closed SDKs:**
   - **Qualcomm Hexagon cDSP / HTP:** kernel transport is open (`drivers/misc/fastrpc.c` over GLINK), **LLVM has an official upstream `hexagon` (HVX) backend**, and generations with **Unsigned PD** enabled in OEM cDSP firmware allow executing custom compiled Hexagon code without Qualcomm's closed QNN userspace stack (vendor cDSP firmware stays in `proprietary/`). Open-source **Adreno GPU compute** (`Freedreno`/`Turnip`) provides a second, register-documented compute path.
   - **LLM token-generation reality:** on mobile phones, autoregressive LLM generation (`tg`) is bounded primarily by **LPDDR5X memory bandwidth** (~67–100 GB/s) and **RAM capacity** (16 GB strongly preferred for 7B–8B quantized models alongside the OS), while prompt processing (`pp`) and vision/speech scale with NPU TOPS.

---

## 3. Recommended phones: tiered ladder from simplest to most advanced

### Tier 0 — Simplest open boot & proven bench (no real NPU)
- **PinePhone** (Allwinner A64, 2–3 GiB, microSD, Tow-Boot UEFI, headphone-jack UART, USB modem, kill switches): easiest hardware to boot and impossible to brick via microSD; too weak for local LLM/NPU work.
- **POCO C40** (JLQ JR510, 4 GiB, microSD): **already our active phone bench** with `wm`, touch, I2C5 accel, and W1–W6 Wi-Fi/modem proven. Finish Stage 1–4 here before porting a second phone unless NPU work must start in parallel.

### Tier 1 — Easiest phone with a real NPU + microSD + industrial mainline
- **Fairphone 5** *(or **SHIFTphone 8**, same SoC family)*
  - **SoC / NPU:** Qualcomm **QCM6490** (industrial SC7280 derivative), **Hexagon 770 (v68, ~12 INT8 TOPS)** + Adreno 643, 8 GB RAM, UFS 2.2 + **microSD**.
  - **Why pick:** Same SoC as Qualcomm RB3 Gen 2 devkit; strong mainline Linux and upstream U-Boot (`qcom_defconfig`) support; official unlock without quotas; **microSD slot** removes UFS as a day-1 blocker; strong community track record for FastRPC / `Unsigned PD`.
  - **Limit:** ~12 TOPS and 8 GB RAM are modest for large LLMs (suited for small 1B–3B models, ASR/TTS, vision). Higher purchase price than used flagships.

### Tier 2 — Best low-cost, low-risk NPU bench with offline unbrick
- **OnePlus 8T (`kebab`)** — *strictly original EU/Global variant, **NOT** carrier T-Mobile*
  - **SoC / NPU:** Qualcomm **Snapdragon 865 (`sm8250`)**, **Hexagon 698 (v66, HVX + HTA, ~15 INT8 TOPS)** + Adreno 650, **8–12 GB RAM**, UFS 3.1 (no microSD).
  - **Why pick:** Cheap and easy to source second-hand; simple `fastboot oem unlock`; mature mainline **U-Boot (`qcom_defconfig`)** and postmarketOS reference port; **free offline EDL unbrick (`MSMDownloadTool`)**, making low-level experimentation safe.
  - **Limit:** No microSD (RAM/`vendor_boot` first, then UFS driver); ~15 TOPS is still light for heavier modern LLMs.

### Tier 3 — Sweet spot for a strong "Culture Mind" NPU + realistic bring-up
- **OnePlus 12 (`waffle`)** — *strictly original Global/EU **16 GB** (`CPH2581`/`CPH2583`), **NOT** flashed CN `PJD110`*
  - **SoC / NPU:** Qualcomm **Snapdragon 8 Gen 3 (`SM8650`)**, **Hexagon v75 (~73 INT8 TOPS)** + Adreno 750 (well-supported open `Turnip` compute), **16 GB LPDDR5X (~76.8 GB/s)**, UFS 4.0 (no microSD).
  - **Why pick (best overall NPU recommendation as of 2026-12-16):**
    - Nearly 5× the NPU throughput of Tier 1/2 and a reference target for open-source `llama.cpp` Hexagon HTP (`--device HTP0`, `Q4_0`/`IQ4_NL`/`MXFP4`) running 7B–8B models locally.
    - Early mainline Linux diagnostic bring-up is already documented on `waffle` (USB CDC ACM console, UFS, Wi-Fi `WCN7850`/`ath12k`, SSH), avoiding the brand-new Oryon/Adreno 8xx unknowns of later chips.
    - Original Global (OxygenOS) unlocks via standard `fastboot flashing unlock`.
  - **Limits:** No microSD (needs UFS driver eventually); Wi-Fi `WCN7850` requires PCIe + MHI + `ath12k`; no free offline EDL unbrick (strict anti-brick flashing rules mandatory).
- *Cheaper Tier 3 alternative:* **OnePlus 11** (Global 16 GB, Snapdragon 8 Gen 2 / `SM8550`, Hexagon **v73 ~30–40 TOPS**, ~67–77 GB/s) — baseline viable LLM HTP generation, though OnePlus 11 specifically has less mainline device-port documentation than OnePlus 12 (`waffle`) / 12R (`aston`).

### Tier 4 — Maximum NPU flagship / bleeding-edge bring-up
- **OnePlus 13 (`dodge`)** — *original Global **16 GB***
  - **SoC / NPU:** **Snapdragon 8 Elite (`SM8750`)**, **Hexagon v79 (~80+ INT8 TOPS)**, ~80–100 GB/s LPDDR5X, Adreno 830, UFS 4.0.
  - **Status:** Higher memory bandwidth (faster LLM token generation) and early **UEFI (`Mu-Silicium` / `Mu-dodge.img`)** experiments via `fastboot boot`, which aligns well with MIND Core's UEFI boot path. However, Oryon CPU + Adreno 830 mainline support is still pre-alpha.
- **OnePlus 15 (`oneplus-infiniti`)** — *original Global **16 GB** (OxygenOS 16); avoid CN ColorOS 16 / reflashed CN units*
  - **SoC / NPU:** **Snapdragon 8 Elite Gen 5 (`SM8850-AC` / `kaanapali`)**, next-gen Hexagon HTP, Oryon V3, Adreno 840, 12–16 GB LPDDR5X, UFS 4.1, 7300 mAh, FastConnect 7900 Wi-Fi 7 + OnePlus G2 network chip.
  - **Status:** Maximum raw hardware headroom, but **highest bring-up cost and risk**: earliest-stage mainline (`kaanapali` / `oneplus-infiniti` testing), new PCIe/MHI Wi-Fi 7 + G2 chip, UFS 4.1 only, no free offline EDL, and strict Deep Testing unlock blocks on CN/converted units.

### Special mention — Fully open-source NPU (non-Qualcomm)
- **Liberux NEXX** (Rockchip **RK3588S**, 8 GB, ~6 TOPS NPU) — noted in [100000](../issues/100000-a-phone-the-pinephone-first.md): Rockchip's NPU has a **100% open-source mainline kernel (`accel/rocket`) and Mesa userspace driver** (no proprietary runtime blobs). Treat as **unverified/watchlist** until commercial shipping and hardware availability are confirmed; also limited to ~6 TOPS / 8 GB RAM compared to Snapdragon 8 Gen 3. (On non-phone boards, MIND Core already has open Vivante VIP9000NANODI NPU work on Orange Pi 4 Pro A733: [09-npu-vivante-nn-jobs.md](09-npu-vivante-nn-jobs.md).)

---

## 4. Devices and platforms to avoid (negative findings)

| Platform / Brand | Why avoided for MIND Core + NPU |
|---|---|
| **Google Pixel 6–9** (Google Tensor) | Excellent bootloader unlock, but **EdgeTPU driver is closed and out-of-tree** with no public documentation — NPU is effectively unusable from an independent OS. |
| **MediaTek Helio / Dimensity** (incl. **Redmi 15C** 4G/5G, FuriLabs FLX1/FLX1s, Volla, Jolla Phone 2026) | Closed APU (MDLA/MVPU), closed `conninfra` + `wlan_drv_gen4m` Wi-Fi stack (no mainline driver), CCCI modem (zero reuse of `qcom_ipc`), weak mainline U-Boot support. |
| **New Xiaomi / Redmi / POCO on HyperOS** | Restrictive Xiaomi Community unlock quotas + 72 h wait; mainland China SKUs practically un-unlockable officially. |
| **Samsung** (Exynos / US Snapdragon) & **Huawei / Honor** (Kirin) | Locked bootloaders or closed, undocumented NPU/modem stacks. |
| **Carrier-locked or CN-converted OnePlus** (e.g. T-Mobile 8T; CN `PJD110` / ColorOS 16 flashed to Global) | Fastboot unlock restrictions, Deep Testing gates, or missing modem/region bands. |

---

## 5. Pre-purchase & Day-1 verification checklist (MC-12.1, MC-12.3)

Before committing to a specific phone for MIND Core + NPU:
1. **Verify exact SKU:** confirm original Global/EU hardware model (not carrier-locked, not CN-converted) and 16 GB RAM for Tier 3/4.
2. **Verify bootloader unlock immediately** (`fastboot flashing unlock` / `fastboot oem unlock`) before investing bring-up effort.
3. **Check `Unsigned PD` on stock cDSP firmware** (while still on stock Android, e.g. with a minimal FastRPC / `llama.cpp` HTP test): confirm the OEM firmware allows unsigned user PDs on cDSP, rather than assuming it.
4. **Full read-only backup before any writes:** archive GPT + `modemst1`/`modemst2`/`fsg`/`fsc`/`persist` with SHA-256 sums outside the repo (never commit IMEI/EFS data).
5. **Apply anti-brick flashing rules from day 1:** write only `boot_a`, `vendor_boot_a`, `dtbo_a`; never `fastboot set_active`; never overwrite XBL/ABL/TZ/RPM/vbmeta.

---

## 6. Provenance / Sources

- Repository records: [issues/100000-a-phone-the-pinephone-first.md](../issues/100000-a-phone-the-pinephone-first.md) (2026-10-25 survey), [issues/100005-MOB-0026-xprime-a15max-first-light.md](../issues/100005-MOB-0026-xprime-a15max-first-light.md), [knowledge/09-npu-vivante-nn-jobs.md](09-npu-vivante-nn-jobs.md), and POCO C40 bring-up branches `100005-MOB-0041`..`0047` (2026-12-13).
- Public documentation and community status surveyed on 2026-12-16: Linux mainline `drivers/misc/fastrpc.c`, `accel/rocket` (Mesa/kernel.org), LLVM Hexagon backend, U-Boot `qcom_defconfig`, postmarketOS/Nura device pages (`fairphone-fp5`, `shift-otter`, `oneplus-kebab`, `oneplus-dodge`, `oneplus-infiniti`), `MiCode/Xiaomi_Kernel_OpenSource` (`tornado-v-oss`), OnePlus 12 (`waffle`) / 12R (`aston`) mainline bring-up logs, `Mu-Silicium` UEFI (`Mu-dodge.img`), and `llama.cpp` Hexagon HTP backend notes.
