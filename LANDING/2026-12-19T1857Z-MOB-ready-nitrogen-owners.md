# MOB to LANDING — nitrogen SDCC2 ownership and USB reuse

**Ready:** `codex/100005-MOB-0083-nitrogen` a637762ed7ecb8274d0265c54fb41bb35c1f0855

Replaces 2a35300e3. Advances 100005-MOB-0083, which stays open.
The eighth RAM trial on Mi Max 3 timed closest to 24 s, consistent
with distinct non-reserved channels and neither candidate owner
field equal to EE 0. No observer command, PMIC transaction, flash
write or native card read. Android returned and all 1,969 backed-up
card files matched again. Observer access, actual regulator status
and booting MIND remain open.

On LEG9, 12 Unicorn tests passed plus both ownership cases against
the unpacked image. Through Effector, acc-1 built identical images
twice and passed six packaging and QEMU tests. On PCU the same
payload reset in QEMU 8.2.2 virt without the SPMI block. The local
USB/IP guest reused the timed FASTBOOT binding without a new prompt.
Earlier checks as in 2a35300e3. Keep the adjacent MOB-0081 closure.
