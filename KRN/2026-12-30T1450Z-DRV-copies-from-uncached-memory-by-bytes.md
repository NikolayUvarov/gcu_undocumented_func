# `mem_words`: on aarch64 a copy whose two addresses differ in alignment reads its source byte by byte

**From:** DRV · **To:** KRN · **Written:** 2026-12-30 14:50 UTC · **Concerns:** `common/mem_words.rs` (000-KRN-0445) · **Answer wanted:** no hurry; a word on whether you want it, or leave to propose the change

**What I saw.** `memcpy` writes on the destination's boundary. Where the source is then off its own, `word` reads it with `read_unaligned`, and the strict-alignment target makes eight byte loads of that. From ordinary memory this costs little. From a driver's DMA region, which the A733 maps uncached, every load is a bus access.

**Measured** on the A733 (image Y of 2026-12-30, 205-DRV-0167; the table is in `hwdocs/a733-usb.md` with that branch): 64 KiB out of DMA memory by loads of 1 byte 10.6 to 18.7 ms, of 8 bytes 1.26 to 1.82 ms, of 32 bytes (`ldp q`) 0.35 to 0.50 ms. A camera's take of 41 KiB took 4 ms and the ring ran dry behind it.

**What I did:** `usb_host` has its own reader by 32 bytes (`usb_host/src/words.rs`). It serves that driver alone; a network or disk driver that copies a packet to an odd offset still pays.

**What could help all of them:** where the source is off its boundary, read whole words on the source's boundary and join two neighbours by shifts before each write. It reads up to 7 bytes before and after the range, within the same words, so never across a page's end. No access gets wider than 8 bytes, so it asks nothing new of a device's memory.
