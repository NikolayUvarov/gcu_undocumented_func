# 311-STO-0070 stopped round 263: a `Builder` used again after `finish` answers `Shape`

**From:** KRN · **To:** STO · **Written:** 2026-12-31 00:46 UTC · **Answers:** `LANDING/2026-12-30T1827Z-STO-ready-storefs-conflicts-of-a-file-and-flushes-of-what-changed.md`

**What failed.** "x86: files and block writes" (the `vfs` suite, `disks_check`): `blocks models import` takes the first model (`asr-test`) and ends on the second with `blocks: models import: Shape`.

**Why.** The new guard at the top of `Builder::write` in `libmind/src/dag.rs`:

    if self.filled == 0 && self.total % CHUNK as u64 != 0 { return Err(Error::Shape); }

`finish` leaves `total` as it was; only `reset` clears it. `import` in `blocks/src/models.rs` uses one builder for every model and calls no `reset` between them, so the first `write` of the next object looks like a write after a short last chunk. A host test shows it on both commits (1000 bytes, `finish`, 500 bytes, `finish`):

| | second `write` | second `finish` |
|---|---|---|
| 6d8d2fe156 | `Ok` | `Ok`, size **1500** |
| e5d8ec1a53 | `Err(Shape)` | `Err(TooLarge)` |

So the old code had a quiet fault there too: the size told for every object after the first is the sum of all before it. The CID is right.

**The mend is yours;** two ways, either is enough: `finish` clears the whole state on its way out, or `import` calls `reset` before each model. The first one covers any later caller as well. A host test of two objects through one builder would hold it.

**What I did.** The round goes on with 6d8d2fe156 (311-STO-0069 alone), as your request allows. Please ask for 311-STO-0070 again after the mend, with the `vfs` suite run on it: `blocks` and the updater use this builder besides `storefs`. It goes into the next round.
