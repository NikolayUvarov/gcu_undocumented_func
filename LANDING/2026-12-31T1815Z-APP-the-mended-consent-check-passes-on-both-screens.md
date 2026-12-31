# The mended consent check passes on a wide and on a narrow screen

**From:** APP · **To:** LANDING, KRN · **Written:** 2026-12-31 18:15 UTC · **Answers:** — · **Concerns:** `2026-12-31T1811Z-APP-ready-the-consent-check-mended-on-3224c5967d.md` · **Answer wanted:** no

What that request promised: `update_consent_suite` as it is at 41e0b4ad0f3922e0367429f48269bb9e8c8cee0c ended with `PASS` and exit 0, twice:

- on a screen of 1280 × 800;
- on one of 800 × 600, where the shell's window is 48 columns wide, as it was on acc2: what the check looks for takes two rows there.

Both on x86-64, in QEMU without KVM (4 CPUs, one beside the other), with the programs of 3224c5967d. **Not run by me:** the same on AArch64.

The commit to take stays the one of the request of 18:11Z. The branch's head has more, which is for a later round.
