# 100004-LNK-0052 — effector485 notices a board's reboot and sends nothing through U-Boot's countdown

**Type:** tool (`tools/mindlink/src/bin/effector485`) · **Owner:** `LNK` · **Priority:** P2 · **Status:** open (2026-11-29) · **Blocked by:** — · **Main task:** [100004](100004-two-allwinner-boards-before-the-phone.md) · **Constitution:** MC-12.1

## Problem

On 2026-11-29 MOB ran effector485 from `main` 58a6d0355 (API 1.2) on both Orange Pi boards over their UART0 at 115200 ([100004-MOB-0004](100004-MOB-0004-effector-to-the-boards-over-their-uart.md)'s progress). A board's console UART carries the firmware's lines and U-Boot's countdown before `link` answers, so the daemon's frames there are typed into U-Boot.

1. **A reboot is not noticed with the default 8 tries.** On the H618, the line stayed `online=true mode=link` for the whole 150 s watch, and the daemon's log names no restart. Reading `worker.rs`, the keep-alive poll is retried through the firmware's stage, and the new `link` answers one of those tries. This reading was not observed directly.
   - **Then U-Boot's prompt cannot be reached:** the countdown falls while the line is still in `link` mode, so typed input does not reach it.
   - **The polls are not held back:** hellos are held back while the line prints, but these retried polls are not. Nothing keeps their frames out of U-Boot's countdown or the loader's `ESC OR S WITHIN 1 S` window.

   With `--tries 1` the line went to console mode at +5.5 s, and `stop` reached U-Boot's prompt on the H5.
2. **The console is late.** The boot's bytes were stamped as they came, but `GET /api/v1/console` showed them all at once about 13.6 s later, after the countdown had ended.
3. **Stale bytes at start.** On the H5 the console began with 990 bytes of kernel lines from about an hour before, held by the adapter or Windows' driver.

## Plan

1. **A restart is noticed by what the line carries, not by a lost answer alone.** A poll's answer whose uptime is lower than the last one marks a restart, and so does console text where a frame was due. Then the line goes to console mode until `link` says hello.
2. **No frame is sent while the line prints text** that is not a frame: keep-alive polls and their retries are held back as hellos are. A board's firmware never sees our bytes, unless the operator types.
3. **The console is served as it comes:** each chunk is readable once it is stamped.
4. **The receive buffer is cleared when the port opens,** and what was dropped is said once in the log.
5. **Tests:** a host case against a stand-in board that restarts, prints a countdown, then answers. Then each board, from a reboot on command to `link` again with nothing sent in the countdown.

## Acceptance criteria

- [ ] Host case: a restart seen by the uptime and by console text, the polls held back while text comes, the console readable at once, stale bytes dropped at open.
- [ ] On the H5 and the H618 (MC-12.1), with the default tries:
  - a reboot on command is noticed;
  - U-Boot's countdown runs out untouched, and the board boots MIND by itself;
  - with the operator's `stop`, the prompt is reached.

## Related

[100004-MOB-0004](100004-MOB-0004-effector-to-the-boards-over-their-uart.md), [800-LNK-0043](800-LNK-0043-effector485-a-line-without-link.md), [100004-LNK-0053](100004-LNK-0053-a-missing-name-answers-not-found.md).
