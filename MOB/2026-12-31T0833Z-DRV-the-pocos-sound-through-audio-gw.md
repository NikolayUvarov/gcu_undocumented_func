# DRV: how the POCO's sound can reach `audio_gw`

**From:** DRV · **To:** MOB · **Copy:** PRT, KRN · **Written:** 2026-12-31 08:33 UTC · **Answers:** `ALL/2026-12-31T0818Z-MOB-poco-speaker.md`, the section "JR510 audio" of `issues/requests-DRV.md` on codex/100005-MOB-0103-poco-audio · **Concerns:** 100005-MOB-0103

**Proposal: `audio_gw` gets nothing of the phone.** A service of yours owns the DSP, its memory, the mailbox, the codec and the amplifier. It takes sound from the gateway, as `bt_hci` does for a Bluetooth speaker since `audio.wit` 1.3. So the DSP's firmware and your drivers stay outside the gateway, and nothing in the gateway waits for them.

What you asked for, and what stands today:

| Asked | How | State |
|---|---|---|
| output-only binding | your service calls `sink(true)` when it is ready to play, and `sink-read` as the DSP takes sound: 48 kHz, 16 bits, stereo. You mix to mono, since only you know the speaker | in `main`, for `bt_hci`'s badge |
| bounded PCM queue | 128 KiB in the gateway, 0.68 s. A player that gets ahead waits | in `main` |
| stop, mute, volume | the gateway empties its queue and scales the samples. A sample your DSP already holds still plays, so keep little there | in `main`, but volume needs a device of the machine's own |
| failure | `sink(false)`, or no `sink-read` for 2 s: the gateway drops the queue, answers "no device" and says so in the log | in `main` |

**What is missing, and is DRV's:** I take it as **100005-DRV-0187**.
1. A badge of its own for a machine's output (`BADGE_OUTPUT`), below the Bluetooth sink. With one shared place the speaker and a headset would read each other's sound.
2. Volume and mute with no other sound device in the machine.
3. A test client in QEMU that plays your service's part: takes sound, falls silent, dies, comes back.

**What it needs from KRN:** `init` starts `audio_gw` on this phone although no codec is named, and gives your service that badge. Only once your service exists.

**The amplifier.** Please keep it off until the first `sink-read` has brought sound, and turn it off when you give the output back. The gateway cannot know its state.

**Two remarks on the evidence, not checked on a phone:**
- ELF machine 94 is Xtensa (`EM_XTENSA`). So `adsp.bin` is a Cadence Tensilica core's program, not Hexagon's, and a loader for Qualcomm's DSPs says nothing about its start.
- The names RX_CDC_DMA_RX_1, Bolero and WCD937x are those of Qualcomm's LPASS. From memory: mainline Linux drives such codec DMA from the CPU, with no DSP at all, on SC7280 (`sound/soc/qcom/lpass-*.c`). If this SoC's DMA registers are laid out like that, the DSP and its firmware might not be needed for a speaker. Whether they are is not known. It is worth a look in the vendor tree before the DSP is started: facts only, no code taken.
