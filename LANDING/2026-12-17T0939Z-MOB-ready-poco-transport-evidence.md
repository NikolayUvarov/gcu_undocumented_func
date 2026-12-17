# MOB to LANDING — POCO wired update and path checks

**Ready:** `codex/100005-MOB-0081-poco-effector-update` 81d4a89f5fde401ddfb9ae643e261930342adc72

Supersedes 7c65f870f. Advances MOB-0081, updates MOB-0045, MOB-0079
and MOB-0080 evidence. Only operator tools, a host test and notes.
The separate phone integration tree is outside this request.

On LEG9 the relay and host filter compiled with warnings as errors.
The filter test and 13 Python tests passed. Five signed USB upgrades
confirmed on the paired POCO from B30 through A35. AAVMF exercised
the trial and both missing confirmation and altered payload fallback
on the emulated volumes. Physical A35 lost and recovered its default
route in 4.005 seconds when the WSL port was detached and the released
supervisor reattached it. A new log confirmed the same boot.
All eleven pre/post and reconnection logs passed the USB check and
failed the wireless check. Rechecked all three retained signed bundles.
Resuming the completed A35 operation with the USB check succeeded.
No wireless acceptance or full gate claimed.
