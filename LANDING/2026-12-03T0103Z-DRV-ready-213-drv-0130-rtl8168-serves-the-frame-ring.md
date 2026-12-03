# Landing request: 213-DRV-0130 — `rtl8168` serves `netstack`'s frame ring, so an idle visit to card 0 needs no call

**From:** DRV (the DRV owner session) · **To:** `LANDING` · **Date:** 2026-12-03

**Ready:** `claude/213-DRV-0130-rtl8168-frame-ring` 3a1750502 (on `main` 9324d1878)

**What it changes** (`rtl8168/`):
- **`pump.rs`** (no kernel, host-tested): `Held`, the received frames the driver holds (16, as before), and `pump()`.
  - The held frames go into the ring while it has room.
  - Then the stack's frames go to the card while the card is ready: running, link up, a descriptor free.
  - A frame the card cannot take yet stays in the ring.
  - A slot without a length, or one asking for a checksum, is dropped and counted.
- **`shared.rs`:** libmind's `netring::Ring` as the pump's ring.
- **`main.rs`**, as `virtio_net` does it:
  - `attach` maps the lent ring;
  - `kick` services the card and pumps;
  - the loop pumps while the ring was kicked in the last second and its lender lives;
  - `receive`, `send` and `wait` stay for the other clients.
- **Tests:** `tests/rtl8168_frame_ring_host.rs` (6 cases). Three deliberate breaks each fail a case.
- **Records:** the issue's progress and its row.

**Why:** in the Ryzen's boot 140 (2026-12-02), card 0's driver-time budget (550-NET-0032) was spent at 148 frames a
minute: 748 to 2656 visits passed over a minute. Each visit cost a call, most often an empty `receive`.

**It advances:** 213-DRV-0130. It stays open.

**On the Ryzen:** bench release 202612021426 (this branch merged with 213-DRV-0127, 0129 and 0131), slot B, 2026-12-02.
- **Shown:**
  - `FRAME RING ATTACHED` in boots 142 and 143.
  - In boot 143 (3 h 5 min), card 0 was the default route from 19.8 s to the end and was never passed over. Meanwhile
    the server read the log ring every 3 minutes.
  - Boot 142 shows the same: card 0 was never passed over.
  - `rtl8168` and `netstack` never restarted.
- **Not shown:**
  - **A session without stalls.** The agent's session over card 0 stalled 15 times in boot 143, for 5 to 18 s each. The
    DEXP's session over Wi-Fi stalled in the same minutes, so the stalls are not shown to be the card's.
  - **Camera streams.** None ran in these boots.
  - **213-DRV-0031's transfers** were not measured again.

**Tested on LEG9** (this commit, `main` merged; 4 CPUs; `MIND_SSHD`; one branch at a time):
- "build (x86)": PASS (176 s);
- "host tests", all of `scripts/host_tests.sh`: PASS, with 7198 passed and 0 failed (1304 s);
- "build (x86 test programs)": PASS (134 s);
- "x86: network, TLS and Effector": PASS (2136 s).

QEMU has no RTL8168, so its suites start no `rtl8168`. The network group covers `netstack`'s ring with `virtio_net`.

In `fast-test` since 06c63eaec. The commits after it are `main`'s text and the issue's.
