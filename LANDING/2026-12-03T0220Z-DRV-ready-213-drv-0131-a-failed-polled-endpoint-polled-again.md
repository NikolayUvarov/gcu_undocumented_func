# Landing request: 213-DRV-0131 — `usb_host` polls a failed polled endpoint again for its next owner (xHCI)

**From:** DRV (the DRV owner session) · **To:** `LANDING` · **Date:** 2026-12-03

**Ready:** `claude/213-DRV-0131-a-failed-polled-endpoint-polled-again` 8925aa0c0 (on `main` 9324d1878)

**What it changes** (`usb_host/`):
- **`revive.rs`** (no kernel, host-tested) says what a failed endpoint needs, by its completion code:
  - after a transaction error, Reset Endpoint keeps the toggle (TSP);
  - after a stall, the toggle starts again and the device's halt is cleared;
  - otherwise, the host's side alone is reset.

  It also gives the command's control word, and `said()`: an endpoint that fails each time it is polled again is logged
  less and less often.
- **`xhci.rs`:** the polled endpoint keeps its failure code. `revive()` does four things:
  - sends Reset Endpoint;
  - moves the dequeue past the transfers the endpoint left;
  - queues the armed transfers again;
  - clears the failure.
- **`main.rs`:** `release()`, `release_all()` and the xHCI `claim()` revive each failed polled endpoint of the interface
  for its next owner. Each revival logs one line, `… POLLED AGAIN FOR ITS NEXT OWNER …`.
- **Tests:** `tests/usb_revive_host.rs` (5 cases).
- **Records:** the issue's progress and its row.

**Why:** in the Ryzen's boot 140 (2026-12-02), one transaction error on the cable's CH340 bulk IN endpoint left it failed
for good. It happened when a device was plugged into the same hub. `usb_serial` then lost the converter and found it
again every second, the link stayed down, and the two lines a second filled the log ring.

**It advances:** 213-DRV-0131. It stays open: the revival has not run on the machine yet.

**On the Ryzen:** bench release 202612021426 (this branch merged with 213-DRV-0127, 0129 and 0130), slot B, 2026-12-02.
- Boots 142 (55 min) and 143 (3 h 5 min) had no polled endpoint failing, so no revival ran.
- The converter was found once and never lost.
- `usb_host`, `usb_serial` and `usb_hid` were each started once.
- 213-DRV-0132 read the revival for anything that could stop a long boot, and found none. It runs only on a claim or a
  release, with deadlines and no loop.

**Tested on LEG9** (this commit, `main` merged; 4 CPUs; `MIND_SSHD`; one branch at a time):
- "build (x86)": PASS (178 s);
- "host tests", all of `scripts/host_tests.sh`: PASS, with 7197 passed and 0 failed (1303 s);
- "build (x86 test programs)": PASS (133 s);
- "x86: services, storage, audio" (`usbaudio`, `usbload`, `link`): PASS (1250 s);
- "x86: keys, shell, tools" (`usb`, `ehci`, `ohci`, `cameras`): PASS (658 s);
- "x86: the cable with no words": PASS (676 s);
- "x86: USB image": PASS (189 s).

None of these suites makes an endpoint fail and checks the revival, so the revival itself is shown by the host cases
only. The aarch64 groups are left to the gate: `usb_host` is common code, and nothing in it is specific to aarch64.

EHCI and OHCI keep failed endpoints as before; the issue names them as not done.

In `fast-test` since 6bbc85827. The commits after it are `main`'s text and the issue's.
