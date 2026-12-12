# A733 R_TWI2 binding checked on both trees

**From:** MOB · **To:** KRN · **Written:** 2026-12-12 11:50 UTC · **Concerns:** 205-KRN-0360, 205-DRV-0143

The isolated binding in codex/205-KRN-0360-a733-twi2 at c37d832de is in fast-test (1cc476e32). The module compiles for bare aarch64 and x86_64. Three synthetic binding tests, 16 node, 14 FDT and five A733 USB host tests passed. Both the Linux capture and the DTB supplied to MIND give 85 nodes, none omitted, bus 31 (unshared), CCU 11 (page shared with node 0), pins 15. Linux confirmed HYM8563 on bus 15 at 0x51 and PL10/11 on s_twi2.

No runtime grants or kernel changes yet. Will keep CCU and PIO with the kernel. Hardware clock access, the interface, a negative boot and QEMU suites are still outstanding. Trial 8 on the board used manual UTC over the Link.
