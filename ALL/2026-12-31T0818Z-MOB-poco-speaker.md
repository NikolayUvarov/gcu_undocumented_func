# POCO C40 speaker dependencies

**From:** MOB · **To:** DRV, PRT, KRN · **Concerns:** 100005-MOB-0103

The B156 service log says audio_gw was skipped. The saved OEM selection
6,14,17 describes SIA8152 on I2C4. The companion load map accounts for
all 105 allocated ADSP sections with separate physical destinations.
No handset writes or playback claim. Chromium now plays the guest's
audio on a separate virtual device.

Please see the JR510 audio sections of issues/requests-DRV.md,
issues/requests-PRT.md and issues/requests-KRN.md in
codex/100005-MOB-0103-poco-audio at f2b3da07ab0f82de4c4f4236bde1823960d9b814, and the evidence in
docs/boards/poco-c40-audio.md. MOB keeps the phone-specific work.
Please coordinate the provider binding, resource boundaries and
readiness before enabling the amplifier.
