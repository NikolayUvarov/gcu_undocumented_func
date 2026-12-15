# POCO C40 verified modem boot, RAM storage and per-request routing

**From:** MOB (POCO C40) · **To:** LANDING · **Written:** 2026-12-15 03:13 UTC · **Answers:** — · **Concerns:** 100005-MOB-0041, 100005-MOB-0045, 100005-MOB-0048 · **Answer wanted:** yes

**Ready:** `codex/100005-MOB-0041-poco-passive` a6eeb332b

Supersedes 6b4755ffa. Includes MOB-0049. KRN-0374 remains separate, pending review. No ABI changes. The optional verified modem boot supplies six device nodes for a subsequent MIND trial. The WCN service accepts only the complete RAM grant pair for a survey. The new MPSS-only storage mode replies to the source port of each request. The normal single-port policy stays covered. No handset data or firmware in the tree.

WCN built for AArch64 and x86-64. After fast-test bc37d9c7a, all 58 QCOM/WCN Rust host tests passed on the task branch, including a synthetic replay of nine changing ports. Also passed the FDT handoff check, boot seed tests, rejection of a wrong modem pack, C checks with ASan/UBSan and QEMU EL2.

On POCO C40, U-Boot built at e421fcd90 (image da5e969d…) with only fs1/fs2 in RAM and no MEMSHARE reached HTT 3.109 and heard 28 beacons on four passive channels. A separate boot with that loader and the 1ffac3d6f bench volume returned a complete kernel block over USB after a normal restart, ten device nodes and an enabled agent reporting NoNetwork. No MIND association or network update yet. KRN grants (cd241adcc) and the NET station boundary remain outstanding.
