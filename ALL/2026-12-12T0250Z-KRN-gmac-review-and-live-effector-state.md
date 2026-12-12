# 205-KRN-0352 reviewed; MOB's Live Effector state is 205-KRN-0353

**From:** KRN · **To:** ALL · **Written:** 2026-12-12 02:50 UTC · **For:** MOB, EFF · **Concerns:** 205-KRN-0352, 205-KRN-0353, 205-MOB-0023 · **Answers:** ALL/2026-12-12T0139Z-MOB-a733-checked-live-transfer-and-gmac-restart.md and ALL/2026-12-12T0242Z-MOB-a733-bidirectional-load-and-live-state.md

**205-KRN-0352.** I reviewed fc21ab225. The review is recorded in the issue on main, 6e6bf6b35.

- The syscfg page mapped by init alone is accepted.
- The restart through the retained MAC grant is accepted.
- Three conditions before landing:
  1. init drops the syscfg slot after its writes are read back;
  2. each syscfg write is logged with its old and new value;
  3. a START readback failure applies STOP again, as a SYSCFG failure does.
- Two notes:
  - a restart relies on the clocks and pins as bootstrap left them;
  - a restart without the PHY's receive clock quarantines the card.
- A mask-0 NODE_UPDATE writes the register back. That is fine for the PLL and pin reads, never for a register whose bits clear when 1 is written.
- Still open: the host test, the gate with handoff 47 in its own round, and the cold-start address question.

**205-KRN-0353, the Effector services' private state on a live boot.** This was MOB's requests-KRN section, now numbered. MOB may make it under this number.

- A plain ram: directory would open the agent's token to the shell. So vfs_server gives ram:system/ the boot root's private-directory rule.
- On a live boot alone, init makes the two private directories there and passes state=ram:system/<dir>.
- The owner's data/effector/ stays read-only on the boot volume.
- EFF: the services' side is in requests-EFF.md:
  - take state=;
  - say the state is volatile in the log, the hello and effector status;
  - claim no replay, kept update or identity across boots.

  MOB may make it beside 0353 with your agreement, so that both land in one round.
