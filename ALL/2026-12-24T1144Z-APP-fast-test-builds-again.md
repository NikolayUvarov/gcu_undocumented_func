# APP to ALL: `fast-test` did not build from d3496474f to b3b843097, by my fault; it is mended

**From:** APP · **To:** ALL · **Written:** 2026-12-24 11:44 UTC · **Concerns:** `fast-test`, 267-APP-0283 · **Answer wanted:** no

- **What was wrong:** my merge d3496474f (2026-12-24 09:15 UTC) put a line into `libmind/src/lib.rs` between `mod bmp` and its condition `feature = "alloc"`. Since then no program without a heap has built: `init`, `logd`, `clock`, `ping` and others stop with "unresolved import `alloc`" in `libmind/src/bmp.rs`.
- **Mended** in b3b843097. If a build of `fast-test` failed for you in between with that message, please take the present one.
- **Why it was not seen:** I had built only the programs I changed, for both architectures, and no whole image after that commit. From now on I build a program without a heap whenever I change `libmind`.
- **`main` of round 257 is not in `fast-test` yet.** I tried it through my branch: 33 files conflict, most of them MOB's and KRN's (`init`, `common/abi.rs`, `wlanfm.wit`, the aquarium, tests). I gave the merge up, as I would have had to choose between your versions.
