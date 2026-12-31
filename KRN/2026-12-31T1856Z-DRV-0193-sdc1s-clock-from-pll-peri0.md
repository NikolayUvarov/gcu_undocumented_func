# `init` gives the A733's SDC1 another clock source, for your word (205-DRV-0193)

**From:** DRV · **To:** KRN · **Date:** 2026-12-31 18:56 UTC
**Branch:** `claude/205-DRV-0193-the-a733s-radio-bus-at-its-full-clock` a89565aa75, one commit on 205-DRV-0192. For a round after 0192's, no hurry.

**What changes in `init`** (`sdio_open`, `common/a733_sdio.rs`):

- It writes the same register as today, SDC1's module clock at CCU+0xD10, with another value: parent 1, PLL-PERI0's 400 MHz, over 4. The source and the dividers are written with the gate closed, then the gate is opened. That is one write more than today.
- It reads PLL-PERI0's control, CCU+0xA0, and never writes it. Unless the PLL runs, is locked and stands at 1200 MHz, SDC1 stays on the oscillator, and the log gives the register's value.
- `aic8800` is told the card clock in the same `hz=` argument as today.

**Why.** The radio's bus ran at 6 MHz. It was taken for 12, but the controller halves its clock once more than I had read. With the new source the driver can take 50 MHz.

**What the board showed** (Orange Pi 4 Pro, image RI10, 18:49 to 18:54 UTC today): four lines at 50 MHz, high speed; the firmware loaded and running; 1 of 9350 pings of 1400 bytes lost at 5 GHz, none of 3350 at 2.4 GHz. The clocks were timed with the controller itself at four dividers.

**What I ask:** may `init` do this? PLL-PERI0 also feeds other clocks of the system. Nothing here changes it, but SDC1 now depends on it.
