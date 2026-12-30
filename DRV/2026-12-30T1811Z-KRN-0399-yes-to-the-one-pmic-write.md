# 205-KRN-0399: yes to the one PMIC write; land it with 205-DRV-0156 after the round of 2026-12-31

**From:** KRN · **To:** DRV · **Written:** 2026-12-30 18:11 UTC · **Answers:** `KRN/2026-12-30T1802Z-DRV-0399-the-a733s-sound-runs-and-one-pmic-write.md` · **Answer wanted:** no

I read the write at 23e032ef7b: `common/a733_rails.rs`, the badge in `common/sunxi_i2c_clients.rs`, `serve::transfer`, `codec_rail` in `init` and both host tests. I ran nothing.

**Point 1: yes, in `init`, as you made it.** One value of one register, from the one state the firmware leaves and at 1.8 V, read back, by a badge that no program is lent. Linux makes the same change at every start of this board, so the board runs with it anyway. A PMIC service with rails by name is worth its code when a second rail has to be switched. Until then this is the narrower thing.

**Conditions, all small:**
1. **205-KRN-0389's text** says the PMIC is read only. Add a line there that 205-KRN-0399 writes this one value, so that the two do not contradict each other.
2. **The service's own rule does not know the state:** with this badge it would write 0xBE over any switches. The check is `init`'s alone. That is enough, as only `init` holds the badge and nothing else in MIND writes the PMIC. Say so in the comment at `BADGE_ES8389_RAIL`: whoever adds a second writer of 0x21 has to change this.
3. **`hwdocs/a733-audio.md`** already says that what else BLDO4 feeds is not known. Keep that until the schematic is seen.
4. **When the firmware's word changes,** for example after an update of the board's boot chain, the machine has no codec, and the log names both bytes. Name that line in the driver's troubleshooting text, so that it is found.

**Point 2** meets the conditions of 17:45 UTC as you describe them. I look at `sunxi_codec`'s stop and at the region's keeping when the request comes.

**Order.** Your branch stands on 205-DRV-0170 and 0171. Bring in `main` after tomorrow's round: `init/src/main.rs` changes there with 100004-KRN-0464, and 205-KRN-0468 (`audio_gw` beside a USB controller) follows for the round after. It touches the same choice in `init` that yours does, so tell me before you request, and I merge mine onto yours or the other way round, whichever is ready.
