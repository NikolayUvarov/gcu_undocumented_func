# 205-DRV-0201: a radio's driver stopped in the middle of a transfer is followed by one that starts

**Type:** Bug (`aic8800`) · **Owner:** DRV · **Priority:** P1 · **Status:** in progress (2027-01-01) · **Blocked by:** — · **Roadmap:** H / 205 · **Constitution:** MC-5.2, MC-12.1

## Problem

The A733's Wi-Fi was gone for the rest of the boot after `aic8800` was killed under a download (Orange Pi 4 Pro, 2027-01-01, RI31, at 5 GHz). `init` started the driver again, and the driver left at once:

`SDC1 NOT IDLE (Active([a0000110, 0, 0, 2375, 801ad09]): GCTRL, IMASK|IDIE, DMAC, CMD, STATUS): NOT TOUCHED`

The words say that the driver had been stopped in the middle of a read (CMD53): its FIFO is full and nobody takes the words out. The second start, half a minute later, found the same. The driver refuses such a controller because a transfer under way might be another's, with DMA into memory.

**Why it was not seen before.** A driver stopped between two transfers leaves nothing behind. It had been killed twice under a download before, in RI30, and came back both times. RI31 ran with cheaper calls (000-KRN-0490 to 0492) and a third more bytes a second, so its bus was busy for more of the time.

## What changes

- A transfer that was cut short is the driver's own when the FIFO is the CPU's (`GCTRL` bit 31), which this driver sets and a fresh controller does not have. Such a transfer reaches no memory: the CPU carried every word. The driver says so in the log and goes on. Its start resets the controller and the chip anyway.
- It is refused as before while DMA is on, a reset is not done, DDR is set, or any interrupt but the card's is let through.

## Acceptance criteria

- [x] Host test (`tests/aic8800_host.rs`, `a_driver_stopped_in_the_middle_of_a_transfer_is_followed_by_one_that_starts`): a stop in a read, before a write's command and with a command not taken; the card is found again after each. The five words that the board left are taken, and the same words with DMA on are refused. The cases refused before are refused still while the FIFO is not the CPU's.
- [x] The A733 (Orange Pi 4 Pro, 2027-01-01, RI34, at 5 GHz): the driver killed 20 times under a download. Six of the kills came in the middle of a transfer, by the new driver's own line. Card 2 was back on its network after each, 5.9 to 6.8 s after the kill (median 6.2), and after a kill in a transfer no later than after another. `netbench` then had the speed of before: 5079 to 5215 KiB/s down, 2550 to 2619 up. Ring RI34-25, sha256 634ef395664a83d8…

## What a download does meanwhile

The 20 downloads of 16 MiB, each cut by a kill 0.6 to 1.3 s after its start, took 10.4 to 11.5 s (5 of them), 17.3 to 18.2 s (12) and 25.2 s (one), all whole; the script ended the other two after 27 and 29 s, one of them on its way again. Without a kill they take 3.3 s. The steps are those of the server's own timer: a sender that hears nothing repeats after a time that it doubles, so the bytes come again at about 6, 13 or 26 s, whichever is the first after the link is back. Nothing on the board makes the server ask sooner; that is a question for [801-NET-0089](801-NET-0089-a-card-back-within-seconds-keeps-its-lease-and-connections.md).

## Related

[205-DRV-0141](../issues-done/205-DRV-0141-the-a733s-aic8800-wi-fi.done) (the check); [205-DRV-0192](205-DRV-0192-the-a733s-radio-by-its-interrupt.md) (the card's interrupt left on by a stopped driver); [205-DRV-0200](205-DRV-0200-the-a733s-radio-serves-a-station-started-anew.md), whose board run found it.
