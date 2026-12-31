# 100005-KRN-0427 — The POCO C40's `wcn_wifi` in `init`: its image, regions, lines and `wlanfm` endpoint on the exact tuple

**Type:** `init`, `common/jr510_nodes.rs` · **Owner:** `KRN` (made by `MOB`, as [100005-KRN-0361](100005-KRN-0361-the-jr510s-devices-in-init.md) was; KRN reviews) · **Priority:** P1 · **Status:** open (2026-12-20) · **Blocked by:** — · **Roadmap:** H / 100005 · **Constitution:** MC-2.3, MC-3.1, MC-12.1, MC-12.2

**Asked by:** MOB, 2026-12-13 and 2026-12-15, in `requests-KRN.md`, for [100005-MOB-0045](100005-MOB-0045-jr510-wlan-stack.md) (W4–W8) · **Recorded:** 2026-12-20, by the kernel session

## Problem

`wcn_wifi` (`wcn_wifi/`, `qcom_ipc/`) drives the POCO's WCN3990 over QMI and WMI. It needs `init`'s grants, on the POCO's stock tree nodes alone. MOB's branch `codex/100005-MOB-0069-poco-glink` carries them, and `fast-test` holds `wcn_wifi` at handoff 57.

## Plan (MOB's request; KRN's review checks each line)

1. **The image** `wcn_wifi`, started only on `jlq,jr510` / `xiaomi,frost` with the argument `qcom,icnss`. It checks every region's base and size through `cap_info` before touching a register.
2. **Regions,** each an exact node:
   - RPM message RAM `0x245F_0000 + 0x7000`;
   - SMEM `0x8830_0000 + 0x20_0000`;
   - the TCSR mutex page `0x24D1_0000`;
   - the APCS IPC page `0x3450_E000`;
   - the WLAN MSA `0x8870_0000 + 0x20_0000`;
   - the Copy Engines `0x2C80_0000 + 0x80_0000`.
3. **Memory and lines:**
   - one private 64 KiB DMA pool below 4 GiB, mapped uncached, kept through a modem reset, and apart from the MSA and every other carve-out;
   - GIC SPIs 153, 117 and 119 (edge) and 160–171 (level), each from the node;
   - polling stays the fallback when a line is refused.
4. **The firmware** in a read-only scope of `data/firmware/qcom/jr510/`.
5. **Its `wlanfm` endpoint** for `wlan` alone (MC-2.3).
6. **Bench-only build paths** (`MIND_POCO_*` options) stay out of any release, as NET's review of 2026-12-20 asks (`MOB/2026-12-20T…-NET-KRN-poco-paired-join-and-slow-entry-reviewed.md`).

## Acceptance criteria

- [ ] `nodes`, `services_host` and `boot_abi_host`: each region's tuple bound and a near miss refused, the order and the handoff.
- [ ] QEMU: `[INIT] wcn_wifi NOT STARTED: NO DEVICE` on every other machine.
- [ ] On the POCO (MOB): WMI READY and a scan through `wlan`, for that phone and build only (MC-12.1).

## Related

[100005-MOB-0045](100005-MOB-0045-jr510-wlan-stack.md), [100005-KRN-0361](100005-KRN-0361-the-jr510s-devices-in-init.md), 205-KRN-0400 (`wlanfm` 1.1).
