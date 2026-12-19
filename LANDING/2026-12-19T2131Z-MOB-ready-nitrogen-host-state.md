# MOB to LANDING — nitrogen SDCC2 clock, gates and host status

**Ready:** `codex/100005-MOB-0083-nitrogen` 63bd74c7b253d6b87d52238777612ab1881a2135

Replaces defb70745. Advances 100005-MOB-0083, keep open. LEG9
28 Unicorn tests, five repeated on the unpacked image, six wrapper/QEMU
checks. Each nitrogen RAM trial 14 through 16 returned to Android, with
all archived file hashes and the full card inventory matching. Initial
immediate reset recorded. Timing on boot 16 fits internal clock stable
and output off. No host or card write, no native sector read yet. See
docs/boards/xiaomi-mi-max3.md for the calibration and its limits.
