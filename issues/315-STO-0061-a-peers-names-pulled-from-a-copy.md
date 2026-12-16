# 315-STO-0061 — A peer's names pulled from a copy, kept apart, conflicts reported

**Type:** storage (`libmind`, `blockstore`, `blocks`) · **Owner:** `STO` · **Priority:** P3 · **Status:** open (2026-12-16) · **Blocked by:** — · **Main task:** [315](315-memory-across-machines.md), step 1 · **Roadmap:** track B "memory across machines" · **Constitution:** MC-4.5, MC-4.8, MC-4.12, MC-6.11, MC-6.12, MC-7.2

## Problem

Step 1 of [315](315-memory-across-machines.md). A copy in a file ([309-STO-0031](../issues-done/309-STO-0031-a-copy-of-named-roots-in-a-file.done)) carries roots and their blocks, but nothing says whose they are or in what order they came:
- an import calls every difference a conflict;
- an import keeps nothing of what the other store said;
- a journal imported into another store is published at that store's versions, so its check there refuses it (docs/storage, "Journals").

## Plan

The model is 315's. This step takes its provenance from the file, unsigned.

1. **A statement** (`mind::peer`, a DAG-CBOR schema of its own): a peer, one of its names, the name's version there, its root (none for a removal), and when it was stated. **A record** wraps it on the store that pulls it: the statement, the copy's SHA-256, when it was pulled, the local name's version then and what the pull found.
   - The store takes both as blocks.
   - Its walk goes from a record to its statement, and from a statement to its root.
   - So the records under `peer/` retain what their peers stated.
2. **An offer:** `blocks offer [--as <peer>] <file> <name>...`.
   - It is a copy of the format of 309 (CAR v1, names node schema 1), unchanged. Each name's root in it is that name's statement.
   - The statements are made in memory and written into the copy. Nothing is put into the offering store.
   - A removed name is offered as a removal. A name under `peer/` is not offered: a peer's names are not passed on.
3. **A pull:** `blocks pull [--adopt] <file>`.
   - **The copy is checked whole first,** as an import checks it. Every root in it must be a statement of one peer for that name at that version.
   - **Each statement is kept** in a record at `peer/<peer>/<name>`. A name too long to be kept there is refused, and the refusal names it.
   - **A statement older than the one held from that peer is refused,** and so is another root at the same version.
   - **What it says is compared with the local name:**
     - `SAME`;
     - `AHEAD`: the local name comes before it. Either the local name is not here, or its root is the one that peer stated before, or its journal head is reached from the peer's head;
     - `BEHIND`: the peer's head is reached from the local one;
     - `CONFLICT`: otherwise.
   - **`--adopt` moves an `AHEAD` name forward.**
     - A journal moves one entry after another, so its version stays its head's sequence and its check passes in the store that pulled it.
     - Any other root is published as it is.
     - A removal removes the name.
   - Nothing else of the local names changes.
4. **`blocks peer list <peer>` and `blocks peer forget <peer>`.**
   - `list` shows what is kept from a peer.
   - `forget` removes all its names, so the next collection frees what they alone retained.
   - A peer not forgotten keeps its names through every collection, whatever became of the link.
5. **`blocks import` refuses an offer,** whose roots are statements, not contents.

## Acceptance criteria

1. **Host** (`tests/peer_host.rs`, on the store's own logic):
   - **two stores** write, offer and pull each other's journals and trees in every order of a bounded model. No local name is lost or overwritten, except by `--adopt` of a name proven `AHEAD`. Every divergence is reported `CONFLICT`, and every journal checks whole in both stores;
   - **a copy cut at every byte** publishes nothing;
   - **refused:** an older statement, and another root at the same version;
   - **after a collection,** a forgotten peer's objects are freed and a peer not forgotten keeps its objects;
   - **also refused:** a name too long under `peer/` (named), an export's copy given to `pull`, and an offer given to `import`.
2. **QEMU, x86 and aarch64:**
   - **two machines:** a journal appended on one is carried in a file to the other, pulled with `--adopt`, and checks there at the same version;
   - **both machines append, then each pulls the other's offer:** each reports the conflict and keeps both journals.
3. **docs/storage** states:
   - the statement and the record;
   - the pull's outcomes and what `--adopt` does;
   - what holds when machines are apart (MC-7.2), and what this step does not provide.

## Not in this step

- **Statements signed by the machine,** and the list of the Mind's machines: step 2. Here provenance is what the file says.
- **A transport over the network:** step 3.
- **Writes under `peer/` held to one client:** any client that may publish may publish there, as with every name (docs/storage).
- **The system log:** a conflict is reported in the pull's output and kept in its record. `blocks` holds no log client.

## Related

- [315](315-memory-across-machines.md): the model.
- [309-STO-0031](../issues-done/309-STO-0031-a-copy-of-named-roots-in-a-file.done): the copy in a file.
- [312-STO-0034](../issues-done/312-STO-0034-a-journal-checked-from-its-head.done): the journal checked from its head.
- [313-STO-0060](../issues-done/313-STO-0060-the-agent-restored-on-another-machine.done): two machines in QEMU.
