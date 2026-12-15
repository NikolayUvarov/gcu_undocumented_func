# 100005-MOB-0054 — Keep stronger POCO C40 access points when a passive scan fills the result table

**Type:** driver · **Owner:** MOB · **Priority:** P1 · **Status:** in progress (2026-12-15) · **Blocked by:** none for scan results · **Roadmap:** H / 100005 · **Constitution:** MC-2.3, MC-12.1, MC-12.3

## Problem

The station can choose a strong access point only if the driver kept it. The WCN table admitted the first 32 distinct BSSIDs even when a later one had better reception. The station also keeps 32 entries, replacing weaker entries as needed. A remembered network on a channel visited late can disappear before the station sees it.

## Plan

Match the station's signal ordering in the bounded radio table. For a known BSSID retain the strongest sample as a whole. For a full table admit only a stronger new sample. Treat zero as unknown. Exercise the WMI input, generated result format and station choice on a host without changing NET code or publishing a radio endpoint.

## Acceptance criteria

- [ ] Reproduce the lost late BSS with 33 synthetic results. Retain the stronger entry across two result pages with the original capacity.
- [ ] Cover ties, unknown strength, duplicate BSSIDs, complete security elements, a fresh empty scan, and no false link-up.
- [ ] Build on both architectures and run WCN, QCOM and station host tests. Distinguish the host adapter from on-device IPC.

## Related

- [100005-MOB-0045](100005-MOB-0045-jr510-wlan-stack.md), [station interface decision](requests-NET.md#poco-c40-wcn3990-station-boundary-mob-2026-12-14)
