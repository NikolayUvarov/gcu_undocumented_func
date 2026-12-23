# knowledge/ — MIND CORE project knowledge base

What the project has learned: verified findings about the code, the hardware and the technologies it studies. Each file covers one topic. Improvement tasks live separately in `issues/`. Every agent and contributor keeps it up to date ([AGENTS.md](../AGENTS.md), section 3, step 5).

## Where knowledge lives

| Kind | Place | Examples |
|------|-------|----------|
| A chip, SoC or device: registers, protocols, timings, firmware behaviour, quirks | [`hwdocs/<part>.md`](../hwdocs/README.md) (tables that tools read: `hwdocs/socs/`, `hwdocs/boards/`) | `hwdocs/rtl8852be.md`, `hwdocs/a733-gmac.md` |
| A board: what runs on it, the evidence, how to work with it and get it back | [`docs/boards/<board>.md`](../docs/boards/) | `docs/boards/orangepi4pro-a733-bringup.md` |
| A technology, method, tool or outside project studied | `knowledge/<topic>.md`, listed below | `06-apple-security-lessons.md` |
| The code itself: architecture, build, contracts | `knowledge/` (files 01–05 below) | |

## Files here

| File | Contents |
|------|-----------|
| [01-architecture-snapshot.md](01-architecture-snapshot.md) | What actually exists in the code: components, the `BootInfo` contract, control flow |
| [02-build-pipeline.md](02-build-pipeline.md) | Toolchain, build scripts, artifacts, what has been verified |
| [03-flat-binary-layout-analysis.md](03-flat-binary-layout-analysis.md) | Analysis of the ELF and flat binaries: `_start` offset, GOT, `.bss` |
| [04-handoff-vs-code-matrix.md](04-handoff-vs-code-matrix.md) | Comparison of the handoff document with the code, links to issues |
| [05-observations-and-risks.md](05-observations-and-risks.md) | Other observations and risks not covered by issues, or covered only partially |
| [06-apple-security-lessons.md](06-apple-security-lessons.md) | Apple's platform security mechanisms, their equivalents on Intel, AMD and ARM, what MIND Core has, and what it could take (proposals, in priority order) |
| [07-sha-256-and-random-number-instructions.md](07-sha-256-and-random-number-instructions.md) | SHA-256 and random-number instructions on x86-64 and AArch64: how MIND Core detects them, which QEMU 8.2.2 models offer them, speed natively and under TCG, what was not observed on boards |
| [08-qemu-under-tcg-as-a-storage-bench.md](08-qemu-under-tcg-as-a-storage-bench.md) | What the store's figures from QEMU under TCG mean, and a negative result: a check that read an ended program's log failed under load (round r243d) |
| [09-npu-vivante-nn-jobs.md](09-npu-vivante-nn-jobs.md) | Building NN jobs for the A733's VIP9000NANODI from Mesa's etnaviv encoder: the golden-bytes method, what differs on this core, the provenance of each fact, the negative results |
| [10-gate-suites-beside-builds.md](10-gate-suites-beside-builds.md) | The gate's suites beside builds on one machine: `ata` polls IDE, a read over 2 ms costs a tick, and a build on the other lane pushed program loads past the shell's wait (r243d, r243e); 000-KRN-0397's builds-first order, as seen in r243f |
| [11-hdmi-self-view-loop.md](11-hdmi-self-view-loop.md) | A board judging its own HDMI output through a USB capture stick on its own USB: the loop, what it showed on the A733, its traps |
| [12-wlanfm-host-supplicant.md](12-wlanfm-host-supplicant.md) | wlanfm 1.1: FullMAC radios whose host driver runs the WPA2 exchange (AIC8800D80, WCN3990), shared design, differences, NET's open questions |
| [13-checking-recordings-in-qemu.md](13-checking-recordings-in-qemu.md) | A recording's sound and pictures checked in QEMU: QEMU's audio back ends, ALSA's `file` plugin as a microphone that gives a test tone, QEMU's HD Audio codec running it up to 1.4 times as fast as real time, what the host can measure of the tone, and what FFmpeg reads of `camera`'s files (205-APP-0196) |
| [14-wm-frame-and-input-timing.md](14-wm-frame-and-input-timing.md) | Where `wm`'s time goes: a background frame's phases on the A733 and in QEMU, what made the scene and the expansion cheaper (and what did not), an input drawn between bands of the background, QEMU's late wakes (000-APP-0188, 205-APP-0193) |
| [15-aquarium-fish-keep-clear.md](15-aquarium-fish-keep-clear.md) | Fish that keep clear of one another in `wm`'s aquarium: bodies as segments, steering by the nearest points, a check after the step; the host's and QEMU's figures, what it did not remove, a plan's wrong assumption (000-APP-0191) |
| [16-effector-direct-lan.md](16-effector-direct-lan.md) | Effector's single-use LAN access (direct_v1): how an endpoint offers it, the A733 test (exec, 100 MiB put/get with equal hashes), MIND's own agent in QEMU (750-EFF-0046) and a lost authority check on a kept connection, who supports it |
| [17-an-anemones-arm-in-character-cells.md](17-an-anemones-arm-in-character-cells.md) | An anemone's arm drawn in character cells: how ASCII Lab and the maintainer's prototype draw it, the beads `wm` drew up close, a smooth spine and a tube owned by the arm's nearest stretch, what it costs (000-APP-0207) |
| [18-a-safe-rectangle-in-character-cells.md](18-a-safe-rectangle-in-character-cells.md) | A safe rectangle in character cells: a phone's notch and rounded corners on `wm`'s grid, the rows or columns each corner needs, the choice that keeps most cells, the POCO's figures in each turn and scale, what half the radius costs |
| [19-the-gates-host-tests-group-and-a-silent-gate.md](19-the-gates-host-tests-group-and-a-silent-gate.md) | The gate's `host tests` group grew past its 3300 s limit with no test failing (r240 to r244b), and 000-KRN-0405's split; a gate silent after a container restart, its polls failing unsaid (r244), and 000-KRN-0402 |
| [20-effector485-line-speed.md](20-effector485-line-speed.md) | The effector485 cable's speed on two CH340 RS-485 converters: the raw line per rate (the chip's gaps, the damaged first byte, the losses at 2 Mbit/s), MIND Link per rate × frame size × pause, the 4.3 ms per exchange, what a faster converter must be, proposals (a preamble byte, a window) |
| [21-phone-selection-and-npu-guide.md](21-phone-selection-and-npu-guide.md) | Phone selection history (PinePhone, Orange Pi stand-ins, X-Prime, POCO C40, Redmi 15C) and tiered recommendations for MIND Core + NPU from simplest open boot (Fairphone 5, OnePlus 8T) to high-TOPS Qualcomm flagships (OnePlus 12 / 13 / 15), negative findings and pre-purchase checks |
| [22-a-level-horizon-in-character-cells.md](22-a-level-horizon-in-character-cells.md) | A level horizon in character cells: the phone's turn from gravity, why the cells are turned and not the camera, the larger grid's size, what differs at the screen's edge, the turn's slope tested, the host's cost (100005-APP-0214) |
| [23-qemu-guest-clock-and-fresh-certificates.md](23-qemu-guest-clock-and-fresh-certificates.md) | QEMU's guest clock starts at the host's local time unless a check asks for UTC; MIND reads it as UTC, so on a host west of UTC a certificate made a moment ago is `NotValidYet` (round 245's gate, reproduced with `TZ=America/Denver`); `rtc="utc"` in such checks |
| [24-allwinner-boards-bench-methods.md](24-allwinner-boards-bench-methods.md) | Working the Orange Pi Zero Plus 2 (H5) and Zero 3 (H618) from an agent: the UART cable and what it measured, cards and their Effector agents (a new agent per write, `--keep-settings`), releases and trials through Effector, logs, `mindlink replace`, the clock after a power-on, a Wi-Fi join no agent reads, what needs the maintainer; the negative results (an adapter feeding a board that is off, a second MIND disk, lost policy rules, cut downloads) |
| [25-a-gate-started-again-with-a-lane-off.md](25-a-gate-started-again-with-a-lane-off.md) | A gate started again on the same candidate with a lane's machine off: the groups that lane had taken left the queue, and one ran alone after the pool (round 249b, 39 minutes); 000-KRN-0418's fix (in `main` since round 250); and a gate across a container restart, which lost its proxy and resumed under the same tag (round 250) |
| [26-whatwg-html5-in-parse-and-live-https-heads.md](26-whatwg-html5-in-parse-and-live-https-heads.md) | Zero-`alloc` streaming WHATWG HTML5 DOM arena in `parse` (`parse.wit` 5.2.0, `NOLOAD` `.bss` vs 2.4 MiB `.data` trap, `html5lib-tests` `9329e64694e7` conformance counts), empirical DOM sizes on live HTTPS sites, Wikimedia's 9,579-byte CSP response head exceeding 8 KiB HTTP head buffers, and `.mind_about`'s 2,048-byte cap (`255-COM-0008`, `261-NET-0119`) |
| [27-a-pixel-window-in-wm.md](27-a-pixel-window-in-wm.md) | A pixel window in `wm` (205-APP-0194's `pixwin`): a pointer's cell was not its pixel until `window.wit` 2.0, a bounded refresh that drew a waiting frame after a pause, the surface given back on close, and a QEMU check misread by the pointer left over the desk |
| [28-video-and-sound-codecs-for-the-recorder.md](28-video-and-sound-codecs-for-the-recorder.md) | H.264, H.265, AAC and MP4 for the recorder: what each would take in MIND Core, the patent pools and their state on 2026-12-21, the software codecs' licences against an MIT OR Apache-2.0 tree, the A733's video engine from its datasheet (encodes H.264, H.265 and MJPEG only; no mainline driver), Opus and Matroska as the open alternatives (205-APP-0196, step 4) |
| [29-rattle-verified-rust-like-language.md](29-rattle-verified-rust-like-language.md) | Anthropic's Rattle (Rust-like, proofs to the x86 executable): installing it, linkproto's COBS and CRC-32C built unchanged and proved total with zero-free output, and why it does not fit MIND Core yet (x86-64 Linux user space only) |
| [30-qemu-vga-widths.md](30-qemu-vga-widths.md) | QEMU's VGA shows a width rounded down to a multiple of 8 while OVMF gives the guest the width asked: 1650 × 720 seen as 1648 × 720 with every row sheared, the source line in QEMU 8.2.2, the phone check's 1648 × 720 and its size assertion (100005-APP-0204) |
| [31-flac-decoding.md](31-flac-decoding.md) | FLAC as `mind::flac` reads it (RFC 9639: STREAMINFO's MD5 as the check of a decode, the two CRCs, 33-bit side channels), FFmpeg 6.1.1's encoder as a reproducible test source and the options each feature needs, the decoder's speed on the host |
| [32-music-resampling.md](32-music-resampling.md) | Any rate to 48 kHz in integers: the polyphase phases of the common rates, the band edges against images and aliases, Kaiser's formulas, Q30 rows summing to one, tables without a square root, and the passband, leaks and speed measured on the host |
| [33-playing-music.md](33-playing-music.md) | Music through the audio gateway: keys reach a program with a screen, not a console program; HD Audio pads a buffer given in part, AC'97 does not; pacing by the free buffers; filter set-up and gaps between files in QEMU; what QEMU's `wav` capture tells (a pause leaves nothing, 0.2 s windows for pitch); the 5.1 mixdown's level |

A new topic file takes the next number and gets a row here in the same commit.

## Rules (the maintainer's decision, 2026-12-16)

- **Record what you learn, when you learn it.** Every task and every piece of research records its findings about hardware or a technology on its own branch. Research that ends without code is recorded too. An issue is not closed while its findings are missing here.
- **Verified facts only.** Each fact names its source: a command and its output, a board log with its SHA-256, a line of code, or a document or source file with its version and licence. A guess is marked as a guess.
- **Scope.** Each fact says the configuration it holds for: the board, the firmware, the image or commit, the mode (MC-12.1). A test result is evidence, not a proof (MC-12.2); a plan is not a fact (MC-12.3).
- **Negative results too.** Record what was tried, what happened, and why it is believed to have failed, so nobody repeats it blind.
- **Restricted sources.** Facts learned from a source whose terms restrict its use (a vendor SDK, a licence-bound tool's output) are recorded as facts only, with their provenance and the permission they rest on. The source's text, code or data never enter the repository.
- **One truth per fact.** If a fact becomes outdated or turns out wrong, the file is corrected in place, with the date and the evidence, rather than having a contradiction appended.
- **Text only.** No build, image or test reads `knowledge/`, so a commit that changes only it is text-only ([AGENTS.md](../AGENTS.md), section 4). `hwdocs/` is copied into images on request, so it goes through the gate with the code.
- Revision date: 2026-12-16 (these rules added).
