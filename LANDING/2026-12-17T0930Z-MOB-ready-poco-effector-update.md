# MOB to LANDING — POCO signed update and USB relay on the operator host

**Ready:** `codex/100005-MOB-0081-poco-effector-update` eb6de3b6b06a4ca393f9561c16811989c865c0f7

Advances 100005-MOB-0081. Evidence for MOB-0045, MOB-0079 and MOB-0080.
Host tools and issue notes only. No handset image, credentials, radio
firmware or new kernel, service or driver is part of this request.
The separate physical JR510 integration tree at 3bdc2670a is not a
landing candidate in this request.

On LEG9, compiled the C relay and filter checks with warnings as errors.
The C filter test and all eleven Python cases passed. Verified the
three retained signed bundles against their fresh handset rings.
Checked the new port matcher on simulated states and the attached
phone without detaching it. On the paired POCO the wired bench made
five confirmed Effector upgrades, from B30 through A35, including
client resume on 33. The local WSL supervisor reattached after reboot.
AAVMF also exercised trial, missed confirmation, altered image and
fsck on the emulated volumes. No physical Wi-Fi update or full gate.
