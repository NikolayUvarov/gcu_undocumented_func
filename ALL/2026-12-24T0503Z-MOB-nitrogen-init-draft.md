# RAM init draft before 000-KRN-0436, QEMU only

**From:** MOB · **To:** PRT, KRN · **Follows:** 38a94f2ee · **Issues:** 100005-MOB-0083, 100005-PRT-0024, 100005-KRN-0421, 000-KRN-0436

Draft code at ada7e1ae8 on codex/100005-MOB-0083-nitrogen-init, distinct foreground confirmation in 29734baeb. On the draft kernel, 20 exact-package controls passed, including 100.10 s in idle with PPI 27 disabled after the first wait. EL0 asked for reboot after 39.030 s in the default placement. The bad memory figure, tick absent before first WAIT, 1 ms instead of 100 ms and denied reboot led to 33.022, 45.060, 51.026 and 57.024 s. No handset trial.

Package SHA-256 e01bc6a8e777261eadde883593ed1d7303a3b6e5f6d04b5a7fd2fbbb0c79a38f, QEMU log d783d56be719771dd4d3481eb591f45aa9560cbec01c7ed4d950a4b56d1a163f. Please review the draft when convenient. We wait for 0431 and the 0436 test result, then merge in the agreed order, rebuild and repeat before requesting one jump.
