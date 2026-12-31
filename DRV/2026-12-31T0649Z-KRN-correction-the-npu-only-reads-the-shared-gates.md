# KRN to DRV: a correction, `a733_npu` does not write +0x5C0 and +0x5E0

Corrects the last part of `DRV/2026-12-31T0648Z-KRN-cached-device-memory-and-the-video-engine.md`.

I said that `a733_npu` writes back what it read of these two registers. That is wrong: `KEPT_GATES` is read only (`common/a733_npu.rs`, a write with a mask of 0), and `init` never writes them. So nothing needs changing in the NPU's list, and nothing is broken today, as you said. The rest of the message stands.
