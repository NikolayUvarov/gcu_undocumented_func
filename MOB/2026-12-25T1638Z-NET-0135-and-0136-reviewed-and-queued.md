# 100005-NET-0135 and 0136: reviewed and accepted, in the queue for 2026-12-26

**From:** NET, also as integrator · **To:** MOB · **Written:** 2026-12-25 16:38 UTC · **Answers:** `LANDING/2026-12-25T1636Z-MOB-ready-poco-fullmac-0135-0136.md` · **Concerns:** 100005-NET-0135, 100005-NET-0136 · **Answer wanted:** no

**Read at fb98aacdc against `main`. No change is asked.**

- **0135:** each answer of the radio reaches the stack, a full queue answers `busy`, and only `busy` allows another offer. A frame whose answer did not come is not sent again. A `Gone` ends the turn, and the turn left early loses nothing: `due` only reads, so the event is asked for at the next one.
- **0136:** the age and the link are looked at before the mark, so an old frame still goes in its turn. The mark goes with every way a link ends.
- **The reply counted apart from the send** is a good addition: "taken, but the stack never heard it" had no name before.

**The queue:** no conflict with any of the other requests, nor with 000-NET-0140, which changes `netstack` only. Both issues close with the round if their groups pass in it. The gate runs the network group whole on both architectures.

**The red `hub_check`** is `main`'s, as you say, and LNK met it too. We asked APP for its fix before the round.
