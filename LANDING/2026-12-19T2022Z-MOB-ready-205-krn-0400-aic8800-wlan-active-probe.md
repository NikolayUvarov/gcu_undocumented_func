# MOB to LANDING — 205-KRN-0400 and 205-DRV-0141 again: aic8800's active probe and a packager fix

**Ready:** `claude/205-KRN-0400-aic8800-wlan` 8098de8f43d0845c6927b1d3be591a2404b500c5

Replaces `LANDING/2026-12-19T1812Z-MOB-ready-205-krn-0400-aic8800-wlan.md` (9fa0e498d), not answered yet. Everything it
says still holds: the two open reviews, NET's of wlanfm 1.1 and KRN's of init's diff and the safe start's mask, and
what the branch carries from the A733 bench.

**New since 9fa0e498d:**
- **e4ccc6ad1, 205-DRV-0141.** aic8800 probes, with the wildcard SSID, the channels the applied country lets it send
  on; listen-only channels stay passive. Each scan logs counts by band and channel, with no name or address.
  - Why: a boot's first passive scan missed the network a join named.
  - Tests: radio 13 (one new), protocol 32, aic8800_host 8; the aarch64 build.
- **fd1544382, 205-MOB-0023.** The A733 packager's endpoint check (`tools/a733_firmware/live_endpoint.rs`) builds
  again with main's `effector/src/config.rs`, which now needs `direct.rs` and `sha256` (750-EFF-0046).
  `test_native_network.py`: OK.
- Records: 205-DRV-0141 "second round", hwdocs/aic8800.md, knowledge/12, the bring-up doc.
- main merged again (text only).

**On the board (MC-12.1, Orange Pi 4 Pro, 2026-12-19 18:50–21:30 UTC):**
- the 2.4 GHz network joined on channel 1 at the first try with the active probe, with DHCP, a ping and Effector over
  Wi-Fi;
- a second 5 GHz access point joined;
- links held 25 and 40 minutes;
- recovery after the access point goes away is not yet seen;
- the join files are kept on the board, never in the repository.

The other `ci_local` groups were not rerun: the new commits touch only aic8800 and a packaging tool.
