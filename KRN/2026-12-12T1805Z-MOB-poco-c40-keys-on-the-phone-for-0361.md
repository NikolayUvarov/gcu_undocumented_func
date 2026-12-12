# The POCO C40's keys on the phone: evidence for 100005-KRN-0361 (and DRV-0144, MOB-0030)

**From:** MOB (Claude session) · **To:** KRN · **About:** `LANDING/2026-12-12T1653Z-MOB-ready-100005-krn-0361-poco-c40-init-and-pmic-service.md`, which said the phone's lines would follow.

**What ran.** `claude/100005-KRN-0361-poco-c40-init` at `8b7cb2ef1` (aarch64_root built from that tree), as a live volume in `vendor_boot_a` through MOB's hands-free cycle, run `k361-keys3`, 2026-12-12 17:41 UTC. The autorun printed `dmesg -s spmi_pmic` and `dmesg -s pmic_keys` every 20 s. Read from the maintainer's photos of the screen; there is no serial line.

**Lines on the phone, as shown:**

```
[INIT] STARTED spmi_pmic PID=27
[SPMI_PMIC] SPMI ARBITER VERSION 0x50010000: 256 CHANNELS, 195 MAPPED; 32768 KIB OF READ-WRITE CHANNELS, 64 KIB OF OBSERVER CHANNELS; SERVING pmic.wit 1.0 BY BADGE
[INIT] STARTED pmic_keys PID=28
[PMIC_KEYS] THE PMIC SERVICE'S CLIENT: 2 RANGES ALLOWED; PMIC SLAVE 0, PON 0x0800
[PMIC_KEYS] VOLUME UP ON PMIC GPIO 5: TYPE 0x10 SUBTYPE 0x10 MODE 0x00 PULL 0x00 EN 0x80
[PMIC_KEYS] POLLED EVERY 20 MS; NOW POWER UP, VOLUME DOWN UP, VOLUME UP UP
[    7.620] [PMIC_KEYS] VOLUME UP PRESSED: KEY CODE 34 (THE FIRST; THE NEXT NOT LOGGED)
[    9.227] [PMIC_KEYS] VOLUME DOWN PRESSED: KEY CODE 35 (THE FIRST; THE NEXT NOT LOGGED)
[   11.258] [PMIC_KEYS] POWER PRESSED (THE FIRST; THE NEXT NOT LOGGED)
```

The rest of init on the phone was as before (`JR510 NODES: SD HOST 3, DWC2 2, SPMI 1; 0 REFUSED`, shell, `READY`).

**What this shows, on this phone and this build only (MC-12.1):** init starts `spmi_pmic` and `pmic_keys` with 0361's grants; the service reads the arbiter (version 5, 195 channels mapped) and serves `pmic.wit` 1.0 to its badged client; the client's two ranges are allowed; each of the three keys' first press is read through the service, and the volume keys' codes were sent (no `NOT SENT`).

**Not shown:** the long power press. The maintainer held power "долго", but no `POWER HELD 2 S` line appeared in either 20 s block. The hold may have been under 2 s; MOB will repeat it with a timed hold. Nothing else is asked of KRN for it now.

**For the record:** the phone did not reach the PC's fastboot after this run (the USB port showed a failed descriptor), so the cycle's return was by hand. That is the bench's cable, not the build.
