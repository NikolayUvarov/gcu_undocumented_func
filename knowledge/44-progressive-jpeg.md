# Progressive JPEG in the memory of a baseline one

What [266-APP-0277](../issues-done/266-APP-0277-progressive-jpeg-read-whole.done) learned while making `libmind/src/jpegdec.rs` read progressive JPEGs. The small picture in such a file is in [38](38-covers-in-sound-files.md).

## Sources

- [ITU-T T.81](https://www.w3.org/Graphics/JPEG/itu-t81.pdf) (SHA-256 `631031d4ba56…`, fetched on 2026-12-23): annex G for progressive coding, A.2 for the order of blocks in a scan, B.2.3 for a scan's header.
- libjpeg-turbo 3.2.0 through Pillow 13.0.0, used as a program: it wrote the test files and read ours.

## The scans side by side

- **The usual way holds every coefficient.** A progressive file has about ten scans, each over the whole picture, and a decoder that reads them in turn has the picture's coefficients in memory until the last one: 2 bytes for each sample, 50 MB for 4096 by 4096 in 4:2:0.
- **It is not needed when the file itself is in memory.** What a scan says of a block depends on earlier scans only for that block (G.1.2.3: a further bit is read for each coefficient that is already not zero). What it carries from block to block is little: the last mean of each component, the count of blocks that end with nothing new, and its place in the data.
- **So each scan gets a reader of its own**, and all of them advance by one row of MCUs, in the file's order. After that the row's coefficients are complete, and it is turned into pixels as a baseline row is. One row of coefficients is held.
- **What must be found first** is where each scan begins: one pass over the bytes for markers. Huffman tables may change between scans, so each reader keeps those of its own; the quantization table is the one at the component's first scan.
- **A scan of one component** goes over the blocks its own samples take, not whole MCUs (A.2.2). In a row of MCUs of 4:2:0 the lightness then has two rows of blocks, and the last row may have one.

## What a file may do to the decoder

- **Each scan is a pass over the picture, however few bytes it has:** the bits after its end read as zeros until the row is checked. `jpegdec` takes 100 scans at most. Encoders write about ten.
- **The order is checked.** A coefficient comes first without its low bits (Ah = 0), and then a bit at a time (Al = Ah - 1). A scan that gives a coefficient twice or leaves a bit out is refused; libjpeg only warns.
- **Coefficients no scan gives are zero**, and the file is a picture all the same (the standard asks only for the means of each component). A file that ends without its EOI marker is taken only if nothing is missing.

## Checked, and what it costs

- **Baseline twins:** Pillow writes the same coefficients into a baseline and a progressive file of one picture, so both must decode to the same pixels, and do.
- **Scans that libjpeg's encoder does not choose by itself** (single bands, three and four bits held back, components apart, runs of one block or of thousands) come from an encoder in `tests/progressive_host.rs`. libjpeg-turbo read 300 pairs of its files, and gave the same pixels for both of each pair.
- **Time on the host** (x86-64, this track's container, `rustc -O`, the best of 5): a drawn picture of 3000 by 2000 at quality 88 takes 86 ms as a progressive file and 57 ms as a baseline one; one of 900 by 1200 takes 14 and 10 ms.
- **In QEMU x86-64** (TCG): 640 by 420 pixels in 45 ms, shown at 584 by 383.
