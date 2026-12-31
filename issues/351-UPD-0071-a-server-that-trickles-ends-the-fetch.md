# 351-UPD-0071 — A server that sends a byte now and then does not hold a fetch for ever

**Type:** updater · **Owner:** `UPD` · **Priority:** P3 · **Status:** made, waits for the round after 2026-12-31's (with 100005-UPD-0070) · **Blocked by:** — · **Main task:** [351](351-self-update.md) · **Constitution:** MC-9.4

## Problem

ASR's finding of 2026-12-31, for 351-ASR-0006 (`docs/assurance/update-threats.md`, "Slow retrieval"). A fetch had no limit on the whole transfer. The 15 s without progress start anew with every byte, and the five connections of a file are used only by one that is cut. So a server that sends one byte every 14 s keeps the updater in one fetch without end, and `update status` and the cable's directory wait behind it.

Only the server the owner configured can do it, or a very bad line. Nothing wrong is installed: the update never comes.

## Plan

A connection that brought less than 64 KiB in the last five minutes counts as cut. The file goes on over the next connection, and after five the fetch ends with `network`. The least rate is 218 bytes a second, so a line of 2 kbit/s passes.

**The bound that follows:** a server that trickles ends a fetch after at most 25 minutes, five for each connection. Until then requests to the updater wait, as in any fetch.

## Acceptance criteria

- [x] Host test: a byte every 14 s is cut at the end of the first five minutes, a line of 2 kbit/s never, and one that was fast and then trickles at the end of its first slow five minutes (`tests/updater_host.rs`).
- [x] The updater's groups pass on both architectures (aarch64's `updater` suite did, at ea5f7b9d17, 2026-12-31). A trickling server itself is not run in QEMU: it would take the suite 25 minutes. Both did in the landing gate of round 264.
- [ ] ASR's threat table says what is covered.

## Related

351-UPD-0018 (calls with a deadline), 351-ASR-0006, [100005-UPD-0070](100005-UPD-0070-a-store-that-went-silent-is-waited-for.md).

## Progress

**Landed in round 264 (`main` c6c937dd4091, 2026-12-31).** Left: ASR's threat table.
