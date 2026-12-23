# 268-APP-0259 — `play`: repeat, shuffle, M3U8 playlists and the mouse, and Enter on a sound in `fm`

**Type:** tools · **Owner:** tools track (`APP`) · **Priority:** P2 · **Status:** in progress · **Blocked by:** — · **Roadmap:** G / [268](268-an-audio-player.md) · **Constitution:** MC-3.1, MC-11.11, MC-12.1

## Problem

`play` reads every format of [268](268-an-audio-player.md)'s first three steps, but it plays its files once, in one order, and only by keys. It refuses a playlist as an unknown file, a name with spaces is taken for several names, and `fm` shows a sound file's bytes in its viewer.

## Plan

**The order of the files,** `play/src/queue.rs`, with no system calls:
- R repeats the whole list, then one file, then nothing; S shuffles, the file playing first, and undoes it;
- a list whose every file is refused ends, though it repeats.

**Playlists:** a `.m3u8` or `.m3u` file in UTF-8, at most 1 MiB and 4096 files.
- A name in it is taken from the playlist's own directory; `..` never leaves the volume.
- `#` lines are passed over. Streams (`http://…`), playlists in a playlist and lines that are not UTF-8 are skipped and counted.
- `play` reads the files through the read-only client it has already, so a playlist gives it nothing it could not open before (MC-3.1).

**The mouse,** on the parts `play/src/layout.rs` places, for the drawing and for the presses alike:
- the bar goes to that place, the time beside it pauses, a file of the list plays;
- each word of the bottom line is a button for its key, so that a finger alone reaches everything;
- the wheel moves the list.

**A name with spaces,** given alone, is one file.

**`fm`:** Enter on a sound or a playlist starts `play` with it. F3 still views it. A file of the block store is viewed as before, since `play` gets no client of the store.

**Not here:** saving a playlist and the last place. 268 plans them in `data/apps/play/`, but `data/apps/` is closed to programs (only the Effector gateway has a writable directory there), so that is a task of its own.

## Acceptance criteria

- `tests/play_host.rs` checks the order with repeating and shuffling, a list of refused files, the names a playlist gives, and what a press at each part of the screen asks for, at any size of the screen.
- `tests/fm_host.rs`: Enter on a sound and on a playlist starts `play` with the whole name.
- `play` and `fm` build for x86-64 and AArch64 without warnings.
- `play_check` of the `audio` suite passes on x86-64: a playlist with a stream and a missing file, a name with spaces, the presses and Enter in `fm`.
- `docs/tools/README.md`, its Russian copy and `play --help` describe it.

## Related

[268-APP-0255](../issues-done/268-APP-0255-play-wav-and-flac.done) (`play`), [268](268-an-audio-player.md).
