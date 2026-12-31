# 000-KRN-0481 — A client that asks the loader's list again and again holds off the reading of the request words

**Type:** `loader` · **Owner:** `KRN` · **Priority:** P2 · **Status:** in review (2026-12-31) · **Blocked by:** none · **Roadmap:** A / 000 · **Constitution:** MC-6.3, MC-12.2

## Problem

"x86: keys, shell, tools" failed on acc1 on 2026-12-31 (11:38 UTC, a trial tree): `check`'s row "request words" said `1 of 158 still not read` after a minute.

The loader reads one program's request word between two requests ([000-KRN-0433](../issues-done/000-KRN-0433-the-programs-request-words-in-the-loaders-list.done)). After each turn it rests as long as the turn took, and counted that rest from the last request. `check` asks for the list every 100 ms until every word is there. So one turn of more than about 100 ms, as a busy host makes it, was enough: each request began the rest anew, no turn came again, and nothing made the rest shorter. The words stayed unread for as long as the client asked.

It is not the machine's speed: the same machine had read 157 by then. A program that waits so on any machine with a slow disk gets the same.

## Plan

`Pace` in `common/words.rs` decides when a turn begins:
- the rest counts from the end of the last turn, whatever is asked meanwhile;
- then a pause of 50 ms after the last answer, so that a launch, which is several requests, is not cut into;
- a turn held off for a second past its rest goes before the next request. So a client that leaves no pause at all gets one turn a second between its requests, and each request waits for one turn at most, as before.

## Acceptance criteria

- [x] On the host, in a model of the loader's loop (`tests/words_host.rs`): after one turn of 300 ms a client that asks every 100 ms gets every word, where the old pacing stopped after that turn; a client without a pause gets a turn a second; no turn begins between the twelve requests of a launch; without a client the disk rests as long as it works.
- [x] In QEMU: `check`'s row passes, on x86-64 and aarch64 (`bench`), and the suites that count what the loader does pass. No run in QEMU made the slow turn itself.
  - x86-64: `bench` in this session's container (QEMU 8.2.2, TCG, 4 CPUs, an image of 7f975cb427 with this loader); "x86: keys, shell, tools" and "x86: services, storage, audio" on acc-1, 26615a7a48;
  - aarch64: "aarch64: programs, shell and four CPUs" and "aarch64: tools" on acc-2, 26615a7a48.
  - 26615a7a48 is a trial tree, `main` with the landing requests of 2026-12-31 merged. All of 2026-12-31.

## Related

[000-KRN-0433](../issues-done/000-KRN-0433-the-programs-request-words-in-the-loaders-list.done), 000-KRN-0478 (builds that take the processors from the tests beside them).
