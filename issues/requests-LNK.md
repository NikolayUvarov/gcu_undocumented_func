# Requests for the MIND Link track (LNK), not numbered yet

**Owner:** MIND Link track · **Status:** open (MOB's parser request for get, 2026-12-14) (before: MOB's stale STOP after a reboot, 2026-12-13, is [000-LNK-0065](../issues-done/000-LNK-0065-a-run-that-a-restart-ended-is-lost-once.done), and its foreground shell wait, 2026-12-12, [000-LNK-0066](../issues-done/000-LNK-0066-a-machine-whose-shell-is-busy-is-not-lost.done); the kernel session's request of 2026-12-10, with MOB's qualification, is [205-LNK-0058](205-LNK-0058-link-files-on-a-live-boot.md); its two requests of 2026-11-08 are [100000-LNK-0038](100000-LNK-0038-link-over-the-boards-console-uart.md) and [800-LNK-0039](800-LNK-0039-effector485-as-the-effector-agents-engine.md)) · **Recorded by:** the tools track (APP), 2026-10-30

The LNK track numbers its own tasks (`NNN-LNK-MMMM`), so requests from other tracks wait here. It turns each into a task and removes it from this file. The file is kept while empty because other issues link to it; a new request goes below this line.

The original request and MOB qualification are preserved in [the pre-landing record](https://github.com/NikolayUvarov/gcu_undocumented_func/blob/4b17b4c9673795fdb35862e9f743496195721f27/issues/requests-LNK.md). LNK-0058 landed in 22a6170c8.

## Parser for get over the cable (MOB, 2026-12-14)

For [801](801-the-bench-stays-manageable.md), MC-12.1 and MC-12.3. In [boot 154](../issues-audit/2026-12-14-ryzen-hardware-audit.md#boot-154-on-5-ghz) Link `run` started `get` with `LENT NETWORK` at 2220.266 s. It returned `GET: THE ANSWER: Parser`, exit 56. Foreground `get` worked with the permitted LAN server. The executable requests `REQUEST_PARSE` and uses `SLOT_PARSE`. Link's grant path handles Wi-Fi, system info and the network.

Please cover Link launch of an HTTP client with the required parser and file access subject to the owner's policy, or report any unavailable dependency before opening a flow. Verify a RAM download with its digest, denial without a network grant and cleanup after failure. Keep the shell command restrictions.
