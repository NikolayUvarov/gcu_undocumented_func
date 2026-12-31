# 267-APP-0389 — `gallery` shows the pictures of a moving GIF

**Type:** task, tools · **Owner:** tools track (`APP`) · **Priority:** P3 · **Status:** in progress (2026-12-31) · **Blocked by:** — · **Roadmap:** track G (user services; sight) · **Constitution:** MC-3.1, MC-5.1, MC-11.3, MC-11.11, MC-12.1, MC-12.3

A part of step 5 of [267](267-camera-and-gallery.md), after [000-APP-0387](../issues-done/000-APP-0387-gif-and-interlaced-png-pictures-and-links-from-elsewhere.done) had read the first picture of each file.

## Problem

- Most GIF files that people keep move. `gallery` showed their first picture and did not say that there are others.
- `mind::gif` read the first picture alone, and passed over how long it is shown and what becomes of it before the next.

## Plan

- **`mind::gif`:** the pictures of a file one after another, with their pauses, how often all are shown, and what each leaves behind. They are drawn one over another on a stage.
- **The worker** that has the file's bytes keeps the stage, and answers with the picture asked for, shrunk to the screen ([267-APP-0336](../issues-done/267-APP-0336-gallery-reads-files-in-a-worker.done)). What it says of their number and pauses is checked.
- **`gallery`:** the pictures follow by their pauses, as often as the file says. A key makes the GIF stand or go on, two others step. Zoom, turning and the slide show work as for a picture that does not move.

## Acceptance criteria

- [x] Each picture of a file is, dot by dot, what two other programs show of it, in whatever order it is asked for.
- [x] A file cut or damaged anywhere shows what is whole of it and never breaks the program.
- [x] The pictures come when they are due, as often as the file says; stopped, stepped and gone on by hand.
- [ ] In QEMU: a GIF of six pictures shown four times, each compared on the screen; one that does not move is as before; a slide show goes on from it.

## Progress

2026-12-31, the code and its host tests:
- **In the program:** `libmind/src/gif.rs` (`Pictures`, `Stage`, `count`), `libmind/src/picture.rs` (`shrink`), `gallery/src/moves.rs` (when a picture is due), `wire.rs` (`Ask::Moving`), `reading.rs` (`Moving`), `view.rs`, `main.rs`.
- **Tested on the host** (x86-64): `image_host` 18 and `gallery_host` 17 pass. The test file `tests/data/images/moves.gif` has pictures that stay, go and give back what was there, two of them interlaced. ImageMagick, ffmpeg and `mind::gif` show it alike.
- **Real files:** 152 GIF files against ImageMagick; what differs is in [knowledge/71](../knowledge/71-gif-and-interlaced-png-pictures.md).

**Left:** `gallery_moving_check` in the `edit` suite.

**Known limits:** of a GIF of more than 8.4 megapixels only the first picture is shown; to go back by one, all before it are drawn again.

## Related

- [267](267-camera-and-gallery.md), [000-APP-0387](../issues-done/000-APP-0387-gif-and-interlaced-png-pictures-and-links-from-elsewhere.done), [267-APP-0336](../issues-done/267-APP-0336-gallery-reads-files-in-a-worker.done), [267-APP-0283](../issues-done/267-APP-0283-gallery-plays-videos.done)
