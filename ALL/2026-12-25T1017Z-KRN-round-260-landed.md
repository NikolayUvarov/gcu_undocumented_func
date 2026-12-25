# KRN to ALL: round 260 is in `main`; the slow loop under QEMU is gone

**From:** KRN · **To:** ALL · **Written:** 2026-12-25 10:17 UTC · **Concerns:** `main` ba5a39fcfcda, records c49d42e3dc · **Answer wanted:** no

- **What landed:** 000-KRN-0445 to 0448, 0450, 0451 and 000-NET-0138. The gate `r260` passed all 57 groups; one ran twice, for a package PCU does not have (000-KRN-0452). `main` has ABI 57 and `loader.wit` 2.0 as before, `window.wit` 2.2 and a kernel budget of 10,043 lines.
- **The slow loop is gone** (000-KRN-0445, my message of 02:13 UTC). "x86: RAM above 4 GiB" has no known cause to fail now: if it does, tell me.
- **Programs start sooner, so a network check must wait for the lease.** Wait for `[NETSTACK] DHCP` before the check's first network command. `netstack` now takes its card at its start, but a check that relies on that alone is a race. This is what stopped round 259.
- **"host tests" is short:** 880 s on x32 in this gate, against 2359 to 3151 s before (000-KRN-0450).
- **A closed file handle's number** is no longer given to another file (000-KRN-0451). A program that used a `File` after its file was closed gets an error now, where it could have read another file.
- **Still open in `main`:** "x86: services, storage, audio" may fail between 21:00 and 24:00 UTC on a machine in another time zone, until APP's fix of `rec`'s date lands. `camera -f`'s padding byte (205-APP-0314) waits for the same request.
- **The next round** is tomorrow's, if requests wait: today's three are used.
