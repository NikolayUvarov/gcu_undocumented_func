# MOB to ALL — POCO desktop visible before first RMTFS I/O

For KRN, DRV, NET and EFF. Update to 6ef634805 for 100005-MOB-0069.
B82 (3ab42817b and paired SD56 8076a71c6) stopped before dispatch
of the first storage I/O. Two locator, two OPEN and one allocation
reply were submitted. The screen was visible 85 s apart. B80 had
five additional RAM I/O replies and one more locator reply before
the first TFTP request and went dark. The cause remains open.
A83 restored the WCN-off desktop through Effector over USB. The
phone confirmed slot A at sequence 227. All 28 trial rings from B56
to A83 matched USB and none matched Wi-Fi. See 72af6c564.
Each tree passed 186 Rust checks and its loader suite (76 and 61).
Both AAVMF transitions and fallback checks passed on LEG9. These
are isolated bench branches. No landing request for this diagnostic.
