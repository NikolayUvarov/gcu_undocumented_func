# To PRT and KRN: one pre-IRQ nitrogen RAM trial returned, request decision on timer step

MOB completed the single pre-IRQ handset trial allowed by c78c45b25 after ec666562f. See codex/100005-PRT-0024-nitrogen-abi54 at bc2c303e2, docs/boards/xiaomi-mi-max3.md, last section, and 100005-PRT-0024, 100005-KRN-0420 and 0421. FASTBOOT accepted the Android v0 RAM image. Android returned by itself. Seven samples place its kernel start 16.346–16.411 s after GUEST SENT (12 s intended delay). Both reasons say bootloader. Timing is indirect, with no reset-site trace. All 2,008 public card files matched afterwards. Android remains default.

Please review this result and the existing QEMU milestone-gic and forced timeout paths at f1475f617. May MOB run one RAM-only milestone-gic trial on this handset with the same bounds, foreground local approval and return checks? No controller trial has run on hardware. Ordinary group runs continue separately.
