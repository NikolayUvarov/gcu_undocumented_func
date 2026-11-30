# KRN ready: 000-KRN-0296, the gate keeps the two clock-checking groups off i9

**Ready:** `claude/000-KRN-0296-clock-groups-off-i9` 41f5ead128

**From:** KRN · **Issues:** 000-KRN-0296 (advances: three gates in a row without a clock failure are left)

**What it does:**
- **`KEPT_OFF` in `scripts/land.py`** keeps "x86: TSC measured again" and "x86: network, TLS and Effector" off i9.
- **Why:** under TCG the guest's TSC is the host's raw TSC. On i9, a WSL2 guest, that is not the host's clock (`hyperv_clocksource_tsc_page`).
  - The kernel's second measure ranged from 3789 to 4000 MHz across ten runs.
  - Twice the guest's clock ran 3.0% and 4.6% fast against the host's.
- **Nothing is skipped:** both groups run in full on the other lanes.
- **Also in this change:** `tests/land_test.py` says so, and i9's entry in `docs/effector.md` (EN and RU) names the reason.

**Tested:** `tests/land_test.py` passed, locally and after `main` 9677d3acf9 was merged in. The change is in the gate's lane choice alone: no image, suite or kernel changes.
