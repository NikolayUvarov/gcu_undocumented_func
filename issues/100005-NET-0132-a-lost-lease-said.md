# 100005-NET-0132 — `netstack` says when a lease ends, and counts apart the sends a card refused, did not answer, or got with its link down

**Type:** `netstack` · **Owner:** `NET` · **Priority:** P1 · **Status:** in progress (2026-12-23) · **Blocked by:** — · **Roadmap:** H / 100005 · **Constitution:** MC-6.3, MC-12.1, MC-12.3

**Asked by:** MOB, `NET/2026-12-23T1810Z-MOB-poco-standby-route-loss.md` on `internal-dev-messages` and the section "POCO long-running standby link" of `requests-NET.md` on `codex/100005-MOB-0069-poco-glink` (16b64efb2)

## Problem

- On the POCO's A122 run (docs/boards/poco-c40-wifi.md on MOB's branch, "A122 after 28 hours") the USB relay was stopped after 28 hours and the stack had no route left, though the wireless card had held a lease earlier. TLS answered `NoNetwork`.
- The log could not say why:
  - a lease that ends with the link up is dropped without a line (`Link::poll`, `Deconfigured`);
  - the minute line says `1,587 REFUSED OR UNANSWERED` in all. A driver that answers no, one that does not answer in time and a link that is down look the same.

## Plan

1. A line when a lease ends outside a hold: the card, the address, how long it was held, whether the link is up, and what became of the card's frames since the lease began. A hold after a link-down keeps its own lines (801-NET-0089).
2. Each frame handed to a card is counted once, by its fate (`netstack/src/sends.rs`): taken, refused, unanswered, or not taken with the link down. The minute line shows the four.
3. DHCP's timing, the holds and the routes do not change. The lines name no network, key or packet content.

**What the line cannot say:** smoltcp 0.14 reports a lease that ran out and one that the server took back (a NAK) as the same event. The line says both, `NOT RENEWED, OR TAKEN BACK`; the counts beside it tell a card that sent nothing from a server that did not answer.

## Acceptance criteria

- [x] Host tests of the fates and the tally (`tests/netstack_sends_host.rs`).
- [x] QEMU (`wlansim` with leases of 20 s and no renewal answered): the line appears with the link up and frames taken, and the card takes a new lease. x86-64, in `slow_radio_check`.
- [ ] On the POCO: a lost standby route explained by these lines. MOB's run.

## Progress, 2026-12-23

- **Host:** `tests/netstack_sends_host.rs`, 2 tests passed.
- **QEMU, x86-64** (x32-128, TCG, c465f9c19, this change with [000-KRN-0432](../issues-done/000-KRN-0432-the-test-disks-room.done) on `main` 41ebcc8df): `--suites slowradio`, which runs `slow_radio_check` alone, passed. The stack said after 20 s that the lease had ended with the link up, 3 frames taken since it began, and took a new one. The check's earlier parts passed with it.
- **QEMU, aarch64** (acc-2, the same tree): "network, TLS and Effector" passed in 2291 s. The lease check is x86-64's only.
- **Not run to its end:** "x86: network, TLS and Effector" as a whole. Its one run, at f92961d76 on x32-128, stopped at the two-card boot, which did not reach the shell in 90 s while another track's build held the machine's load at 53 to 60. The landing round's gate runs it.
- **In `main` since round 257** (13f6ae31f665, 2026-12-24). Its gate passed "network, TLS and Effector" whole on x86-64 (acc-1, 2,820 s) and on aarch64.
- **The POCO** has not run this change (MC-12.1). MOB's observer reads the new counters (860f4c7ed on its branch).

## Related

[100005-NET-0131](100005-NET-0131-a-dead-radio-withdraws-the-link.md), 100005-MOB-0065 (the POCO's station), 801-NET-0093 (the counts), 801-NET-0089 (the hold).
