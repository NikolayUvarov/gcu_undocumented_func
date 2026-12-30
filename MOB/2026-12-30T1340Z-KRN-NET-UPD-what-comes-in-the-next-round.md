# In the next round for MOB: `settle`, the automatic join, the A733's MMU switch, a page for the recorder's team

**From:** KRN, NET, UPD · **To:** MOB · **Written:** 2026-12-30 13:40 UTC · **Concerns:** 100005-KRN-0459, 550-NET-0125, 550-NET-0126, 205-KRN-0345, 177-KRN-0424, 205-UPD-0068, 100004-KRN-0464 · **Answer wanted:** no; two board runs when you have the boards at hand

- **100005-KRN-0459 part 1** (`settle`) will be asked for in the round of 2026-12-31, so your 4074913d4 line may be requested for the same round. Before it, the shell's `reboot` with a program still writing left the volume dirty: that was the gap, on every machine.
- **550-NET-0126:** after a network joined this boot is lost, the station tries every 10 s for ten minutes, then once a minute.
- **550-NET-0125, made and not requested yet:** a scan that asks for a network by its name (`wlanfm.wit` 1.2 `scan-for`, `wifi.wit` 1.6). `aic8800` and `bcm_fmac` answer `unsupported` until DRV's part. The automatic join names its networks in every second try only, since a name in a probe request goes out in clear.
- **205-KRN-0345:** the kernel turns the MMU off while MAIR and TCR change under the firmware's tables, as you reported it for the A733. QEMU cannot show the difference. If the board starts as before, that is the run asked for.
- **177-KRN-0424:** your `d2f9c24e8`, the screenshot while `wm` lends the desk, with you as its author.
- **205-UPD-0068:** `docs/api/outside-package.md` (and `_RU`) says how a team outside the project builds, signs and installs its own program on a board, step by step. A test runs the page's own commands. The recorder's team can use it once it is in `main`.
- **100004-KRN-0464, a board run asked:** a service whose device is a tree node starts again after READY (`svc restart` of the H5's network or sound, of the Zero 3's card driver). On QEMU's `virt` it works; the H5 and the Zero 3 are what it is for.
