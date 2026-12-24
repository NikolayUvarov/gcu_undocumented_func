# 100005-NET-0135 — A frame a FullMAC radio did not take is said to the stack, and one lost while held is counted

**Type:** `wlan` · **Owner:** `NET`, made by `MOB` · **Priority:** P1 · **Status:** in progress (2026-12-24, host cases passed, final network suites and board reconciliation open) · **Blocked by:** — · **Roadmap:** H / 100005 · **Constitution:** MC-6.3, MC-12.1

**Asked by:** MOB, `NET/2026-12-24T0348Z-MOB-poco-b125-fullmac-send.md` on `internal-dev-messages`, for 100005-MOB-0065 and [100005-NET-0132](100005-NET-0132-a-lost-lease-said.md)

## Problem

- `Station::send` in `wlan/src/fullmac.rs` looks for one answer of the radio, `Busy`, and holds the frame then. On every other one, `Failed` and `Gone` among them, it answers `Ok`, and the frame is lost without a word.
- It answers `Ok` too when the hold queue is full and `Held::push` drops the frame.
- `flush` takes a held frame out of the queue on every answer but `Busy`, so a held frame the radio refused is not counted as dropped either.
- So the stack counts such a frame as taken. The minute line of 100005-NET-0132 can then not say what the radio did with it, and `wlan`'s own `sent` is too high.

## Plan

1. **A frame that goes to the radio at once:** `Ok` when the radio took it, held on `Busy`, an error otherwise. A full hold queue is an error too, and still counts in `dropped`.
2. **To the stack in the errors `net.wit` 1.3 has:** `busy` for a full queue, `no-device` for `NoDevice` and `Gone`, `invalid` for the rest. The interface does not change.
3. **A frame already held:** the stack was told `Ok`, so its loss can only be counted. `flush` counts each one the radio did not take, and the log line of dropped frames names that cause.
4. **A radio that does not answer** (`Gone`) ends the flush of this turn, so that 16 held frames do not wait for 16 deadlines. A frame whose answer did not come is not sent again: the radio may have taken it.
5. The station's state and its rejoin policy stay as they are.

## Acceptance criteria

- [x] `tests/wlan_fullmac_host.rs`: each answer of the radio to a frame sent at once and to a held one, a full queue, `Gone` in the middle of a flush, and no frame sent twice.
- [ ] The `net` suite passes on x86-64 and aarch64. Its radio is a SoftMAC one, so the FullMAC path rests on the host tests and the board.
- [ ] On the POCO: the stack's count of frames taken agrees with what the driver says it took over the same time, but for the held ones dropped later, which `wlan` counts.

## Related

[100005-NET-0132](100005-NET-0132-a-lost-lease-said.md) (the stack's counters), [100005-NET-0131](100005-NET-0131-a-dead-radio-withdraws-the-link.md) (a radio that stopped answering), [801-NET-0095](801-NET-0095-a-busy-radio-loses-no-frame.md) (the hold queue).

## Progress (2026-12-24 UTC)

c48d3b55b propagates direct errors, counts rejected held frames and
ends the flush on a missing reply. c32b05d5f counts the reply to the
stack separately. Both architectures built and 21 host cases passed
on the latter. NET reviewed it in 6d78e9697. Results for an earlier
revision do not count as network suites on this revision.

On the paired POCO B127, ten minutes produced 1,028 positive and
77 negative radio completions. WLAN lost 27 positive and 33 negative
replies to the stack. The stack counted 60 unanswered calls. The
minute boundaries of the three services differ slightly. See the
handset record in 49597d5b9 (100005-MOB-0065). The driver fix for
the long wait is under 100005-MOB-0057. No frame is replayed to
compensate for a missing reply.
