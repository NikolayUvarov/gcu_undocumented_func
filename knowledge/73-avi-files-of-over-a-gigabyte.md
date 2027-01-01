# 73 — AVI files of over a gigabyte (OpenDML)

What follows was found for [267-APP-0404](../issues-done/267-APP-0404-large-videos-played-to-their-end.done) on 2026-12-31. `libmind/src/movie.rs` reads such files.

## The layout

**Sources:** Microsoft's reference of [AVISUPERINDEX](https://learn.microsoft.com/en-us/previous-versions/windows/desktop/api/aviriff/ns-aviriff-avisuperindex) and [AVISTDINDEX](https://learn.microsoft.com/en-us/previous-versions/windows/desktop/api/aviriff/ns-aviriff-avistdindex) (both read on 2026-12-31), which name the *OpenDML AVI File Format Extensions* as the format's own text; that text was not read.

- The file is one `RIFF` of the kind `AVI ` and after it further ones of the kind `AVIX`, each with a `LIST movi` of its own.
- **`indx`** in a stream's `strl` list names that stream's indexes: 4 (words an entry), 0, 0 (index of indexes), the number in use, the chunk's name, 12 bytes of nothing; then for each the place in the file (64 bits), its size and its length in the stream's units.
- **`ix00`, `ix01`, …** among the chunks are those indexes: 2 (words an entry), 0, 1 (index of chunks), the number in use, the chunk's name, a base (64 bits), 4 bytes of nothing; then for each chunk its place from the base and its size.
  - The place is that of the chunk's data, 8 bytes after its name. In `idx1` it is that of the name.

## What ffmpeg writes

**Configuration:** ffmpeg 6.1.1 (Ubuntu 6.1.1-3ubuntu5), Motion JPEG of 1920 × 1080 with 16-bit PCM, a file of 2 300 143 512 bytes, its chunks listed by a script.

- Three parts, which begin at 0, 1 075 172 124 and 2 150 328 642.
- `ix00` and `ix01` are at the end of each `movi` list. Their base is the place of the word `movi`.
- `idx1` follows the first part only, and has the first part's chunks only.
- `indx` has room for 256 indexes (4120 bytes), three in use here. In a file of one part a `JUNK` chunk of that size stands in its place, and there is no `ix00`: only `idx1`.
- **`avih` has the frames of the first part (373 of 798).** The whole number is in `dmlh`, in `LIST odml` of the header.
- **The highest bit of a size in `ix00` says that the chunk is no key frame,** which Microsoft's pages do not say: in a file of MPEG-4 video of 1 200 701 080 bytes with a key frame in twelve it is set on 260 of 284 entries, those that ffprobe gives without the flag `K`. Our reader takes it off.

ffprobe 6.1.1 finds the same packets in our test's own file of three parts (`tones_avi(20, parts=3)` in `tests/qemu_smoke.py`) as in the same video in one part.
