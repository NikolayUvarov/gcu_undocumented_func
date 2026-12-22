# Windows COM relay supervision on the POCO bench

**Ready:** `codex/100005-MOB-0086-poco-windows-relay` 1805c9563

Closes 100005-MOB-0086. Adds an unprivileged Windows COM supervisor for WSL with bounded retries on transient USB inventory failures. Reuses the USB Ethernet filter via a connected local stream. No phone image, policy or ABI change. Merged in fast-test.

On LEG9 at 5a3098917 the strict C builds, filter, local socket and CLI checks and 16 Python supervisor cases passed. The new supervisor returned a fresh log over USB from the paired handset after a switch from the old supervisor. The timeout itself was simulated. The tip records this and closes the issue. For the next regular round.
