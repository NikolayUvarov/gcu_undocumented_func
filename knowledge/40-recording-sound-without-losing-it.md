# Recording sound without losing it

What [269-APP-0270](../issues-done/269-APP-0270-rec-records-the-microphone-into-files.done) learned while writing `rec`. The configuration, unless said otherwise: x86-64 in QEMU (TCG, 4 CPUs) in this track's container, 2026-12-24, HD Audio, the boot volume a FAT16 of 124 MB on a raw disk image.

## How long a program may leave the microphone

`audio_gw` keeps the sound a reader has not taken yet, and how much depends on the device (read in `audio_gw/src` at 3aab7226f; 48 kHz, 16-bit, two channels):

| Device | Kept | Where |
|---|---|---|
| AC'97 | 1 MiB, 5.5 s, beside the DMA ring | `KEPT_BUFFERS`, `main.rs` |
| USB Audio | 256 KiB, 1.4 s | `KEPT_BYTES`, `usbaudio.rs` |
| HD Audio (PCs) | the DMA ring alone: 64 KiB, 341 ms | `CAPTURE_BUFFERS`, `hda.rs` |
| The H5's codec | the same 341 ms | `sunxi_codec.rs` |

QEMU's test tone runs up to 1.4 times as fast as real time ([13](13-checking-recordings-in-qemu.md), section 2a), so there the 341 ms last about 244 ms.

A longer copy for HD Audio is asked of DRV ([requests-DRV.md](../issues/requests-DRV.md), "A longer capture buffer for a recorder").

## What a write to the disk takes

`rec` first wrote a second of sound at once: 192,000 bytes, then a flush. Measured in the program, in milliseconds:

| | One channel (96,000 bytes) | Two (192,000 bytes) |
|---|---|---|
| The write | 369 to 483 | 582 to 964 |
| The flush | 17 to 29 | 19 to 52 |
| The free space asked | 1 to 2 | 1 to 11 |

So the write was the long part, not the flush, and every second of the microphone's sound had a gap: 29 in a recording of 30 s. These are TCG's figures; no real disk was measured.

**What mended it:** `rec` writes pieces of 16 KiB, one call to `vfs_server` (`CHUNK` in `libmind/src/fs.rs`), and reads the microphone between two. The same check then lost nothing in the three runs made of it, one with a silent microphone. Pieces end at multiples of 16 KiB in the file, so that past the header's own sector `vfs_server` writes whole sectors past its cache (`write_run` in `vfs_server/src/fat.rs`); whether that alone makes them faster was not measured apart.

**What it does not mend:** one call that takes longer than the gateway keeps. A slow USB stick may well hold a flush for longer than 341 ms (a guess, not measured here): `rec` then says how often sound was lost, and where, in the file's notes.

## What a WAV file under way looks like

- `rec` writes `0xFFFFFFFF` as both lengths in the header until the recording stops. A file with them, or with a length other than what is there, is one whose stop never came: its sound is all there is after the header, down to a whole frame.
- **Stopping QEMU** 7.0 s into a recording left 7.9 s of sound in the file. The 7.0 s are counted from the line that names the file, and `rec` begins the file only when it has heard a second, by which it tells one channel from two.
- **A killed program** leaves what it wrote since the last flush too: `vfs_server` still has it.
- What a real medium keeps after a power cut depends on the drive's own cache ([307-DRV-0055](../issues/307-DRV-0055-what-a-flush-reaches-per-driver.md)); QEMU says nothing about that.

## A program's memory

A program gets 16 MiB unless its launcher gives it more (`HEAP_MAX_BYTES`, `common/abi.rs`). The first `rec` read a test file of 6.7 MB and then spread it to two channels in a vector that grew by doubling: `memory allocation of 13440000 bytes failed`. It reads the file as it goes now.
