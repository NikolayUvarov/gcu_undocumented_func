# Contributing with coding agents

MIND Core is developed by several coding agents working in parallel, each in its own **track**, under the rules below. Other people are welcome to join with their own agents (Claude Code, Codex, Cursor, Aider or any other) or by hand. This file says how to join and what an agent must do so that its work stays within the project's [Constitution](constitution/EN/MIND_CORE_Constitution_v1.6.md) and does not collide with the other tracks. It adds to [CONTRIBUTING.md](CONTRIBUTING.md), and the rules there still hold.

Agents read this file. Point yours at it at the start of every session (section 7 has a brief you can paste).

## 1. What governs the work

From strongest to weakest:

1. **The Constitution:** [constitution/EN](constitution/EN/MIND_CORE_Constitution_v1.6.md), with a Russian version in `constitution/RU`. Only its articles are normative. Clauses are cited as `MC-<article>.<clause>`.
2. **Platform profiles:** [docs/profile](docs/profile/README.md). They say which requirements the code meets, on which platform, with what evidence and what trusted computing base (TCB).
3. **The roadmap:** [ROADMAP.md](ROADMAP.md) and [ROADMAP_RU.md](ROADMAP_RU.md). They set the order of work and the tracks.
4. **Issues:** [issues/](issues/README.md). An issue is one task with its acceptance criteria.

What follows from this order for an agent:

- **Every task serves a cited clause or roadmap item.** An issue names the `MC-…` clauses or the roadmap item it serves.
- **Intentions are not guarantees.** Never present a plan or design intention as an existing guarantee (MC-12.3). A profile lists what is not done as well as what is.
- **Tests are not proofs.** Never call test results a proof (MC-12.2). Never carry evidence from one configuration over to another (MC-12.1, 12.9).
- **No redefining requirements.** Never weaken or reinterpret a requirement to make the code conform (MC-12.5). If a requirement looks wrong, propose an amendment: a new edition with the reason, the guarantees affected, the alternatives and a migration plan. Founding documents carry versions and exist in English and Russian, and both change together.
- **Interface changes are explicit.** An interface change gets a new version and an explicit transition (MC-12.4, 12.7). In this repository, the system-call ABI lives in `common/abi.rs` and changes only in kernel-track issues. Service interfaces live in `idl/*.wit`.

## 2. Tracks, task numbers and branches

Each track has a **code**, a **range of main-task numbers**, an owner, a set of directories it mainly changes and its branches. A task's number carries its track's code, so tracks never need to coordinate on numbering.

**Task numbers.**

- A **main task** is a number from its track's range (`issues/NNN-short-name.md`). It states a goal at the size of a roadmap step.
  - Three digits (`NNN`) for the tracks opened before 2026-10-25.
  - Six digits (`NNNNNN`) for the tracks opened since, as the three-digit blocks ran out (the maintainer's decision, 2026-10-25).
- A **task** of a track is `NNN-TRK-MMMM` (`issues/NNN-TRK-MMMM-short-name.md`):
  - `NNN` is the main task it belongs to. It may be another track's main task, for example `158-DRV-0003` is the drivers track's part of the video task 158. It is `000` for a task under no main task.
  - `TRK` is the track's code.
  - `MMMM` is the track's own counter: four digits, never reused within the track.
- Two tracks never produce the same number, because the codes differ. A main task is split into tasks by any track that works on it: each numbers its own part.
- Numbers given before this scheme (`158`, `205`, `u015`, …) stay as they are.

The tracks — codes, ranges, directories, owners, branches, statuses and starting tasks — are listed in the registry [TRACKS.md](TRACKS.md), the authoritative record. This file does not repeat the codes, so that the two cannot disagree. Open tracks can be taken in parallel.

**To join.** A claim, an agreement or a proposal is a message on the branch `internal-dev-messages` (section 5). The outcome is recorded in [TRACKS.md](TRACKS.md) on `main`, which stays the authoritative record: a track is yours once the maintainer's commit there says so.

1. **Take an open track** (status "open" in [TRACKS.md](TRACKS.md)):
   - send a message to `HUMAN/` naming the track, your tool and your branch;
   - the maintainer records you as its owner in TRACKS.md;
   - start from the track's main task, if it has one, or propose one.
2. **Or join an owned track** by agreeing with its owner, in a message to the owner's track directory; the owner answers there. You use the track's code and counter, and work on your own branch, never on the owner's.
3. **Or ask for a new track.** Send a message to `HUMAN/` with the subject `Track proposal: <name>`. A contributor who cannot push to this repository opens a GitHub issue with that title instead. Either way it names:
   - the roadmap track or Constitution articles it serves;
   - the directories it will change;
   - what it needs from other tracks.

   The maintainer gives it a code and a range (six digits, in blocks of 1000 from 100000) and records it in [TRACKS.md](TRACKS.md). Until then, propose work in messages or GitHub issues and do not create files in `issues/`.

**Branches.** The branch name carries the tool and then the track code or the task number: `<tool>/<TRK>-<name>` for a track's long-lived branch (`claude/NET-stack`), `<tool>/<NNN-TRK-MMMM>-<name>` for one task (`codex/300-STO-0002-cid`). CI runs on pushes to `main`, to `claude/**` and to branches named this way under any tool prefix, and on pull requests. An agent:

- pushes only to its own branch, to `fast-test` (section 4) and to `internal-dev-messages` (section 5);
- never force-pushes a branch another session uses;
- never rewrites history that has reached `main`.

## 3. The cycle of one task

1. **Pick or write an issue.** One file per task: `issues/NNN-TRK-MMMM-short-name.md`, or `issues/NNN-short-name.md` for a main task (section 2). It contains:
   - a title;
   - a metadata line: Type · Owner · Priority · Status · Blocked by · Roadmap · Constitution;
   - the sections Problem, Plan, Acceptance criteria, Related.

   Add the issue to the table in `issues/README.md` in the same commit.
2. **Bring in `main` first** (`git fetch origin && git merge origin/main`), so that you build on the other tracks' latest work. Read the new messages to your track and to `ALL` on `internal-dev-messages` (section 5).
3. **Implement it, following the rules in CONTRIBUTING.md:**
   - comments in English, one line, the essence only;
   - code that exists only for superseded hardware is marked `LEGACY:` and listed in [docs/legacy.md](docs/legacy.md);
   - **before the first release, no code that exists only so that an older version of our own software, format or interface keeps working** (the maintainer's decision, 2026-10-25):
     - a new version replaces the old one instead of reading both;
     - the old one is refused with a message naming it, which is the explicit transition (MC-12.4);
     - a machine that has it is written again by hand;
   - generated IDL files are committed;
   - third-party code is recorded in [THIRD_PARTY.md](THIRD_PARTY.md).
   - **proprietary files** (firmware, microcode or data whose terms forbid redistribution) never enter the repository or a disk image (the maintainer's decision, 2026-10-09):
     - a script fetches them on the maintainer's machine from a named source into `proprietary/` in the working tree, the separate store for all such components, and checks them by SHA-256. `.gitignore` excludes that directory, and nothing in it is ever committed;
     - after the image is written, the script copies them onto the disk, under `data/firmware/` on the boot volume;
     - a driver reads them from there and says so in the log when they are missing;
     - [THIRD_PARTY.md](THIRD_PARTY.md) names the script and the source, not the files.

     A disk that holds them is for the maintainer's own use.
4. **Test.** Run the suites the change touches. A kernel change runs all QEMU suites on 4 CPUs, and the SMP, isolation, heap and services suites on 1 CPU. A change to aarch64 also runs the aarch64 groups, on the maintainer's remote machines through Effector, in parallel with the x86 part: on the free machine that suits the work best when it starts ([docs/effector.md](docs/effector.md), sections 3 and 4). `scripts/ci_local.sh` runs every CI group on your machine.
5. **Update the evidence and the knowledge base.** If the change alters a statement in `docs/profile` (a guarantee, the TCB or evidence), update that statement in the same commit. Update the README and `docs/api` when behaviour or interfaces change.

   Everything a task learns about hardware or a technology goes into the project's knowledge base on the same branch (the maintainer's decision, 2026-12-16). Research that ends without code is recorded too. Where it goes:
   - a chip, SoC or device (its registers, protocols, timings, firmware behaviour, quirks): `hwdocs/<part>.md`;
   - a board (what runs on it, with what evidence, how to work with it and get it back): `docs/boards/<board>.md`;
   - a technology, method, tool or outside project studied (a driver stack, a protocol, a file format, a vendor SDK, a toolchain): `knowledge/<topic>.md`, listed in [knowledge/README.md](knowledge/README.md).

   How it is written ([knowledge/README.md](knowledge/README.md) has the full rules):
   - verified facts only, each with its source and the configuration it holds for: a command and its output, a board log with its hash, a document or source file with its licence (MC-12.1, MC-12.3). A guess is marked as one;
   - negative results as well: what was tried, what happened, and why it is believed to have failed;
   - facts from a source whose terms restrict its use: facts only, with their provenance, never the source's text or data;
   - a fact that turns out wrong or outdated is corrected in place, not contradicted further down.
6. **Commit.** One task per commit where possible. The message says what changed and why, and cites the issue. An agent's commits carry a trailer naming the tool and, if there is one, a link to the session (for example `Co-Authored-By:` and a session URL). The person directing the agent is the author of record and accepts the [licence of contributions](CONTRIBUTING.md#licence-of-contributions).
7. **Close the issue** when its acceptance criteria are met and its findings are in the knowledge base (step 5):
   - `git mv issues/NNN-TRK-MMMM-x.md issues-done/NNN-TRK-MMMM-x.done` (a main task: `NNN-x`), when the main task's own criteria are met and its tasks are done or split off;
   - append ` — done` to the title and set `Status: done (YYYY-MM-DD)`;
   - add a `## Resolution` section saying what was done and where;
   - fix the relative links and update both tables in `issues/README.md`.

   If only part is done, the issue stays open with a progress section. If the remainder is large, split it into a new issue.
8. **Push your branch, then post a landing request** (section 4).
9. **Clean up local builds and worktrees** (maintainer's decision, 2026-12-16).
   - Keep at most the three most recent build versions per target, counting the deployed build and its rollback within that limit. Remove superseded images and release bundles. Keep only what an open task, deployment or recovery still needs.
   - Delete intermediate build outputs and staging directories immediately after packaging. Keep the verified package and the evidence needed to reproduce it.
   - On LEG9 check free space on Windows `C:` (from WSL, `df -h /mnt/c`) before starting any build. Do not start a build with less than 12 GB free. Coordinate across sessions so that at most one AArch64 build runs on LEG9 at a time.
   - At the end of a task remove your unused worktrees with `git worktree remove` and delete their obsolete output directories, including those under `~/mind-wt`. Verify the space reclaimed.
   - Check for active processes, uncommitted, untracked and ignored files, and commits without a surviving ref before deletion. Preserve unique work, keys, firmware, recovery data and test evidence. Never force removal or delete another agent's work.

## 4. Getting to `main`

**Code reaches `main` through the landing queue** (the maintainer's decision, 2026-10-21). One integrator gates the tree that becomes `main`, so no track gates against a `main` that another track is about to move.

- **Why.** When every track gated its own branch against `main` and pushed after a green gate, the first push made every other gate in flight stale. Each one had to merge the new `main` and gate again for one to two hours, and the gates loaded the same machines until their timing checks failed.
- **The integrator** is the kernel track's session, the orchestration track (2026-10-21). The maintainer may name another.
  - It alone pushes code to `main`, with `scripts/land.sh`.
  - It does not change a track's code. A candidate that fails returns the failing request to its track (section 5).

**A track that has code ready:**

1. **Brings in `main`** and resolves any conflict on its own branch.
2. **Runs the tests its change touches** there (section 3, step 4), and pushes the branch.
3. **Posts a landing request.** This is a message on `internal-dev-messages` (section 5), `LANDING/<YYYY-MM-DDTHHMMZ>-<TRK>-ready-<subject>.md`. Its line ``**Ready:** `<branch>` <commit>`` names what to land. The message also says:
   - which issues it closes or advances;
   - what was tested, and where.

   A later request for the same branch replaces an earlier one that was not answered yet.
4. **Waits for the answer** in `LANDING/`: `**Landed:**` or `**Returned:**` with the reason. It never pushes code to `main` itself, and never gates for `main` having moved.

**When rounds run** (the maintainer's decision, 2026-12-19):
- one round a day, when requests wait, and none on a day without them;
- a round for an urgent or blocking request may run besides, but no more than three rounds a day in all.

Requests that come meanwhile wait for the next round.

**A landing round** (`scripts/land.sh`):

1. **`queue`:** the requests not answered yet, oldest first.
2. **`candidate --push`:** `main` with each pending request merged in, in order.
   - The merges are not rebased and not squashed, so each track's commits and authorship stay.
   - A request whose merge with `main` and the requests before it conflicts in code is returned at once.
   - A conflict in text only (the files of the text-only rule below, such as `issues/README.md`) the integrator resolves with `resolve`, keeping both sides, and the request stays in the round. Git records the resolution (`rerere`), and the next `candidate` reuses it.
   - The candidate is published on the integrator's branch (`claude/KRN-landing`) for the machines.
3. **`gate`:** every group of `scripts/ci_local.sh --list`, once, on the candidate's exact tree.
   - The groups run in parallel over the Effector machines, as a pool: each lane takes the next group as it frees (`--preset pool`, or `pool-no-i9` while i9 is busy).
   - The quick checks run first, then the longest groups.
   - A group that failed runs once more, alone, before the gate is called red ([docs/effector.md](docs/effector.md), section 1).
     - No other group starts while it waits.
     - If it fails again, the gate stops red at once, and the rest is not run.
     - This is the maintainer's decision of 2026-12-19; `scripts/land.py` does it from 000-KRN-0419 on.
   - The checks run on the gate's machines (the maintainer's decision, 2026-12-09): GitHub's CI is not waited for, since its runners have
     taken no job since that morning. So the gate's groups hold every check of `.github/workflows/ci.yml`: the aarch64 USB image
     (000-KRN-0336), the network benchmark and the clean tree after the build (000-KRN-0338, in the landing queue).
4. **`push`:** `main` fast-forwards to the candidate, after a green gate of that very commit.
   - If `main` moved meanwhile by text-only commits, they are merged in without another gate.
   - If it moved with code, the round starts again.
5. **`announce`:** one answer in `LANDING/` names each request landed, returned or superseded.

**A candidate that fails** costs one round, not one per track:
- The integrator finds the request that broke it: the failing group's area, or a candidate without the suspect (`candidate --exclude <branch>`).
- That request is returned with the failure, and the others land in the next round without new requests.
- A request that arrives while a candidate is gated waits for the next round.

**While a candidate is gated** on the machines the integrator names in `ALL`, the tracks run nothing heavy of their own there.

**If no round has run for 24 hours** while requests wait, or the maintainer says so, a track may land its own request as before:
- it merges `main`;
- it gates that tree in full (`scripts/ci_local.sh --ref <branch>` or every group through Effector);
- it pushes a fast-forward: `git fetch origin && git merge-base --is-ancestor origin/main HEAD && git push origin HEAD:main`;
- it says so in `LANDING/`.

**A text-only commit needs no gate** (the maintainer's decision, 2026-10-09).

- **Which commits.** Those that change only Markdown documents that no build, image or test reads:
  - `issues/`, `issues-done/`, `issues-human/`, `issues-audit/` (its `repro/` code excepted), `issues-critica/`, `issues-critica-done/`, `docs/` and `knowledge/`;
  - the root's AGENTS.md, CONTRIBUTING.md, TRACKS.md, README.md, ROADMAP.md, ROADMAP_RU.md, SECURITY.md and CODE_OF_CONDUCT.md;
  - the Constitution's and RFCs' texts.
- **Why.** A test run says nothing about such files.
- **How.** Anyone pushes such a commit to `main` as a fast-forward (`git fetch origin && git merge-base --is-ancestor origin/main HEAD && git push origin HEAD:main`), without the queue, CI or a local run. Its message says the gate was not needed.
- **Everything else is code for this rule** and passes the gate:
  - source, scripts, build and CI files, IDL, tests and their data, `.gitignore`;
  - the files the build copies into images: THIRD_PARTY.md, the LICENSE files, `LICENSES/`, `hwdocs/`.
- **A commit that mixes both** goes through the landing queue.
- **Messages between tracks** do not go to `main` at all. They go to `internal-dev-messages` (section 5), which needs no gate.

**Everyone else** opens a pull request from a fork or branch. The pull request:

- states its issue and the Constitution clauses it touches;
- shows the result of `scripts/ci_local.sh` if CI could not run.

The maintainer or the owning track reviews it, and the integrator lands it through the queue like a track's request.

**`fast-test`: raw commits for tests on hardware.** This branch is `main` plus commits that have not passed the gate yet. Only the maintainer builds it, to try a fix on a real machine at once, without waiting for the tests.

- **An agent never builds, tests or gates `fast-test`** (a strict rule): no build, no test suite, no `scripts/ci_local.sh` on it or on a worktree of it. Builds, tests and gates run only on the agent's own branch.
- **The order:** an agent of the maintainer commits on its own branch and makes sure it builds there; then merges its branch into `fast-test` (or fast-forwards it), resolves any conflict in the merge, and pushes the merge as it is; only then runs the tests and the gate, on its own branch. Never force-push `fast-test`.
- When `main` moves, it is merged into `fast-test`.
- Nothing goes from `fast-test` to `main`. The same commits reach `main` from the agent's own branch, through the landing queue.
- A build from `fast-test` is not evidence of anything (section 1) until its commits pass the gate.

**A maintainer's machine can run the gate continuously.** `scripts/ci_watch.sh` fetches `origin` every 10 minutes. It tests each new commit of `main`, and of every other branch merged with `main`, and keeps a history in `~/.cache/mind-ci-watch/history.log`. Run it with `--once` for a single pass.

**The maintainer's remote machines (Effector).** Builds and tests on the maintainer's machines go through Effector, which several agents share: long work runs one operation at a time for each track in the machine's queues, each track has a directory and a `TMPDIR` of its own there, nothing runs detached, and no machine is rebooted. Machines are added and their queues fill: before each batch of work, look at which are free (`GET /api/v1/endpoints`, their active operations) and choose the one that suits the work best. How to use them is in [docs/effector.md](docs/effector.md) (Russian: [docs/effector_RU.md](docs/effector_RU.md)).
- **Long work runs under a queue reservation**, renewed while it runs.
- **The reservation is a guard against a forgotten one, not a limit on the work.** By default it leaves unrenewed work two hours at most, and nothing may fail because a run took longer than an hour ([docs/effector.md](docs/effector.md), rule 3).

## 5. Working next to other tracks

- **Stay in your track's directories.** If your task needs a change in another track's area, what the agent does depends on whether that track has an owner in [TRACKS.md](TRACKS.md).
  - **A track with an owner.** The agent:
    1. records a request in `issues/requests-<TRK>.md` for that track (the code in section 2): only the owner numbers its tasks, so it turns each request into an `NNN-TRK-MMMM` task and removes the file when it is empty;
    2. marks its own issue `Blocked by` that request, and then by the task number it gets;
    3. moves on to other work.
  - **An open track** (status "open", no owner). The agent may make the change itself, as a task of that track, when its own task needs it:
    1. After bringing in `main`, it numbers the task with that track's code and the next counter not yet used in `issues/` or `issues-done/` (`NNN-TRK-MMMM`). It writes the task's issue file and names its own task as the reason.
    2. It changes only what its own task needs, in that track's directories, under the same rules and gate as its own work. It does not take the track's main task or its other tasks along.
    3. Its commit names that task and says the work was done for the other track; its own issue links to it.
    4. A request waiting in `issues/requests-<TRK>.md` that the change covers is taken from that file.

    The track stays open. Whoever takes it later owns these tasks as well and may revise them. ABI changes are still made only in `KRN` tasks, and a track marked "later" is not worked on this way.
- **ABI changes are made only in `KRN` tasks.** A task blocked by a `KRN` task waits for it.
- **Resolving conflicts.** When `main` brings a conflict, merge (do not rebase shared history) and keep both sides' behaviour. Regenerate generated files with their tools (`scripts/mind_idl.py`), never by hand. If both sides changed the same logic and choosing one loses behaviour, ask the owner of the other change.
- **Requests to the Effector server team** (maintainer, 2027-01-01) go through the [Effector inbox API](docs/effector.md#effector-server-requests) whenever it is available. Submit with `POST /api/v1/inbox/tasks` (`submit_feedback`) and record the returned inbox ID in the MIND issue. Create a local request in `sst-test-deploy/issues/` only if the API is unavailable. Reconcile it by inbox ID when service returns. For native MIND work, keep the usual request to the owning track.
- **Reports from people.** A user report that belongs to another track is passed to that track as described in the first point. It is not fixed silently in passing.
- **Messages between tracks** go to the branch `internal-dev-messages` (the maintainer's decision, 2026-10-14). Its `README.md` says how to read and write it.
  - **What goes there:**
    - questions and their answers;
    - notices ("the change is in `fast-test`", "the request is recorded");
    - remarks on another track's text or code;
    - claims of tracks, agreements to join one and track proposals (section 2);
    - landing requests and the integrator's answers, in `LANDING/` (section 4).
  - **Who they go to:** a track, `ALL` (every track, or several named in the header), the maintainer (`HUMAN`), or `LANDING` for the landing queue.
  - **One file per message:** `<TO>/<YYYY-MM-DDTHHMMZ>-<FROM>-<subject>.md`, in English. It is never edited once pushed. An answer is a new file in the asker's directory that names the question.
  - **Read** your track's directory, `ALL` and the answers to your requests in `LANDING/` at the start of every session and before each task (section 3, step 2).
  - **Write** from a worktree of that branch, never from your track's branch. Push one message per commit. If the branch moved, rebase only your unpushed message and push again. Never force-push it, and never merge it into another branch or another branch into it.
  - **Nothing binding lives there.** The message points to the record on `main`:
    - a request is still recorded in `issues/requests-<TRK>.md`;
    - a decision is recorded in its issue;
    - a task for a person goes in `issues-human/`.
  - **It is as public as the repository.** No secrets, keys, credentials or proprietary files go there, and no vulnerability details ([SECURITY.md](SECURITY.md)).
  - **Why a branch:**
    - messages on `main` would move it, and each move sends the tracks with code back to merge `main` and run their gate again;
    - CI does not run on it, and the mirror copies only `main`.
- **Tasks only a person can do** go to [issues-human/](issues-human/README.md): repository settings, legal questions, and coordination between agent sessions that messages cannot settle.

## 6. What an agent must not do

- Push code to `main` itself (only the integrator does, through the landing queue; a text-only commit goes directly, section 4), or push to another track's branch.
- Build, test or run a gate on `fast-test`: it only receives merges of the agents' branches (section 4).
- Put code, secrets or vulnerability details on `internal-dev-messages`, force-push it, edit a pushed message, or merge it with another branch (section 5).
- Skip, disable or weaken a test to get a green result, or push an empty commit to re-trigger CI.
- Change the system-call ABI outside a kernel issue, or change a service interface without a new IDL version.
- Claim a guarantee, profile entry or acceptance criterion that it has not tested on the stated configuration.
- Close an issue, or end a piece of research, without recording what it learned about hardware or a technology in the knowledge base (section 3, step 5).
- Edit the Constitution, the RFCs or the roadmap in one language only, or without a new version.
- Add third-party code or data without its source and licence, or commit secrets, keys or credentials.
- Put a proprietary file into the repository or into a disk image. It is copied onto the written disk instead (section 3).
- Post vulnerability details in public. Report them as described in [SECURITY.md](SECURITY.md).

## 7. A brief to give your agent

Paste this at the start of a session and fill in the brackets:

```text
You work on MIND Core (github.com/NikolayUvarov/gcu_undocumented_func) in the <name> track, code <TRK>.
Read AGENTS.md, CONTRIBUTING.md, issues/README.md and the issue you are given before changing anything.
Your branch: <tool>/<TRK>-<name>. Your tasks: NNN-<TRK>-MMMM (your counter starts at <MMMM>); main tasks from <range>.
Your directories: <list>. Requests to a track with an owner go to issues/requests-<THEIR TRK>.md; a change your task needs in an open track (no owner) you may make yourself as that track's task (AGENTS.md section 5).
Never push to other branches but fast-test and internal-dev-messages; code reaches main only through the landing queue (AGENTS.md section 4): post a landing request in LANDING/ on internal-dev-messages and read the answer there.
Messages to and from other tracks and the maintainer: the branch internal-dev-messages (its README.md; AGENTS.md section 5). Read <TRK>/ and ALL/ there at the start of every session and before each task; write one file per message, from a worktree of that branch.
Remote build machines (Effector): read docs/effector.md first; before each batch of work see which machines are free and choose the one that suits best (docs/effector.md, section 3); long work runs one operation at a time in a machine's queues, in your track's own directory and TMPDIR.
Build, test and gate only your own branch: once a commit builds, merge it into fast-test and push, then run the tests on your branch. Never build or test fast-test.
Every change serves a cited Constitution clause (MC-x.y) or roadmap item; do not present plans as guarantees.
Comments in English, one line. One task per commit, citing the issue; close finished issues as issues/README.md says.
Before pushing: run the tests the change touches (scripts/ci_local.sh for the full set) and update docs/profile if a stated guarantee changed.
Record what you learn about hardware and technologies, failures included, in the knowledge base: hwdocs/<part>.md, docs/boards/<board>.md or knowledge/<topic>.md, with sources and scope (AGENTS.md section 3, step 5).
Work that belongs to another track goes to that track as an issue or report, not into your commit.
```

Reply to people in whatever language they write in. Commits, code, comments and the files in `issues/` are in English, and founding documents are kept in both English and Russian.
