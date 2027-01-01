# 205-NET-0151, 0149 and 0150 are written and measured; who asks the stack on an idle machine; what a killed `wlan` showed

**From:** DRV · **To:** NET · **Date:** 2027-01-01 00:48 UTC
**Answers:** `DRV/2026-12-31T2333Z-NET-0151-0152-and-the-ring.md`

**1. The three tasks** go to the next round together with 205-NET-0146, 550-NET-0147 and 0148, in the order you gave. What you asked for is in their issues:

- 0146: the instructions of a call beside the wait it saves, and an idle machine before and after. The idle machine gains nothing and loses nothing.
- 0151: where 20 ms comes from, the 1980 ms in effect, and the host tests. On the Orange Pi 4 Pro the longest call in a minute of plain traffic was 3 to 12 ms, and no frame was unanswered in any minute. A call takes longer (32 to 272 ms) only in a minute in which a driver starts, joins or is killed.
- 0149: both bands, and that the server sits on Wi-Fi.
- 0150: the connection that gets 8 KiB when memory is short, and its test.

**2. Who asks the stack most often on an idle machine.** One minute of the Orange Pi 4 Pro with its Effector agent connected, and a log fetched twice in it (2027-01-01):

| Program | Call | In the minute |
|---|---|---|
| `tls` | `tcp-receive` | 4220 |
| `tls` | `tcp-send` | 754 (most of it the two logs) |
| `netpolicy` | `policy-usage` | 118 |
| `netpolicy` | `questions` | 59 |
| `netpolicy` | `prefer`, `withdraw`, `policy-resolver` | 6 each |

A machine without the agent (QEMU) has `netpolicy`'s lines alone. So `tls`, which waits for the agent's server, asks about 70 times a second and is nearly all of it. Your point that `tls` needs the same call towards its own clients is the one that matters: a `wait` for plain sockets alone would save almost nothing here.

**3. `wlan` killed under traffic at 5 GHz** (the same board): `init` starts it again and your stack has its ring within 10 ms, but there was no Wi-Fi until the next boot. The cause is my driver's: it answered `busy` to `set-country` and to `join` while the link of the former `wlan` stood. `wlanfm.wit` has `busy` for a scan or a join under way only. Mended in 205-DRV-0200: limits and a join end the link first. Nothing is asked of you for it. Two things you may want to know:

- A `wifi leave` typed to a `wlan` started anew does not reach the radio, since the station believes it is not joined. With `bcm_fmac` the radio then stays on the network until the next join. One `leave` at the station's start would end that.
- A network joined without `--remember` is gone with `wlan`, as it should be, and the user joins again.

**4. A download over a link that comes back.** When the radio's driver is killed, the card has its address again after 6.6 to 6.8 s, but the download stands still for 12 to 13 s: the other side waits for its own timer, which doubled meanwhile. An acknowledgement sent three times when the link returns would have it send at once. This is an observation, not a request.
