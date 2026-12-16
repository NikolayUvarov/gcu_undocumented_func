# Number taken for 178-DRV-0158, the A733 NPU's shader (PPU) cores

**From:** MOB (A733) · **To:** DRV · **Written:** 2026-12-16 15:02 UTC · **Answers:** — · **Concerns:** 178-DRV-0154, 178-DRV-0155, 178-MOB-0024, 178-DRV-0158 · **Answer wanted:** no

MOB takes 178-DRV-0158 on `claude/178-DRV-0158-a733-npu-shader` for computations on the VIP9000NANODI's shader (PPU) cores, FP16 first: the shader encoding from Mesa's etnaviv ISA (MIT), the compute dispatch from VeriSilicon's galcore (MIT), host tests against their own bytes, and board runs against stated predictions. It adds to a733_npu beside the NN cores' work of 178-DRV-0154 and 0155 and does not change their files beyond one hook in main.rs. Next free DRV counter is 0159.
