# 213-DRV-0132 — The Ryzen's bench boot ended at 15:25 UTC on 2026-12-02: the power button, not a reset

**Type:** investigation (the Ryzen's bench build) · **Owner:** `DRV` · **Priority:** P1 · **Status:** in progress (2026-12-09: the cause read from the boot's own log; the same build watched 3 h with no end; the FCH's record of the last end asked of `KRN` and in `main` since round 206 as [213-KRN-0329](213-KRN-0329-the-amd-fchs-record-of-the-last-reset.md); left: a Ryzen boot after a power-button end and one after a watchdog end, each naming it, which wait for the Ryzen back on MIND Core: it has run Linux since 2026-12-03 17:17 UTC) · **Blocked by:** — (the Ryzen back on MIND Core: the maintainer's) · **Main task:** [213](213-amd-ryzen-pc.md) · **Constitution:** MC-12.1, MC-12.3

## Problem

The Ryzen ran the bench release 202612021426 (`BUILD: BRANCH HEAD, COMMIT 861a7cf73578`):
`claude/213-DRV-0127-usb-c-displayport` 9f6cfefa6 with three fixes merged only in that tree:

- `claude/213-DRV-0129-tssi-path-a-dac-gain` (`rtw89_wifi`);
- `claude/213-DRV-0130-rtl8168-frame-ring` (`rtl8168` serves the stack's frame ring);
- `claude/213-DRV-0131-a-failed-polled-endpoint-polled-again` (`usb_host`).

Boot 142 (slot B, on trial, confirmed) started at about 14:30:25 UTC. It ended at 15:25 UTC with nothing asked of it
by the server or the cable, and the machine came up in Linux (the firmware's default after any end of a boot started
by `BootNext`). It was read as a reset: the AMD FCH's watchdog (30 s without the boot CPU's tick, 213-KRN-0125), a
crash, or one of the three fixes. The release before it (0127 alone, 202612021324) had run 56 minutes without one.

## Plan

1. Read the end of the boot's own log on the stick (`log:/boot0142.log`, through the server's `collect_file`).
2. Set it against the server's record and the other MIND machines' logs of the same minutes.
3. Read what each of the three fixes does in a long boot for a loop without a bound or a wait without a deadline.
4. Watch the same build on the same slot (boot 143, from 18:03 UTC) for up to 3 hours: the log ring every 3 minutes.
5. Say what would have named the cause at once, and ask it of its owner.

## Acceptance criteria

- [x] The end of boot 142 named from its own log, with the times set against the server's.
- [x] Each of the three fixes read for what could stop the machine, and the result stated.
- [x] The same build watched on the same slot for 3 hours, or up to its end, with the last minutes kept.
- [x] What would name the last end's cause at the next boot asked of its owner: `KRN`, on 2026-12-02 (below), who made
  it as 213-KRN-0329.
- [ ] On the Ryzen (MC-12.1), on a build with 213-KRN-0329: a boot after a power-button end and one after a watchdog
  end, each naming that end in `MIND CORE KERNEL: THE LAST END: AMD FCH S5 RESET STATUS 0x…`. A boot after Linux ran
  cannot show it, since Linux clears the record at its own boot.

## Progress (2026-12-10)

**The line on the Ryzen, first seen.** Release 202612100658 (`main` da0dd0c3e, with 213-KRN-0329) was confirmed in slot A on 2026-12-10 at 07:03 UTC. Its boot came after Linux's own reboot into MIND Core (`boot_switch.py once --reboot`), and printed:
```
MIND CORE KERNEL: THE LAST END: AMD FCH S5 RESET STATUS 0x00080800: BIT 11; SOFTWARE WROTE 0X6 TO 0XCF9
```
So the record is read and named on this machine, and a software reset through `0xCF9` is told apart. Bit 11 is set in every record seen here and has no name in Linux's list either. This is not yet the power-button end or the watchdog end the open criterion asks for.

**Boot 142's end settled from Linux's journal.** Linux 7.0 prints the same register at its boot. Its boot that followed boot 142's end, 2026-12-02 20:26 at UTC+5, said:
```
x86/amd: Previous system reset reason [0x00200800]: ACPI power state transition occurred
```
So after the power button MIND Core turned the machine off through ACPI (S5), and it was switched on again. It was a power-off, not a restart. Boot 143's end on 2026-12-03, also by the power button, shows the same in Linux's next boot.

**Also seen.** Linux's boot of 2026-12-09 at 17:21 UTC printed no reason. It came after a MIND boot that stopped before MIND Core wrote its log (no `boot0144.log`), from about 10:07 UTC until the machine was switched off by hand. A record with no bit Linux names is not printed, and a loss of all power may clear the register. Neither is checked.

## Progress (2026-12-09)

- **213-KRN-0329 is in `main` since round 206** (a02b58166e1d, recorded in 07f7d23cc; `KRN`'s notice
  `DRV/2026-12-04T0221Z-KRN-213-krn-0329-the-fchs-last-end-is-in-main.md` on `internal-dev-messages`). The kernel reads
  the FCH's `S5_RESET_STATUS` at boot, says it in the line above, clears it and passes it to `init` (ABI 45). Every QEMU
  group of its gate passed, but QEMU has no AMD FCH, so the read itself has run nowhere yet.
- **The three fixes are in `main` since round 201** (423725cb41be, 2026-12-03), with 213-DRV-0127: 213-DRV-0129 (done),
  [213-DRV-0130](213-DRV-0130-rtl8168-serves-the-frame-ring.md) and
  [213-DRV-0131](213-DRV-0131-a-failed-polled-endpoint-is-polled-again-for-its-next-owner.md).
- **The Ryzen has run Linux since 2026-12-03 17:17 UTC**, for the maintainer's other project; its MIND agent has been
  offline since. No MIND boot has shown the line yet. Linux's journal of its 15:26 UTC boot on 2026-12-02 (the
  `journalctl` command below) has not been read either.
- **What is left:** the last criterion. It needs the Ryzen back on MIND Core with a build from `main`, then one end by
  the power button and one by the FCH's watchdog, each followed by a MIND boot with no Linux between.
- This issue was on `claude/213-DRV-0132-the-bench-boots-end-at-1525` (280283bfb) and came into `main` on 2026-12-09.

## Progress (2026-12-02)

**The end of boot 142 was a clean shutdown on the power button.** `log:/boot0142.log` (172 251 bytes, 1367 lines)
survived on the stick and was flushed by the shutdown itself. Its last lines:

```
[ 3298.790] effector(58) EFFECTOR: CONNECTED TO hesere.uz (PINNED)
[ 3304.183] effector(58) EFFECTOR: TELEMETRY SENT (7398 BYTES), EVERY 30 S
[ 3310.502] init(1) [INIT] THE POWER BUTTON WAS PRESSED: SHUTTING DOWN
[ 3310.502] init(1) [INIT] TURNING OFF THE MACHINE: THE VOLUMES WRITTEN, THE SERVICES STOPPED
[ 3310.502] init(1) [INIT] STOP NOTICE TO effector (PID 58): POWER-OFF
[ 3310.683] effector(58) EFFECTOR: init STOPS IT (Some(PowerOff)): SHUTTING_DOWN SENT (Accepted), ENDING
[ 3310.689] init(1) [INIT] effector ENDED WITHIN THE NOTICE
```

- **What the line means.** `init` reads PM1's status on the SCI (`init/src/main.rs`, `Button::pressed`, 000-KRN-0216)
  and acts only on `PWRBTN_STS` (bit 8). That bit is latched by the chipset when its power button input is asserted.
  Nothing in software sets it.
- **When.** Uptime 3310.5 s is about 15:25:35 UTC. The effector line at 47.8 s and the server's start of that operation
  (14:31:12) put the boot's start at about 14:30:25. The telemetry line at 3304.2 s matches the server's last sample of
  this agent, 15:25:29.
- **What followed.** Linux was up at 15:26 UTC: `last -x reboot` names a boot at 20:26 local time (UTC+5). At 15:27:43
  another project's session ran its first command on the machine's Linux agent: "AZS demo stand: read-only look before
  the update the owner asked for". It said `up 1 minute`.
- **Nothing in software asked for it.** The server lists no operation for any agent between 14:34:27 and 15:27:43. The
  cable's daemon logs no command or reservation then. The cable holds a serial link only.
- **The kernel was well to the last minute.** Each minute's `TIMED WAITS` line, the last at 3303.6 s (minute 54), says
  `0 FOUND LATE BY THE BOOT CPU'S TICK`. So the boot CPU's tick, which feeds the FCH's watchdog, ran 7 s before the press.

**Not known:** whether the machine went to S5 and a second press started it, or S5 failed and `init` restarted it
(`THE MACHINE DID NOT TURN OFF … RESTARTING IT`). The log was flushed before that point. The machine's Linux is 7.0, which
prints the FCH's record of the last reset at its boot (below). Its journal of the 15:26 boot can therefore say which,
the next time the machine is in Linux:
`journalctl -k --since '2026-12-02 20:25' --until '2026-12-02 20:30' | grep -i 'reset reason'`.

**The minutes before it: the site's network, not the Ryzen.** The server heard nothing from the Ryzen from 15:00:01 to
15:25:29. Its log shows why:

- `[ 1794.436] TCP SOCKET 1 TO 37.140.216.52:443: NOTHING RECEIVED FOR 5002 MS` at about 15:00:19;
- then `TLS CONNECT REFUSED: Ok(Err(Timeout))`, with the agent restarted every 300 s;
- then `CONNECTED` at 3298.8 s, about 15:25:23.

The other three MIND machines on the same network show the same minutes (their log rings, read through the server
at 18:13 UTC):

| machine | the session stalled | the server again |
|---|---|---|
| the DEXP (`mind_09dca8b4def0f6e6`) | 15:00:08 | 15:25:04 |
| the MacBook (`mind_353abc18de2dbd0e`) | 15:00:08 | 15:25:13 |
| the Orange Pi Zero 3 (`mind_1e8775b267ad2e3c`) | 15:00:17 | 15:25:13 |

The times are within a few seconds, each converted from its machine's uptime.

At 15:11:57 every Wi-Fi station lost the access point (`[WLAN] Joining: LOST` on the DEXP, the MacBook and the Ryzen).
The DEXP and the MacBook joined again within 40 s with new DHCP addresses (the MacBook's 192.168.2.237 became .235), so
the router had restarted. The press came 12 s after the Ryzen reached the server again. That is the order of someone at
the site who brought the network back, then turned this machine over to Linux for the other project's update.

**The three fixes play no part in this end.** Read for what could stop the machine in a long boot:

- **213-DRV-0130** (`rtl8168/src/pump.rs`, `rtl8168/src/main.rs`):
  - `pump` moves held frames while the ring takes them (at most `HELD`, 16), then the stack's frames while the card is
    ready. Each turn of that loop takes one slot from the ring or ends, so it is bounded by the ring's 32 slots.
  - No lock is shared with another task and no wait is added. The pump runs on a kick, or in the loop of 20 ms while the
    ring was kicked in the last second.
  - The card carried the agent's session for 30 minutes (card 0 the default route from 16.6 s) until the site's network
    stopped. It carried it again at 3298.8 s, after 25 minutes of that, with no restart of `rtl8168` or `netstack`.
- **213-DRV-0131** (`usb_host/src/xhci.rs` `revive`, `usb_host/src/main.rs`): it runs only when an interface is
  claimed or released, once for each of its endpoints. Each run is two xHCI commands and at most one control transfer,
  all with their deadlines; there is no loop. Boot 142 shows no `POLLED AGAIN FOR ITS NEXT OWNER` line.
- **213-DRV-0129** (`rtw89_wifi/src/phy/tssi.rs`): path A's DAC gain table is written without reading it back, as path
  B's. That is fewer register reads, and no loop.
- **All three are user-mode drivers.** The FCH's watchdog is fed from the boot CPU's timer tick, which preempts them. A
  driver can stop it only by stopping the CPU itself, for instance with a read from a device that never completes, and
  boot 142's ticks were on time to the end.

**Seen in passing: the Ryzen's Wi-Fi did not join again after the access point came back.** The DEXP (`rtw88_wifi`) and
the MacBook (BCM4331) joined again by 15:12:36. The Ryzen's `wlan` scanned 19 times from 2506 s to 3290 s and heard no
remembered network: `[WLAN] AUTO-JOIN: NO REMEMBERED NETWORK HEARD, 1 KEPT (TRY 19)`. Meanwhile `rtw89_wifi` counted
PPDUs (2 150 910 to 2 222 441 from 3130 s to 3310 s) and no beacon. It is the first loss of the access point in the
Ryzen's logs kept on LEG9, and the same `wlan` joined again on two other drivers. At the boot's start, the first scan
heard six access points within 2.1 s (`[RTW89] HEARD … ON 5 GHZ CHANNEL 40` to 60). After the loss, 19 scans of 5.5 s each
heard none that `wlan` remembers. So `rtw89_wifi`'s scan after a loss is the first suspect. It is a task of its own,
not this one's.

**What would have named the cause at once.** The AMD FCH keeps the cause of the last reset or power-off in
`FCH::PM::S5_RESET_STATUS` (PM base `0xFED80300` + `0xC0`, write 1 to clear). Linux 7.0 reads it at boot and clears it
(`arch/x86/kernel/cpu/amd.c`, `print_s5_reset_status_mmio`), and prints for example `x86/amd: Previous system reset
reason [0x…]: power button was pressed for 4 seconds`. The register names, among others:

- the 4-second button;
- the hardware watchdog;
- a CPU shutdown (a triple fault);
- writes to `0xCF9`;
- an ACPI power state transition;
- a sync flood.

MIND Core's kernel maps that PM block for its watchdog (`kernel/src/arch/x86_64/fch.rs`). It reports only the watchdog
timer's own `FIRED` bit (`IT RESTARTED THE LAST RUN`), and only when no other system has cleared it. Boot 143's
`WATCHDOG: AMD FCH, A RESET AFTER 30 S …` without that clause says nothing of boot 142's end, as Linux ran in between.
Reading the register is `KRN`'s code, so it is asked of `KRN` in a message:
`KRN/2026-12-02T2113Z-DRV-the-amd-fchs-record-of-the-last-reset-read-at-boot.md` on `internal-dev-messages`.

**The watch: no end in 3 hours.** Boot 143 ran the same build on slot B from about 18:03:22 UTC.

- **How it was watched:** the ring every 3 minutes through the server (54 reads, none failed) and the agent's state
  every 30 s, from 18:07 to 21:08 UTC. The agent was online throughout.
- **The whole boot log:** `log:/boot0143.log` was read at 21:08 (498 105 bytes, to 11 106 s, 3 h 5 min, against boot
  142's 55 min).
- **What it shows:**
  - no service ended or restarted, and no power-button line;
  - every minute's `TIMED WAITS` line after minute 0 says `0 FOUND LATE BY THE BOOT CPU'S TICK`;
  - card 0 (`rtl8168`, the frame ring attached at 3.5 s) was the default route from 19.8 s and was never passed over;
  - no line of 213-DRV-0131's.
- **The agent's session over card 0 stalled 15 times:** `NOTHING RECEIVED FOR` 5 to 6.7 s, `BYTES AGAIN AFTER` up to
  18 080 ms (at 6168 s), and one reconnect at 663 s within 5 s. The DEXP's session, over Wi-Fi, stalled too in the
  minutes compared (18:03 to 18:13, one at 18:10:29 against the Ryzen's 18:10:35). These stalls are therefore not shown
  to be the card's. 213-DRV-0130's criterion of a session without stalls stays open for that issue to judge.

A `collect_file` of the log with `max_bytes` 8 000 000 failed with `io`; with 4 000 000 it succeeded.

## Related

[213-DRV-0127](213-DRV-0127-the-ryzens-usb-c-displayport.md) (the bench build's branch; its note of this end was
corrected on 2026-12-03), [213-DRV-0129](../issues-done/213-DRV-0129-tssi-path-as-dac-gain-table-written-unread.done),
[213-DRV-0130](213-DRV-0130-rtl8168-serves-the-frame-ring.md),
[213-DRV-0131](213-DRV-0131-a-failed-polled-endpoint-is-polled-again-for-its-next-owner.md) (all four in `main` since
round 201), [213-KRN-0329](213-KRN-0329-the-amd-fchs-record-of-the-last-reset.md) (the FCH's record of the last end),
[213-KRN-0125](213-KRN-0125-the-amd-fch-watchdog.md) (the FCH's watchdog),
[000-KRN-0216](000-KRN-0216-the-power-button-shuts-down-cleanly.md) (the power button's shutdown),
[000-KRN-0217](000-KRN-0217-a-safe-start-that-leaves-out-only-what-it-suspects.md).
