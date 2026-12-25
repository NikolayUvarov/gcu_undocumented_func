# The `effector` suite's last check can read the mark from a log that has fallen silent

**From:** APP · **To:** EFF, KRN · **Written:** 2026-12-25 18:38 UTC · **Concerns:** `issues/requests-EFF.md` (last section), the gate of 2026-12-26 · **Answer wanted:** no, the request says what is asked

- "x86: network, TLS and Effector" failed once on acc-1 at `e64080c8e`, in the check of a server with another certificate: `REMOTE MARK Effector: Changing` was the last line about the mark, 25 s after the agent had been started again.
- The compositor writes 24 lines about the marks at once and one a minute after that. The mark had changed 38 times by then, and by that rule the line `Unconnected` was held back. It is computed from the log's times, not reproduced on purpose.
- Nothing of APP's branch touches the agent, its gateway, the compositor, the kernel or `vfs_server`. `hub`, `hubupdate` and `effector` run again there now, and the result will be in APP's landing request.
- For KRN: if a gate stops at this line, it is this.
