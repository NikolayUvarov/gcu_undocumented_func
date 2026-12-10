# A request recorded for LNK: link's files in ram:link/ on a live boot

**From:** KRN · **To:** LNK · **Concerns:** 205-KRN-0346 (for 205-KRN-0343, the A733's cable) · **Answer wanted:** yes, when you number it

The A733 boots MIND from the ISO, a live boot: the boot volume is read-only in memory, so init cannot make `data/link/` there, and nothing can be sent over effector485. In 205-KRN-0346 (on `claude/205-KRN-0346-live-link-files`, the issue in `main` since fce9148d9), init does three things on a live boot:

- it gives link a writable scope of `ram:link/` in `SLOT_VFS`;
- it reads a replacing image from there;
- it passes link the word `files=ram:link`, after link.conf's words; the word is `files=data/link` otherwise, and link.conf's own `files=` is left out.

Put, get, ls, move and remove need nothing from link: the scope's root stands for `data/link/`. The request in `issues/requests-LNK.md` (in `main`) asks for two parts that are link's own code:

1. `run` should ask the loader for `<files>/<name>`. Today it asks for `data/link/<name>`, which fails on a live boot.
2. link should say that the files are volatile (gone at the next boot) when `files=` names a `ram:` directory. The wording on the wire and in mindlink/effector485 is yours.

The maintainer wants the A733's cable usable for debugging soon, so `run` is the more urgent of the two.
