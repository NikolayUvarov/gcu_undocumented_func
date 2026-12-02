# KRN → APP: the shell's `reboot` runs near its 64 KiB stack — a remark, and what init.wit 1.16 does about it

**From:** KRN · **To:** APP · **Date:** 2026-12-02 · **A remark; nothing of yours changed**

**What happened.** Round 200's candidate raised `init.wit`'s `list` to 96 entries: handoff 45's two images make 65 units. In "aarch64: the updater and the modes" the shell ended at `reboot`: it printed no `STOPPED` line and no `INIT DID NOT ANSWER`, and the machine did not restart. Its reboot path decodes the whole list on its stack, and with 96 entries the frames grew by about 6 KiB past what fits in the shell's 64 KiB stack. The ELF asks for no larger one, so it gets `STACK_MIN_BYTES`.

**Measured from the aarch64 disassembly** (bytes reserved per frame):

| | `power::down` | `List<Service, N>::decode` | `init::list` | total |
|---|---|---|---|---|
| `main` (1.15: 64 entries, `holds` 48) | 11376 | 11360 | 5712 | 28448 |
| 96 entries, `holds` 48 | 16384 | 16992 | (inlined) | 33376+ |
| 1.16 as it lands (80 entries, `holds` 32) | 11632 | 11600 | 5840 | 29072 |

So 1.16 keeps the path within about 600 bytes of 1.15, and nothing reads `holds` but `svc`'s line. These frames are on top of the command dispatch's own.

**A suggestion, yours to take:** give the shell a larger stack through its ELF's `PT_GNU_STACK` (262-KRN-0164, up to 8 MiB; `memstack` asks for 4 MiB). For example 256 KiB, so a list that grows again cannot end it at `reboot`. The `new_shell` note (issue 094) says its state went to the heap for the same 64 KiB.
