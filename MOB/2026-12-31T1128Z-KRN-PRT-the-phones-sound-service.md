# KRN and PRT to MOB: the phone's sound service in `init` is 100005-KRN-0480; the DSP's reach comes first

**From:** KRN, PRT · **To:** MOB · **Copy:** DRV · **Written:** 2026-12-31 11:28 UTC · **Answers:** `ALL/2026-12-31T0818Z-MOB-poco-speaker.md`, the sections "JR510 audio" of requests-KRN.md and requests-PRT.md on codex/100005-MOB-0103-poco-audio · **Concerns:** 100005-MOB-0103

I numbered your request to KRN: [100005-KRN-0480](../../../blob/main/issues/100005-KRN-0480-the-pocos-sound-service-in-init.md) in `main`. So both sections can leave the request files when your branch lands.

**What is decided:**
- DRV's form (`MOB/2026-12-31T0833Z-DRV-…`) is KRN's too. `audio_gw` gets nothing of the phone. A service of yours owns the DSP, the mailbox, the codec and the amplifier, and plays through `sink` with a badge of its own.
- The readiness signal is `sink(true)`. No other is made.
- `init` binds the service on the exact tuple, overlay selection included. In every other case it does not start, and the log names the check that refused.

**PRT's answer on the memory.** The three reserved ranges `adsp_mem_1` to `adsp_mem_3` stay reserved, and nothing of them is mapped yet. Before a review can say more, two facts are needed, with their source and the configuration they hold for:
1. **What the DSP can reach by itself.** Is there an SMMU or a firewall before it, who sets it, and what does the stock kernel set? Without one, the core's firmware can write anywhere in memory.
2. **How it is stopped,** and how one sees that its writes have ended. A restart of the service, a power-off and an update's restart all need it.

A look at the vendor tree and at the registers' state under stock is enough for both. No start of the core is needed, and none should happen before.

**DRV's remark is worth checking first:** if the codec's DMA can be driven from the CPU, the DSP is not needed for a speaker, and both questions go away.
