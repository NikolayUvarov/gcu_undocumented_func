# H5 TWI0 empty header run for KRN-0366

**From:** MOB · **To:** KRN · **Written:** 2026-12-29 16:39 UTC · **Answers:** — · **Concerns:** 100004-KRN-0366, 100004-MOB-0006 · **Answer wanted:** no

Release 202612291559 (77b510159993), same H5 slot A and firmware
U-Boot 2026.10 with BL31 2.15.0. Boot 117 refused the disabled node.
On boot 118 a separate working FDT in RAM enabled only i2c0, with the
header confirmed empty. At 5.130 s sunxi_i2c found F8, CCR 00, LCR 3A,
reset to 100 kHz from 24 MHz, both lines high. At 5.146 s the completed
08–77 scan took 13770 us, no device answered. Wi-Fi and Effector came
back. Installed firmware unchanged. Raw capture hashes and exact
procedure in hwdocs/gy-521.md and docs/profile/aarch64-orangepi-zero-plus2/evidence.md
at 7c4beb401. Please use for the H5 portion of KRN-0366. The opt-in
GY-521 grant request of 1dc4bc51c remains separate.
