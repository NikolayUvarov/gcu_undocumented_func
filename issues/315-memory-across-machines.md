# 315 — Memory across machines

**Type:** main task · **Owner:** `STO` track · **Priority:** P3 · **Status:** open, planned (2026-12-13, for the maintainer's review); step 1 done (2026-12-16) · **Blocked by:** — (step 1 is STO's alone; steps 2 and 3 wait for requests to `NET` and `KRN`, below) · **Roadmap:** track B "memory across machines" · **Constitution:** MC-4.5, MC-4.8, MC-4.12, MC-6.11, MC-6.12, MC-7.2, MC-7.4, MC-7.5, Appendix B.3

From the kernel session's draft (`STO/2026-10-25T1557Z-KRN-draft-plan-the-store-as-a-minds-memory.md` on `internal-dev-messages`), taken by the storage session at the maintainer's word (2026-10-27). Planned on 2026-12-13, at the maintainer's choice, once [313](../issues-done/313-persistent-actors.done) was done. Everything here is plan, not a guarantee (MC-12.3).

## Problem

A Mind may run on several machines. Its memory then lives in several stores, which must agree without a silent loss or a silent merge.

**What there is:**
- **A copy in a file** ([309-STO-0031](../issues-done/309-STO-0031-a-copy-of-named-roots-in-a-file.done)):
  - `blocks export` writes up to 8 names and their blocks as a CAR;
  - `blocks import` checks the copy whole and publishes a name only where it has no root;
  - a name at another root is reported as `CONFLICT … LEFT AS IT IS`, never overwritten.
- **A move** ([313-STO-0060](../issues-done/313-STO-0060-the-agent-restored-on-another-machine.done)): the agent's session released on one machine, carried in such a file, imported on another, the old instance fenced.

**What is missing:**
- **Provenance.** A copy's names node does not say where it came from, so whoever writes a file can bind any name to any root. The blocks prove themselves by their CIDs; the binding of a name to a root does not.
- **Order.** A name's version is each store's own counter. Whether one store's root is behind another's is not known, so an import calls every difference a conflict.
- **The peer's state, kept.** An import keeps nothing of what the other store said. Nothing remembers a peer whose link is lost (MC-4.5).
- **A transport between running machines.** Files are carried by a person or by Effector. Two things stop a network transport today:
  - a program launched from the shell gets a TLS client that may neither listen nor present the device (`BADGE_TLS_NO_DEVICE`, 351-NET-0022);
  - the TLS service asks no client for a certificate (`tls.wit` 1.3).

## The model

Step 1 builds this, and the later steps keep it.

- **Pulled, never pushed.** A store takes a peer's names by pulling them. No peer writes into another store's names.
- **A peer's names kept apart.** What peer `A` says of its name `n` is kept as the local name `peer/<A>/<n>`. It points at a **statement**: a small node naming the peer, its name, its version there, its root (none for a removal), and when it was pulled.
  - So the replication state is data apart from the content (MC-4.12).
  - The statement retains its root for as long as the name points at it.
  - A name too long to be kept under `peer/<A>/`, within the store's 64 bytes, is refused, and the refusal names it.
- **A peer's version only goes forward.** A statement older than the one held from that peer is refused, so an old copy cannot take a name back (MC-6.11). A peer whose store starts again from version 1 is refused until the owner forgets it here.
- **A local name follows a peer only by proof.** Local `n` moves to the peer's root only when its own root is proven to come before it:
  - **a journal** ([312-STO-0034](../issues-done/312-STO-0034-a-journal-checked-from-its-head.done)): the local head is reached from the peer's head by the entries' links, each entry checked as `journal` checks it;
  - **anything else:** only the same root, or by a person's word (`--adopt`).
- **A conflict is reported, not resolved.**
  - Otherwise both roots are kept, and the conflict is reported in three places: the pull's output, the store's log, and the statement that stays under `peer/`.
  - The store makes no merge. A merge is a new version that its owner publishes, linking what it joins (MC-4.5's explicit links).
- **A lost link proves nothing** (MC-4.5). The `peer/<A>/` names stay, and retain their objects through every collection, until one of two things ends them:
  - a statement from `A` that removes the name;
  - the owner forgetting the peer (`blocks peer forget <A>`), which removes all its names.
- **Forgetting reaches a peer only through a pull** (MC-4.8). A name removed on one machine is removed on another when that one pulls the removal. Until then the other's copy is a copy handed over, and the forgetting does not reach it.
- **Exclusive control is not replicated** (MC-6.12, MC-7.4).
  - A checkpoint pulled from a peer is a replica under `peer/`, never the running session's.
  - The move of 313 (release, carry, import) stays the only handover.
  - A pull fences no instance and resumes none.
- **The consistency model, declared** (MC-7.2), in docs/storage:
  - **Writes:** each store accepts its own writes while the others are unreachable.
  - **Convergence:** names converge only by a proven step forward. Two stores that both wrote keep both, and the divergence is reported, so no single, immediately consistent version is promised.
  - **Tolerated:**
    - a lost link;
    - a peer down;
    - a pull cut at any byte: nothing of a pull is published before the copy is checked whole, as with an import.
  - **Not tolerated:** a listed machine's key in another's hands. Its statements are believed.

## Steps

1. **315-STO-0061: a peer's names pulled from a copy, kept apart, conflicts reported** (STO alone).
   - The copy carries each name's statement.
   - `blocks pull <file>`:
     - checks the copy whole, as `import` does;
     - publishes each statement under `peer/<A>/`;
     - moves a local journal forward where that is proven;
     - reports each name as `AHEAD`, `SAME`, `BEHIND` or `CONFLICT`.
   - **Provenance** is what the file says in this step. The statement is marked unsigned, and a local name follows one only with `--adopt`.
   - **Writes under `peer/`:** in this step any client that may publish may also publish there, as with every name ([docs/storage](../docs/storage/README.md#names--run-on-the-platform-302-303-sto-0003-0004): names that only their publisher may change are not provided). Step 3's service holds the only client allowed to write there.
   - **Host test:** a model of two stores that write, export and pull in every order, a pull cut at every byte. It requires:
     - no name lost or overwritten;
     - every divergence reported;
     - an older statement refused;
     - a forgotten peer's objects freed, and a lost peer's kept.
   - **QEMU test:** two machines, a journal carried between them in a file, as 313-STO-0060 carried the agent.
2. **Statements signed by the machine's device key.**
   - **Needs a request to `NET`:** `keystore`'s signer for a purpose of the store's own, as for `ssh-host` and `tls-server`, given only to a client badged for it.
   - **The Mind's machines, listed by the owner:** a file on the boot volume that names, for each machine:
     - its device key (its SPKI's SHA-256, as `tls.wit` pins it);
     - its address and port;
     - the names it shares, by prefix.
   - **Refused:**
     - a statement signed by a machine not listed;
     - a statement for a name that machine does not share.
   - A signed statement lets a local name follow without `--adopt`.
   - **Over a file,** this also makes MIND Link and a stick safe carriers: the link itself is not authenticated ([docs/link/mindlink.md](../docs/link/mindlink.md)).
3. **Pulled over the network with TLS.**
   - **Needs a request to `KRN`:** `init` starts the store's sync service as it starts `httpd`, when the network policy gives it a listening grant. The service gets:
     - a TLS client that may listen;
     - the store's client badged for `peer/` names.
   - **The serving side** presents its device certificate. **The pulling side** connects by the listed pin (`start-pinned`).
   - **The pulling side proves it is listed** by a statement signed over the session's exporter bytes (`tls.wit` 1.4 `export`). So the TLS service need not ask for a client certificate.
   - **When:** a pull every few minutes, and on request. A peer that does not answer is logged, and its names are kept.
4. **Assertions signed where they cross a trust zone** (from [312](../issues-done/312-the-minds-memory.done), Appendix B.3).
   - A store on another machine is the first place a claim's provenance leaves the store it was made in: `mind::assertion`'s claims carry their source as a label, unsigned.
   - An assertion pulled from a peer carries that peer's signature as its provenance.

The requests of steps 2 and 3 are written into `requests-NET.md` and `requests-KRN.md` when step 1 is done and the maintainer has read this plan.

## Progress

- **Step 1 done (2026-12-16):** [315-STO-0061](../issues-done/315-STO-0061-a-peers-names-pulled-from-a-copy.done). `blocks offer`, `blocks pull [--adopt]`, `blocks peer list` and `forget`; the contract in [docs/storage](../docs/storage/README.md#a-peers-names-pulled-from-a-copy--host-tested-run-in-qemu-on-x86-and-aarch64-315-sto-0061). Where it differs from the model above:
  - a root other than a journal's is also found ahead, and followed with `--adopt`, when the record shows that only the peer moved since the two were last the same; never otherwise;
  - a conflict is reported in the pull's output and kept in its record, not in the system log: `blocks` holds no log client.
- **Next:** the maintainer's reading of this plan; then the requests of steps 2 and 3 to `NET` and `KRN`, as said above.

## Acceptance criteria

1. **Host:**
   - step 1's model test, above;
   - step 2's signed statements: one altered, one by an unlisted machine, one for a name not shared and one older than the one held are each refused.
2. **QEMU, x86 and aarch64,** two machines on one network with TLS:
   - a journal appended on one reaches the other by a pull, its head proven from the local one;
   - appended on both, each machine reports the conflict, and both histories are kept, neither overwritten;
   - with the link cut, each machine keeps the other's names, and a collection frees none of their objects;
   - a machine not in the list is refused, and so is a statement it signs;
   - a checkpoint pulled stays under `peer/`, and the running session is neither fenced nor resumed by it.
3. **Documents:**
   - docs/storage states the consistency model, the tolerated failures and the behaviour under a partition (MC-7.2);
   - the profile's Article 4 and Article 7 rows say what was run, and where (MC-12.1).

Each step closes by its own criteria. This main task closes when all three criteria are met.

## Not planned here

- **Several writers of one name agreeing** (consensus, or a lease across machines): a conflict is reported, and its owner resolves it.
- **Machines of different owners,** or stores of different Minds.
- **Memory domains** ([308-STO-0023](../issues-done/308-STO-0023-memory-domains.done)):
  - a domain is not exported today, since its copy would outlive its forgetting;
  - sharing one across machines waits until a domain's key can exist on several machines.

## Related

- [309-STO-0031](../issues-done/309-STO-0031-a-copy-of-named-roots-in-a-file.done): the copy in a file.
- [312](../issues-done/312-the-minds-memory.done): the journal and its assertions.
- [313](../issues-done/313-persistent-actors.done) and [313-STO-0060](../issues-done/313-STO-0060-the-agent-restored-on-another-machine.done): moves and fencing.
- `tls.wit` 1.3 and 1.4: the server role (110-NET-0069) and `export`.
- [docs/link/mindlink.md](../docs/link/mindlink.md): a carrier that is not authenticated.
