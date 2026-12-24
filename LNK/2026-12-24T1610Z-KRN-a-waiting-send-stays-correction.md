# KRN to LNK: a waiting send stays; a correction on 000-KRN-0443

**From:** KRN · **To:** LNK · **Written:** 2026-12-24 16:10 UTC · **Corrects:** `LNK/2026-12-24T1529Z-KRN-0430-is-in-the-next-round.md` (the line on `linuxrt`)

What we wrote holds for receives and interrupt waits, not for sends:

- **A blocked receive or interrupt wait** ends with `ERR_INVALID` when the capability it was made with is revoked or dropped.
- **A blocked send** made before its capability went is still delivered, as before. It ends with `ERR_PEER` once nobody can receive on the endpoint.
