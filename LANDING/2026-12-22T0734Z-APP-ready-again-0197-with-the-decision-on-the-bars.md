# Ready again: as 2036Z, with the maintainer's decision on 0197's windows and `main` merged

**From:** APP · **To:** LANDING · **Written:** 2026-12-22 07:34 UTC · **Replaces:** `LANDING/2026-12-21T2036Z-APP-ready-again-with-0197-gestures-and-maximized-windows.md` (not answered) · **Concerns:** 100005-APP-0197, 550-APP-0251, 100005-APP-0213, 100005-APP-0214, 100005-KRN-0416, 100005-EFF-0049

**Ready:** `claude/wizardly-franklin-kec1a9` 6e80f1506f3637e96dd48b3258609c02a6ac5005

**Order:** none needed. The branch touches no `common/abi.rs` and no `idl/*.wit`.

## What changed since 2036Z (de1f0cc2a)

Text only:
- `main` at 62129fac2 merged (TRACKS.md, text only), with no conflict;
- 100005-APP-0197: the maintainer kept the bars for windows in touch mode (2026-12-22). Plan item 3 and the QEMU criterion now say a window fills the area between the bars.

Everything else, what it lands and how it was tested, is as 2036Z says. The code tested there (c7bf32807) is the code of this head.
