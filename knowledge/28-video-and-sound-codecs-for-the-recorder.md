# 28 — Video and sound codecs for the recorder: H.264, H.265, AAC and MP4

What each format would take in MIND Core, its licence and patent position, and what the A733's video engine offers. Written for step 4 of [205-APP-0196](../issues-done/205-APP-0196-the-recorders-media-path.done) on 2026-12-21.

**Scope of the facts.** The sources were read on 2026-12-21 from this session's container, through its web search and downloads. A source's date is given where it has one. Patent pools change their terms and their patents expire, so every pool fact holds for that day only.

**What this is not.** It is not legal advice. Nothing here decides what MIND Core may ship: that decision is the maintainer's ([issues-human §26](../issues-human/README.md#26-patent-pools-for-h264-h265-and-aac-may-mind-core-ship-them-and-in-what-form-a-legal-question)). A guess is marked as one.

## 1. What MIND Core has (origin/main `ee9655118`)

- **JPEG:** `libmind/src/jpeg.rs` (242 lines) encodes it, `libmind/src/jpegdec.rs` (323 lines) decodes it.
  - **Its speed since [267-APP-0284](../issues-done/267-APP-0284-jpegs-decoded-faster.done) (2026-12-24):** one frame of ffmpeg's `testsrc2` with noise, 4:2:0, takes 2.6 ms at 640 × 480 (33 KB), 7 ms at 1280 × 720 (81 KB) and 16 ms at 1920 × 1080 (152 KB). Before it took 5, 16 and 34 ms.
  - **Where measured:** medians of 12 frames on the host, one core of a 2.1 GHz Xeon in this session's container, `opt-level = 3` without vector code, as programs for x86-64 have none. Repeated runs differ by a fifth. Not measured on an A733 or in the system.
- **AVI:** `libmind/src/avi.rs` (209 lines) writes Motion JPEG with a 16-bit PCM stream, and rebuilds the index of a cut file.
- **`camera`:** records Motion JPEG and PCM into AVI segments with a list, finds a picture by time, exports and repairs. Checked in x86-64 QEMU and on the host with FFmpeg ([knowledge/13](13-checking-recordings-in-qemu.md)).
- **Missing:** no H.264, H.265, AAC or MP4 in software, and no hardware codec path.
- **The licence:** MIND Core is MIT OR Apache-2.0 (`LICENSE-MIT`, `LICENSE-APACHE`). Code under the GPL therefore cannot be compiled into `libmind` or a program in this tree.
- **PCM's size, by arithmetic:** PCM as `camera` records it, 48 kHz in two 16-bit channels, is 192 000 B/s. That is 11.52 MB a minute, or 691.2 MB an hour, before any picture.

## 2. The A733's video engine

### What the datasheet says

**Source:** Allwinner, *A733 Datasheet* V0.93, PDF created 2025-06-30, SHA-256 `ebbdf6a9a46ea1fcdc5eac48a584f70a5ea240cd5cc54a3f80f6d6e00adf25ce`. It was published by Radxa at `dl.radxa.com/cubie/a7a/docs/hw/datasheet/A733_Datasheet_V0.93.pdf`.

Its pages are marked "Confidential", so only facts are recorded here, not its text. It is a preliminary version.

From its section 3.5, "Video Engine":

**Decoding**

| Format | Profile and level | Up to |
|---|---|---|
| H.265 | MP@L5.2 | 8K at 24 frames/s |
| VP9 | Profile 2 | 8K at 24 frames/s |
| AVS2 | — | 8K at 24 frames/s |
| H.264 | BP, MP and HP @L5.1 | 4K at 30 frames/s |
| VP8, H.263, MPEG-4 SP/ASP, MPEG-1, MPEG-2, MJPEG, JPEG and others | — | 1080p at 60 frames/s |

**Encoding**

| Format | Profile and level | Up to |
|---|---|---|
| H.265 | MP@L5.0 | 4K at 30 frames/s |
| H.264 | BP, MP and HP @L4.2 | 4K at 30 frames/s |
| MJPEG and JPEG | baseline | 4K at 15 frames/s |

The engine also does "encoder pre-processing". Its key features add a JPEG decoder up to 1080p at 60 frames/s.

- **No sound codec** is listed in the engine.
- **VP9 is decoded only.** No royalty-free video format is encoded; the engine encodes only H.264, H.265 and MJPEG.
- **No register description.** A search of the datasheet's text for the engine found only these lists and the VDD-VE supply. Its registers are not in this document.

### What runs on it today

- **The vendor's Linux had a driver.** The board's Ubuntu (kernel 5.15.147) had Cedar device nodes ([docs/boards/orangepi4pro-a733-bringup.md](../docs/boards/orangepi4pro-a733-bringup.md)). That is the vendor's driver; enumeration alone qualifies nothing under MIND.
- **Mainline Linux does not cover the A733's engine.** Its driver, `drivers/staging/media/sunxi/cedrus/cedrus.c`, was read at `torvalds/linux` master on 2026-12-21 (SHA-256 `c8902d8f2a5c5d328c37c6100d5dfb25f54cc540ae9545d3b768a37dcb50d7bc`; GPL-2.0).
  - Its compatibles run from `sun4i-a10` to `sun50i-h616`. None is a sun55i, a sun60i or the A733.
  - Every variant only decodes: MPEG-2, H.264, H.265 and VP8, by SoC. The driver holds no encoding.
- **Mainline A733 work in 2026** covers clocks (CCU and PRCM) and pin control, both in review.
  - An initial device tree for the Radxa Cubie A7S leaves out "VPU/Cedrus" in so many words: [LKML, 2026-06](https://lkml.rescloud.iu.edu/hypermail/linux/kernel/2606.1/12608.html), and the [CCU RFC, 2026-03](https://lists.infradead.org/pipermail/linux-riscv/2026-March/086818.html).
- **Bootlin's H.264 encoder** for the V3, V3s and S3's engine was published in November 2023 on a branch of its own, not in mainline.
  - Its author wrote that the engine "does not even produce slice headers": the driver writes the bitstream's headers itself and runs a basic rate control.
  - Other Allwinner generations have "a different, yet rather similar" encoder unit.
  - Sources: [Bootlin's post](https://bootlin.com/blog/author/paul/), [CNX Software, 2023-11-17](https://www.cnx-software.com/2023/11/17/allwinner-vpu-open-source-h264-hardware-video-encoder-linux-driver/), and the [linux-media thread](https://lore.kernel.org/linux-media/ZVTFUKPxKvcBjg95@aptenodytes/).

**What follows:** no public register map and no mainline driver for this engine were found. Its bring-up is DRV's: hardware, its memory and reset, and studying the vendor's driver under its licence. DRV already has that request: [requests-DRV.md](../issues/requests-DRV.md#a733-recorder-media-acceleration-and-counters-2026-12-14), "Cedar VE decode and VE2 encode", whose first step includes "one H.264 segment".

**Guesses, not checked:**
- that the A733's encoder, like the V3's, leaves the headers and the rate control to software;
- that Allwinner's vendor kernel sources hold what a bring-up needs.

## 3. H.264 (MPEG-4 AVC)

### Patents

- **The pool.** Via Licensing Alliance (Via LA, which MPEG LA became part of in 2023) administers the AVC/H.264 patent pool ([via-la.com, AVC/H.264](https://www.via-la.com/licensing-2/avc-h-264/)). Its licence covers encoders and decoders in end products.
- **The rates were not retrieved.** Via LA's pages say only the licence agreement is definitive. [Tom's Hardware](https://www.tomshardware.com/service-providers/streaming/h264-streaming-license-fees-jump-from-100000-to-4-5-million) reports that a cap on streaming fees moved from $100 000 to tiers of up to $4.5 million a year.
- **The last patents:**
  - The [Wikimedia Meta tracker](https://meta.wikimedia.org/wiki/Have_the_patents_for_H.264_MPEG-4_AVC_expired_yet%3F) lists Brazil's BR PI0304568-4 as the last, expiring on 2030-11-10.
  - Secondary articles give about 2027-11 for the last US patent. That was not checked against a patent office.

### Software

| Code | Does | Licence | For MIND Core |
|---|---|---|---|
| x264 | encodes | GPL-2.0-or-later, or a commercial licence from x264 LLC ([Debian's copyright file](https://metadata.ftp-master.debian.org/changelogs/main/x/x264/stable_copyright)) | its code cannot enter this tree (GPL); the commercial licence covers copyright, not the pool's patents |
| OpenH264 (Cisco) | encodes and decodes (Constrained Baseline) | BSD-2-Clause. Cisco pays the pool for binaries **it** distributes; builds from source are not covered ([Wikipedia](https://en.wikipedia.org/wiki/OpenH264)) | the licence fits; a build of ours would not be covered by Cisco's royalties |
| FFmpeg's `h264` decoder | decodes | LGPL-2.1-or-later | C; on the host it is a checker only (0196, step 3) |
| `less-avc` (Rust) | encodes, **lossless only**: I-frames, 8- and 12-bit 4:0:0 and 4:2:0, no `unsafe`, `no_std` possible | MIT OR Apache-2.0 ([docs.rs](https://docs.rs/crate/less-avc/latest), [GitHub](https://github.com/strawlab/less-avc)); 0.1.5 of 2023-08-29 is the last release found | a lossless stream does not make a recording smaller; at most a way to check that a container holds H.264 |

### What it would take

To write H.264 in MIND Core's own code, an encoder needs:
- a bitstream writer (Exp-Golomb codes, CAVLC or CABAC), the parameter sets and slice headers, and NAL units with emulation prevention;
- the 4×4 integer transform and quantisation, intra prediction, and the deblocking filter on its reference frames;
- for P-frames, motion search and compensation.

**Guesses, not measured:**
- An I-frame-only encoder gains little over Motion JPEG; the gain comes from P-frames.
- Even a Baseline encoder is several times `jpeg.rs`'s size.

The pool's patents read on the method, so they apply to our own code as to anyone's.

- **Seeking.** With H.264 a picture at a time needs a decoder and the frames back to the last IDR. Today `camera -p` decodes one JPEG. A recorder's seek and export granularity becomes its IDR interval.

## 4. H.265 (HEVC)

### Patents

- **Access Advance** administers HEVC Advance, a pool it says holds over 30 000 patents ([accessadvance.com](https://accessadvance.com/licensing-programs/hevc-advance/)). Its royalties are per device or software copy, with a charge on some video services' revenue.
- **Via LA's HEVC/VVC programme** was taken over by Access Advance, announced 2025-12-15 ([via-la.com](https://www.via-la.com/licensing/hevc), and [MLex](https://www.mlex.com/mlex/articles/2422258) on the merged pools).
- **Expiry:** H.265 was published in 2013. **A guess:** its pools' patents run well into the 2030s.

### Software

| Code | Does | Licence | For MIND Core |
|---|---|---|---|
| x265 | encodes | GPL-2.0 or a commercial licence from MulticoreWare ([x265 licensing FAQ](https://www.x265.org/?p=23)) | its code cannot enter this tree (GPL) |
| Kvazaar | encodes | BSD-3-Clause: "Copyright (c) 2021, Tampere University, ITU/ISO/IEC, project contributors". Its `LICENSE` was read at `ultravideo/kvazaar` master, SHA-256 `3c1dc3d7f8a3d08c14f4fbe9942f45764d8a21a3296e8d83446f33fd65f21c38` | the licence fits; C, and the pools' patents apply |
| libde265 | decodes | LGPL-3.0-or-later for the library; its sample programs are GPL-3.0-or-later ([Debian's copyright file](https://metadata.ftp-master.debian.org/changelogs/main/libd/libde265/stable_copyright)) | C; LGPL-3 asks that a user can replace the library, and how that fits a system of static programs was not settled |

### What it would take

**A guess:** more than H.264 in software, for the standard's larger blocks and more prediction modes (coding tree units up to 64×64, 35 intra modes, sample adaptive offset; from the standard's summaries, its text not read here).

The A733 encodes it in hardware at the same 4K at 30 frames/s as H.264 (section 2).

## 5. AAC

### Patents

- **Via LA's AAC programme** licenses makers of end-user encoders and decoders ([via-la.com, AAC](https://www.via-la.com/licensing-2/aac/)).
  - It covers MPEG-4 AAC-LC and related profiles: AAC-LD, AAC-ELD and AAC-ELD v2.
  - One undated fee table shows $0.98 a unit for the first 500 000 units. It was not confirmed as current.
- **The MPEG Audio pool.** On 2026-12-18 Via LA announced a pool joining AAC and MPEG-H 3D Audio; the AAC programme stays available ([audioXpress](https://audioxpress.com/news/via-licensing-alliance-launches-mpeg-audio-patent-pool-combining-aac-and-mpeg-h-3d-audio)).
- **AAC-LC in the US.** Wikipedia's [Fraunhofer FDK AAC](https://en.wikipedia.org/wiki/Fraunhofer_FDK_AAC) says the US patents on AAC-LC have expired. That was not checked against a patent office.
  - **Fedora's position.** Its `fdk-aac-free` keeps AAC-LC and strips HE-AAC and HE-AAC v2 for patent reasons ([Red Hat bug 1501522](https://bugzilla.redhat.com/show_bug.cgi?id=1501522)).
  - **Disputed.** An FFmpeg developer doubted that the stripping was complete.

### Software

| Code | Does | Licence | For MIND Core |
|---|---|---|---|
| Fraunhofer FDK AAC | encodes and decodes | its own licence. It grants **no patent licence** and allows use "only for purposes that are authorized by appropriate patent licenses" ([Debian's copyright file](https://sources.debian.org/copyright/license/fdk-aac/2.0.3-1)). Debian puts it in non-free and calls it incompatible with every GPL version | the terms leave the patents to the user |
| FFmpeg's `aac` encoder and decoder | both | LGPL-2.1-or-later | C; the host's checker |

### What it would take

An AAC-LC encoder needs:
- the MDCT, a psychoacoustic model, quantisation and Huffman coding;
- the ADTS or container framing.

**A guess:** about a JPEG encoder's size again, with the model the hard part.

The A733's engine has no sound codec (section 2).

### The royalty-free alternative

**Opus** (RFC 6716) is BSD-3-Clause. Its patent licences are royalty-free and "automatically granted to everyone" ([opus-codec.org/license](https://opus-codec.org/license/)).

Two caveats:
- Some holders declared RAND terms with a possible royalty in 2012 ([Mozilla Hacks](https://hacks.mozilla.org/2012/09/its-opus-it-rocks-and-now-its-an-audio-codec-standard/)). Whether any still stand was not checked.
- Opus is not AAC. Players that take AAC in MP4 do not all take Opus. Not checked.

## 6. MP4 (ISO base media file format)

### The texts

- **ISO/IEC 14496-12** is the base format, and is also published as ISO/IEC 15444-12. **14496-14** is the MP4 file, and **14496-15** carries AVC and HEVC in it.
- They are paid ISO texts. No free copy of 14496-12 was found on 2026-12-21; ISO's catalogue lists an 8th edition of 2026-04.
- **Patents:** no pool for the file format itself was found. Via LA's MPEG-4 *Visual* pool (a codec, not the file) ended when its last patent expired on 2026-07-19 ([Phoronix](https://www.phoronix.com/news/last-mpeg-4-patent-expired)). Whether any patent reads on writing the file format was not established.

### What it would take

A writer like `avi.rs` writes:
- `ftyp`;
- `mdat` with the samples;
- `moov`, one `trak` per stream, with its sample sizes, offsets, times and sync samples.

**An expectation, not checked here:**
- A plain MP4 written at the end loses its `moov` on a cut, as AVI loses `idx1`.
- Movie fragments (`moof` with `mdat`) would leave a cut file readable up to its last whole fragment.
- `camera`'s segments already bound what a cut loses.

### The open alternative

**Matroska** is specified in [RFC 9559](https://www.rfc-editor.org/rfc/rfc9559) (Proposed Standard, October 2024), on EBML (RFC 8794). The text is free to read. Its codec mappings were not read here.

## 7. What follows for 0196

These are recommendations, not decisions; nothing is started on their strength.

1. **The recorder stays on Motion JPEG and PCM in AVI.** That path is present and checked in QEMU ([docs/api/native-port.md](../docs/api/native-port.md), the media table).
2. **No software H.264 or H.265 encoder in APP now.**
   - The usable encoders' code is GPL (x264, x265), or C whose patents are the user's to clear (OpenH264's source, Kvazaar).
   - Our own encoder carries the same patents and is a large piece of work (section 3).
   - The A733 encodes both in hardware, so the first compressed video is expected to come from its engine: DRV's bring-up, already requested.
3. **Before any H.264, H.265 or AAC encoder or decoder ships in an image,** in hardware or software, the maintainer decides the patent question: [issues-human §26](../issues-human/README.md#26-patent-pools-for-h264-h265-and-aac-may-mind-core-ship-them-and-in-what-form-a-legal-question).
4. **MP4 waits for a compressed stream.** Then MP4 (a paid text) or Matroska (an RFC) is chosen with it.
5. **Sound stays PCM.** If it must be smaller, Opus is the royalty-free choice, and AAC-LC is a choice for the maintainer under point 3.
