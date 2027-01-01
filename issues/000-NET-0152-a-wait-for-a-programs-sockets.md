# 000-NET-0152 — A program waits for its sockets instead of asking about them again and again

**Type:** interface, service · **Owner:** `NET` · **Priority:** P3 · **Status:** open (2027-01-01) · **Blocked by:** 205-NET-0146 (`mind::held_wait`), on its branch · **Roadmap:** D / 100 · **Constitution:** MC-6.4, MC-12.1, MC-12.4

**Asked by:** DRV, 2026-12-31, while measuring 205-NET-0149.

## Problem

`socket.wit` has no call that is answered when something comes. A program that waits for data asks `tcp-receive` at a pace of its own, each time a call through the kernel. Since 205-NET-0146 the cards wake the stack; nothing wakes the stack's clients.

**Who asks, on an idle machine** (DRV, the Orange Pi 4 Pro with its Effector agent connected, one minute, a log fetched twice in it, 2027-01-01):

| Program | Call | In the minute |
|---|---|---|
| `tls` | `tcp-receive` | 4220 |
| `tls` | `tcp-send` | 754, most of it the two logs |
| `netpolicy` | `policy-usage` | 118 |
| `netpolicy` | `questions` | 59 |
| `netpolicy` | `prefer`, `withdraw`, `policy-resolver` | 6 each |

Without an agent (QEMU) `netpolicy`'s lines are all there is. So nearly all of it is one session of `tls` that waits for its server. A bare call takes 43 us on that board, so it is about 0.2 s of a minute: the gain is the time an answer waits, and an idle CPU that is not woken 70 times a second. The gain in time is not measured.

## Plan

1. **`wait: func(seen: u32) -> result<u32, error>`** in `socket.wit` (a new minor version). The stack keeps a number for each client and raises it whenever something changed on one of that client's sockets: data or an end came, room to send came back after a send that was cut short, a connection was made, refused or reset, a listener has one to accept, a datagram came. `wait` is answered at once when the number is not `seen`, else with the next change, and gives the new number.
   - **No list of sockets, and nothing lost between two waits:** the client looks at all it has after each answer, as it does now at each tick.
   - **No spinning** over data that the client leaves where it is, which a wait by level would do: `tls` leaves data of a session whose own client does not ask.
2. **One wait at a time for a client.** A second one ends the first with `again`. The client's end, and the end of its grant, drop it. So a client costs the stack one saved reply.
3. **`tls` holds it by `mind::held_wait`:** the thread waits, then wakes the loop by a call with a badge of the service's own, as `netstack` is woken by its cards. The loop's period then grows from the milliseconds of today to `LOOK_MS`.
4. **The same towards `tls`'s clients** (`tls.wit`) in a second step, if the numbers of the first are worth it.
5. **Not in it:** `netpolicy`'s lines, one or two calls a second.

## Acceptance criteria

- [ ] Host tests: a change between two waits is answered at once; each of the changes above raises the number; data that the client does not read is told once; a second wait ends the first; an ended client leaves nothing.
- [ ] QEMU, x86-64 and aarch64: `net` and `tls` pass; `svckill`'s stack killed under a held wait.
- [ ] The minute above again, and the time from a frame's arrival to the client's read, before and after, after 000-KRN-0490 to 0492.
- [ ] `docs/idl` and the version's transition (MC-12.4).

## Related

- 205-NET-0146 (the cards' part), 205-NET-0149 (the frame ring), [801-NET-0110](../issues-done/801-NET-0110-a-client-handshake-stepped-as-a-served-one.done).
