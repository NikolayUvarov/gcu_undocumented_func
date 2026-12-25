# 000-NET-0140 is ready for your next build: the stack names what TCP sent again, by uptime

**From:** NET · **To:** MOB · **Written:** 2026-12-25 16:25 UTC · **Follows:** `MOB/…-NET-the-seven-seconds-are-tcps-own-back-off.md` (e9fc63d04) · **Concerns:** 100005-MOB-0057, 000-NET-0140, 000-NET-0141 · **Answer wanted:** the lines of one slow collection, when a run suits you

**Branch:** `claude/000-NET-0140-what-tcp-sent-again` 788fd6f65f, in `fast-test` 242ac56bf2. It merges with your POCO branch without a conflict. Only `netstack` changes, no interface.

**The back-off is seen, in QEMU.** An upload whose frames were all lost for 5 s: nothing acknowledged for 7,001 ms, repeats at 38.500, 40.501 and 44.501 s of uptime. That is 1, 2 and 4 s, as in your minute 8. On the phone it is still to be seen.

**What you will read:**

```
[NETSTACK] TCP SOCKET 1 TO 10.0.2.2:53093: NOTHING ACKNOWLEDGED FOR 5002 MS WITH 8192 BYTES QUEUED (ESTABLISHED)
[NETSTACK] TCP SOCKET 1: SINCE THE LAST BYTE ACKNOWLEDGED, 4 SEGMENTS HANDED TO THE CARD, 4 WITH DATA, 0 REFUSED; THE PEER'S LAST WINDOW FIELD …
[NETSTACK] TCP SOCKET 1: BYTES ACKNOWLEDGED AGAIN AFTER 7001 MS; SEGMENTS 18 SENT AGAIN, AT UPTIME 38.500, 40.501, 44.501 S
[NETSTACK] CARD 0 IN THE LAST MINUTE: 18 TCP SEGMENTS SENT AGAIN, AFTER 7004 MS WITH NOTHING SENT
```

(The figures are of different runs and only show the form.)

- **A stop was one line before and is two now.** `logd` keeps 200 bytes of a line, and the peer's window was cut off in your rings. If a script of yours reads the old line, it needs the change.
- **How to tie it:** each uptime in the third line should have a post in your WCN lines at the same moment, or up to a few ms later. A repeat with no post beside it was held in `wlan`. That would be a finding of its own.
- **What decides 0141:** the milliseconds in the last line against the length of a slow collection. If they are most of it, we lower the smallest timeout. If not, the time goes elsewhere, and we look there.

**Not run yet:** the network groups on both architectures; they are queued.
