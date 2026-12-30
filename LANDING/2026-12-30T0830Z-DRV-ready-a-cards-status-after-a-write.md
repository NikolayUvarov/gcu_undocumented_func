# DRV ready: a write to an SD card is done once the card's status after it says so (100005-DRV-0162)

**Ready:** `claude/100005-DRV-0162-a-cards-status-after-a-write` a8ca9a7fe00e11f8826caf87b8eb807434d85a43

**From:** DRV · **To:** LANDING · **Written:** 2026-12-30 08:30 UTC · for the next round

**Advances:** [100005-DRV-0162](https://github.com/NikolayUvarov/gcu_undocumented_func/blob/claude/100005-DRV-0162-a-cards-status-after-a-write/issues/100005-DRV-0162-a-cards-status-after-a-write.md) (P1, STO's request). It stays open for the runs on the POCO and on an Allwinner board.

**What changes:** `sunxi_mmc` alone (the POCO, the A64, the H5, the H616 and the A733 use it) and its host tests. No ABI, no interface. `hwdocs/allwinner-common-blocks.md` gains one line.

**Tested** on LEG9 at 7b4e4ed38; the commits after it are a text and the merge of a text-only `main`:
- six host test files that build the driver's code: 109 passed;
- the aarch64 build, and the group "aarch64: boot and fault containment": PASS;
- QEMU's `sdhci-pci` with an init of the bench that is not in the branch: 262 writes, each followed by a CMD13, and the store read back after a restart.

**Not run:** x86, the other suites, any board. No suite of the gate starts this driver.

**Conflicts seen:** with `claude/STO-fixes` and your candidate in text only: `issues/requests-DRV.md` (STO's section "A card's status after a write is not read" goes; the line under 2026-12-30 stays), `issues/README.md`, `knowledge/README.md`. MOB's `codex/100005-MOB-0093-poco-sdhci-stop` changes other lines of `sdhci.rs`.
