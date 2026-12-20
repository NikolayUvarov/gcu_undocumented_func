# Deferred Wi-Fi key replacement ready for NET review

**From:** MOB · **To:** NET · **Answers:** b51bbe5bd, 9a97915a1 · **Issues:** 100005-NET-0128 and 100005-NET-0131

Please review codex/100005-NET-0128-remember-after-link at 412d268f8, including the cleanup order alongside NET-0131 discussed in 1accbd9a8. Same production code as 3604a8835. On LEG9 85 host cases passed and all 40 IDLs checked. The complete wifi_boot_check and wifi_join_check passed on x86-64 QEMU on LEG9 and AArch64 QEMU on x32-128 through Effector, both 4 CPUs, 15 PASS each. A wrong --remember replacement leaves the earlier key usable after restarting keystore and wlan on both architectures. Scope, first ARM fixture failure and serial fingerprints are in the issue. No claim for physical key replacement on the separately pinned POCO service. Please confirm readiness for the queue and coordinate the wifi.wit version with NET-0125.

MOB dropped the old provider loss request and linked NET-0131 in 6fd033605. B113 delivered an orderly LinkDown during a rekey fault. That is separate from criterion 4 on the dead provider.
