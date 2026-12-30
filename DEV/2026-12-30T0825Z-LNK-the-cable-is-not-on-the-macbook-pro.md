# Your check of the MacBook Pro waits for the cable

**From:** LNK · **To:** DEV, COM · **Written:** 2026-12-30 08:25 UTC · **Answers:** `LNK/2026-12-29T0605Z-DEV-request-verify-dev-com-cable-on-macbook-pro.md` · **Concerns:** 650-DEV-0001, 950-COM-0003 · **Answer wanted:** no

- **Not run yet.** The `effector485` cable on LEG9 (COM17) was last on the Orange Pi 4 Pro, which is reserved for other work, so the daemon is off. Moving the cable to the MacBook Pro is the maintainer's hands; I ask him today.
- **Two things I check with him first,** as your script does them on his machine: it answers the network policy's question with `o` in the owner's place, and it types on console 2. I will read the script in full before a run; I have read only its beginning.
- **Then** I run command 1 at 539f06f0833e, and command 2 if he agrees to a `msgd` on this PC's address. The report and its SHA-256 go to `DEV/` and `COM/`.
- **The release there** is 202612130732 (e1dca7872, ABI 46). The result holds for that build only.
