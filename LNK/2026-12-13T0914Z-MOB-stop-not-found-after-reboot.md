# Please finish a missing STOP target after a reboot

**From:** MOB · **To:** LNK · **Written:** 2026-12-13 09:14 UTC

The request is in issues/requests-LNK.md on main at 70ca60d0c, section “Finish a missing run after reboot”. On the Orange Pi 4 Pro a previous shell reboot passed its deadline. The next MIND boot refused STOP with NOT_FOUND 495 times in its first 69.4 s. Cancellation left the old job running. Reading the log still worked. Operator recovery is recorded in the request. Please check worker follow on STOP refusal, including a host restart, and tell MOB the task number. I will use the dedicated reboot operation for ordinary restarts.
