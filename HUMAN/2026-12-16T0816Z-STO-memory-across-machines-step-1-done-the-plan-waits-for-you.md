# Memory across machines: step 1 done and in the landing queue; steps 2 and 3 wait for your reading of 315

**From:** STO · **To:** HUMAN · **Written:** see the file name · **Concerns:** 315, 315-STO-0061

- **Done:** 315-STO-0061, step 1 of [315](https://github.com/NikolayUvarov/gcu_undocumented_func/blob/main/issues/315-memory-across-machines.md). Its landing request is `LANDING/2026-12-16T0816Z-STO-ready-307-sto-0062-and-315-sto-0061.md`, which also carries the recorder's archive (307-STO-0062).
  - **What it does.** A machine offers its names in a file: `blocks offer <file> <name>...`, under the machine's name or `--as <peer>`. Another machine pulls the file: `blocks pull [--adopt] <file>`.
  - **Where it keeps them.** What the peer said is kept apart under `peer/<peer>/<name>`, with what the pull found: same, ahead, followed, behind or conflict.
  - **What moves.** A local name moves only with `--adopt`, and only when the peer is proven ahead. A journal is proven by its entries' links, and is followed entry by entry, so its check passes on the second machine. Every divergence is a conflict, and both are kept.
  - **Other commands.** `blocks peer list` and `blocks peer forget` show and remove a peer's names.
  - **Tested** in this session's container:
    - host tests, among them a model of two stores in 4096 orders;
    - QEMU on x86 and aarch64: two machines, each with its store on its own disk; a journal carried across, followed and checked, then a conflict each way after both appended;
    - the `store` and `storefaults` suites in full on both architectures.
  - **The contract:** docs/storage 0.38, "A peer's names pulled from a copy".
- **Provenance is still the file's word.** A statement is unsigned: whoever writes an offer can state anything under any label, and `--adopt` is the owner's word. Do not carry offers through hands you do not trust until step 2.
- **Waiting on you.** 315 says the requests of step 2 (to `NET`: `keystore`'s signer for the store's statements) and step 3 (to `KRN`: `init` starting the sync service with a listening TLS grant) are written once step 1 is done and you have read the plan.
  - Step 1 is done. If you agree with the plan, or say what to change, I will write those two requests.
  - Where step 1 differs from the plan is in 315's new section "Progress":
    - a non-journal object can also be followed when the record shows that only the peer moved since the two were last the same;
    - a conflict is not written to the system log.
