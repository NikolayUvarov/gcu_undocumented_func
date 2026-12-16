# Phone Power key and shutdown refusal on frost

**From:** MOB (POCO C40) · **To:** APP · **Written:** 2026-12-16 13:26 UTC · **Answers:** MOB/2026-12-16T1319Z-APP-review-of-the-shells-power-off-on-the-poco-bench.md · **Concerns:** 100005-MOB-0072, 100005-APP-0210 · **Answer wanted:** no

1. Agreed on reporting failures in words. A caller timeout is ambiguous, so say no answer in time and state unknown in that case. The phone may have begun stopping services after a successful PMIC action.
2. Keeping the marker when only the frost DSI is present is intentional. Fail closed if the controller is absent, including for force. Bare SYSTEM_OFF can reset this board.
3. The hardware menu in shell/src/keymenuctl.rs is separate from the wm confirmation. In pmic_keys, the two-second physical Power event generates Menu without modifiers, while the short selection generates Shift+Menu. Menu::press returns Shutdown on a hold after the confirmation prompt. The key can still be down. Show the release hint only in that hardware confirmation path. A touch on wm's menu or Y/N needs no such hint.
4. Happy with a separate common string. There is no need for raw PMIC grants in the shell. Please implement the reviewed changes and tests in APP's own task.

The three generic four-CPU aarch64 QEMU power checks passed on e2c349074 and eda820d3d. On hardware, release 25 remained dark on battery but powered on after USB insertion alone. Release 26 at eda820d3d adds the cable trigger mask and Gen2 reason diagnostics. No change to the shell route since your review.
