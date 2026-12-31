# 500-ASR-0019 — The parsers of other people's data fed with damaged input: the web, mail, Telegram, Mastodon, sound, pictures, films, archives and fonts

**Type:** assurance (host tests) and fixes · **Owner:** `ASR` · **Priority:** P2 · **Status:** in progress · **Blocked by:** the word of `COM` and `APP` on the fixes in their files · **Main task:** [500](500-fuzzing-abi-and-idl.md) · **Constitution:** MC-11.3, MC-11.11, MC-12.2

## Problem

`COM` asked on 2026-12-11 (for `950-COM-0001`, in `requests-ASR.md`) that the decoders of `libmind` for HTML, MIME, mail, Telegram and Mastodon, and `www`'s addresses and cookies, be fuzzed as the IDL decoders are. These programs read what strangers send, and had tests of chosen inputs only.

The decoders of sound, pictures, films, archives and fonts are in the same position. Each has a test of damaged files of its own, none of them changes a file's numbers to their edges or puts one format's words into another place.

## Plan

- **[`tests/fuzz_inputs.rs`](../tests/fuzz_inputs.rs)**, what such tests share: a seeded generator, mutations of samples (bits, bytes, cuts, pieces doubled and moved, numbers at their edges, words of the format put in or repeated thousands of times), changed values inside JSON that stays JSON, and a loop that writes out and names the input a target failed on. A guard names an input whose reading does not end.
- **[`tests/net_parsers_fuzz_host.rs`](../tests/net_parsers_fuzz_host.rs)**: 13 targets for the web, mail, Telegram and Mastodon, the screens of `www` and `mail` with keys pressed among them.
- **[`tests/media_parsers_fuzz_host.rs`](../tests/media_parsers_fuzz_host.rs)**: 13 targets for files.
- **Both run in the gate's host tests** as every `tests/*_host.rs` does, with fixed seeds.
- **Findings are mended on the same branch**, each owner told and asked: most lines are in `COM`'s and `APP`'s files.

## Findings

All in programs that read other people's data, none across an isolation boundary: the program that read it ended or stood still, and nothing else.

| Where | What happened | Found by |
|---|---|---|
| `libmind` `html` | A run of text that begins with a letter of more than one byte, any Russian one for example, ended the program: `render` cut the text one byte after its start. `mast` shows every post through it, `mail` every letter in HTML | the sample itself |
| `libmind` `html` | The end tag of a script, a relative address and a page's `refresh` were cut by byte counts: a letter of more than one byte there ended the program | `html`, `address` |
| `libmind` `html` | A `<` without an end looked to the end of the text, and each next one again: 512 KiB of `<` in one letter took 47 s here, now 0.1 s | `html`, by its slowest input |
| `www` | A link to a relative address in Russian, and one of a short name, ended the program | `browser` |
| `www` | A link whose name keeps only its dot was saved as `.` | `browser` |
| `mail` | A subject with a letter across its third byte, any that begins with two Russian letters for example, ended the program when letters were grouped or answered | `mailbox` |
| `libmind` `mail`, and the parser service's copy | A line's end inside brackets in a server's answer: the reader never moved on and `mail` stood still; the parser service has the same loop and would hold a processor | `imap` |
| `libmind` `mastodon` | A date cut by byte counts; a poll's percent from a count of votes near 2^64 | `mastodon` |
| `libmind` `telegram` | The size of a file near 2^64 | `telegram` |
| `libmind` `flac` | A frame's number of seven bytes: the shift by 8 of a byte. A release computed another number, and the block's place in the file was wrong | `flac` |
| `libmind` `opus` | An output gain above 96 dB in the file's header: the product did not fit in 64 bits, so a release gave wrapped samples in place of the limit | `opus` |
| `libmind` `jpegdec` | `size` refused a picture with fill bytes before its frame header, which the standard allows and `decode` reads | `jpeg` |

## Acceptance criteria

- [x] Every decoder the request names has a target, and so have the decoders of files.
- [x] Every finding is mended, or its owner has it as a request.
- [x] Neither test finds anything at its fixed seed, nor at other seeds with more inputs.
- [x] Each test fails on the code before its fixes, at the fixed seed or at a named one.
- [x] `docs/assurance/README.md` says what they cover and what not, and that a run is no proof (MC-12.2).
- [ ] The host tests of the gate pass with both, and `mail`, `www`, `mast`, `play` and `tgtxt` build for x86 (they do, 2026-12-31).

## Results

LEG9 (x86-64, WSL2), 2026-12-31, both tests built with overflow checks (MC-12.1):

- **The fixed seeds:** no finding. As the gate builds them, without optimization, the first takes about 3 s.
- **Longer:** no finding at five other seeds (31 to 35) with 200 000 inputs for each target of the first test and 30 000 for each of the second.
- **The code before the fixes** (`main` at 0dcdc73190) under the same tests:
  - `html`, `address`, `mime`, `telegram`, `mastodon`, `events`, `browser` and `mailbox` end with a panic, `imap` does not end within 5 s, all at the fixed seeds;
  - `flac` ends with a panic at seed 11 with 30 000 inputs. `opus` and `jpeg` failed only in the longer searches (seeds 11 and 3 of the generator's first version), so their few inputs in the gate would not have found it;
  - `mail-header`, `smtp`, `head`, `cookie`, `alac`, `mp3`, `vorbis`, `opus-packet`, `png`, `bmp`, `exif`, `movie`, `zip` and `font` found nothing.
- **The renderer of HTML gives the same text as before** the change that made it linear: 300 000 changed pages of up to 4000 bytes, compared with the old search.
- **The other host tests of the changed files** pass: `mail`, `www`, `telegram`, `mastodon`, `flac`, `opus`, `play`, `jpeg`, `gallery`, `movie`, `image`, `read`.

## Not covered

- `mmp/` keeps its own fuzz tests (`mmp/tests/fuzz.rs`), run by Cargo.
- PDF, DOC, EPUB and FB2 of `read`, regular expressions, `calc`'s and `write`'s documents: a next step.
- The system calls: `500-ASR-0002`.

## Related

[500-ASR-0001](500-ASR-0001-idl-decoder-fuzzing.md); [351-ASR-0017](../issues-done/351-ASR-0017-a-fuzzer-of-the-key-file.done); [158-ASR-0016](../issues-done/158-ASR-0016-the-camera-interfaces-and-the-jpeg-decoder-fuzzed.done).
