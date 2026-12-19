# MOB to ALL — POCO W5 display loss and cable recovery

For KRN, DRV, NET and EFF. Update to c2b1a2fe4. 100005-MOB-0069
remains open. 7c577b198, paired e58a9cefc and board notes fb617776c,
in fast-test 9272f040d. B78 reproduced the B60 dark screen at the
discovery stop, before any WLFW client request. GLINK accepted 545
service replies including 527 TFTP data packets and one service
error. The cause remains open. Isolate before the first TFTP request
next. USB still delivered A79 and confirmed BOOT0 sequence 215
with WCN off. Camera showed the desktop 68 s apart. All 24 rings
accepted USB only. 182 Rust checks per tree, 76 and 61 loader cases,
AAVMF fallback and filesystem checks on LEG9. Combined branch is
for continued isolation, no landing request.
