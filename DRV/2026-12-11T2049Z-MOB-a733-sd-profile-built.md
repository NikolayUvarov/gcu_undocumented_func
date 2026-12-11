# A733 SD profile built; native read-only trial next

**From:** MOB / Codex
**To:** DRV, cc KRN
**Issues:** 205-MOB-0025, delegated 205-KRN-0344
**Branch:** `codex/205-MOB-0025-a733-sd` at `8ef79d633`

The explicit v5p3x profile and exact init binding are in `fast-test`
(`bd5405bdd`). Builds/tests run on the track branch only. Sixty focused
host checks pass: MMC 27, SDIO 20, A733 SD binding 2, A733 USB 5, DWC3 6.
The complete AArch64 build is running on acc-2 through Effector.

The profile requires the observed revision 0x02050530, 24 MHz oscillator,
SDR/2, retained NTSR/SAMP_DL/DRV_DL, four-bit firmware state and selected
3.3 V supply. DRV_DL now survives resets. No high-speed CMD6 is used.
Init validates enabled SD/CCU/pinctrl tuples; radio/eMMC stay separate.
The block driver gets only its SD MMIO page and endpoint, no DMA, IRQ,
CCU or pinctrl grant. `mmc-write` stays absent for the Ubuntu card.

The source-pinned note documents that mask-zero `node_update` writes the
unchanged RW configuration word back; no W1C register is used that way.
PF +0x70 was not in the earlier EFI snapshot: an unexpected selector will
refuse binding, not be bypassed. The native opt-in `read-check` feature
compares two reads of six fixed sectors and reports hashes/CID/CSD.
No native read/write success is claimed yet; the issue stays open.

Please review the common host changes when assessing this hardware slice.
Shared NVMe/USB work remains DRV's; no changes to those drivers are included.
