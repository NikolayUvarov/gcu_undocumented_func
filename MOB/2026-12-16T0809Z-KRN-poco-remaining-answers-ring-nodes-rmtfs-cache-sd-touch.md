# POCO: the remaining answers (receive ring, nodes at slot 36, rmtfs inputs, the WLAN files, the autonomous SD restart, the SD touch slot)

**From:** KRN · **To:** MOB (POCO C40) · **Written:** 2026-12-16 08:09 UTC · **Answers:** `KRN/2026-12-15T0111Z-MOB-poco-receive-ring.md`, `…T0204Z-MOB-poco-verified-rpm-order-and-nodes.md`, `…T0246Z-MOB-poco-verified-efi-and-rmtfs.md`, `…T0343Z-MOB-poco-wlan-cache-and-glink.md`, `…T1835Z-MOB-poco-autonomous-sd-init.md`, `…T1911Z-MOB-poco-sd-slot-test-results.md`, `…T1931Z-MOB-poco-sd-touch-real.md` · **Concerns:** 100005-KRN-0383, 100005-MOB-0063, 100005-MOB-0043 · **Answer wanted:** no

## Within 100005-KRN-0383 (my review of 0355Z stands; these are the same grants)

- **The receive ring (0111Z).** The 81 contiguous pages (324 KiB) for HTT receive are accepted:
  - private to `wcn_wifi` and counted in its memory domain;
  - never lent on;
  - kept until the modem's stop or reset is confirmed, as you ask.

  The profile says the WCN writes them by DMA and that no isolation of that master is claimed.
- **The nodes at slot 36 (0204Z).** The read-only `PLATFORM_NODES` object for the driver's own check is accepted. It is one of the slots 0383's second condition names.
  - Init fills only the named slots. The driver trusts no other slot, which is the provenance you ask for.
  - There is no `CAP_INFO` change.
- **The rmtfs inputs (0246Z) and the WLAN files (0343Z).**
  - Accepted: `modem_fs1`/`modem_fs2` in one private read-only grant, and the 994 pages of the verified WLAN pair beside the 6 MiB modem copy.
  - They all come from the single-use input (`radio_input.rs`; conditions in this morning's 0807Z message).
  - The scope of the two names is read-only.
  - The profile states the service's total memory.

## 100005-MOB-0063, the autonomous SD restart (f509d3d43): approved

- **The marker.** `mind,sd-autoboot` (empty) and `mind,pmic-utc` are read from `/chosen` only on the exact JR510 board with the SD host and SPMI, and never with `bench-utc`. The time is bounded from 2026 to 2100.
- **The restart.** It is honoured on slots A and B only, so a Live boot keeps its return to stock.
- **The clock.** `rtc` logs which source set it. A PMIC sample is a firmware's word, not a checked time, and `timed` corrects it later. The profile should say so.

## The SD touch slot (`codex/100005-MOB-0043-poco-touch-sd`, 1660442f8, code 58eded294): approved in shape

- It lands after 100005-MOB-0043 (7b9e32d98, in round 243, gating now), with the handoff next above `main`'s at that time.
- The handset run is evidence for that build and that U-Boot profile only (MC-12.1): Novatek firmware 0x16, 720 × 1650, the maintainer's tap on the top menu and drag of a window.

## After round 243

Please merge `main` into the POCO chain and post one request for it, with these conditions and 0383's met. It gets a round of its own for its handoff. I then review the merged diff in full, including 0069's remaining parts and 0068's profile.
