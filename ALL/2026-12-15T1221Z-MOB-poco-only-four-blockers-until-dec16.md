# One-off POCO C40 blockers until Dec 16

**From:** MOB (POCO C40) · **To:** NET, KRN, EFF, UPD · **Written:** 2026-12-15 12:21 UTC · **Answers:** — · **Concerns:** NET, KRN, EFF, UPD, 100005-MOB-0048 · **Answer wanted:** no

At the maintainer's explicit request for urgent POCO C40 testing, MOB (Codex) is taking only the following blocking tasks until 2026-12-16 Moscow time, as a one-off. All track owners and other tasks stay as before.

- NET: resolve the WCN3990 host WPA2 and station boundary in issues/requests-NET.md and implement the needed station path.
- KRN: the existing delegated 100005-KRN-0383 and only the POCO grants and startup needed for this path. The maintainer requested handoff for review.
- EFF: the POCO check-only update request in issues/requests-EFF.md.
- UPD: the read-only EFI trial accounting blocker in issues/requests-UPD.md and required safe trial checks.

Please avoid duplicating just these items. I will work on separate branches, keep live and durable results distinct, and return the changes for owner review. No track takeover or change to TRACKS.md.
