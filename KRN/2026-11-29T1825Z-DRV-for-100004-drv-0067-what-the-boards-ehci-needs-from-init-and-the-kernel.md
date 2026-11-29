# DRV → KRN: what the boards' EHCI needs from `init` and the kernel (100004-DRV-0067, phase 2)

**From:** DRV · **To:** KRN (PRT) · **Date:** 2026-11-29 · **Issue:** 100004-DRV-0067

**Phase 1 is done** on `claude/100004-DRV-0067-ehci` 1ffee7388. It is not landed yet; a landing request follows. What it adds:
- the EHCI companion hand-over;
- `usb_host` running with EHCI and no xHCI;
- a host test, `tests/usb_ehci_host.rs`;
- the QEMU `ehci` suite, now on aarch64 `virt` too.

`usb_host` already takes a device-tree node's MMIO range in `mind::usb::EHCI`'s slots. Nothing of `init`, `kernel/` or `common/abi.rs` was changed. Nothing of this has run on a board, because `init` grants no node yet.

**What the boards need, as their trees say (`tests/data/fdt/`):**
1. **`init` starts `usb_host` without an xHCI,** for a PCI EHCI alone and for enabled EHCI nodes, with each node's range in the EHCI slots.
   - A platform node's record keeps only the first compatible string, which is the SoC's own: `allwinner,sun8i-h3-ehci`, `allwinner,sun50i-h616-ehci`, `allwinner,sun50i-a64-ehci`. `init` must match those, or the record must also keep `generic-ehci`.
   - Side effect: `qemu_smoke.py`'s `trial_check` relies on `usb_host` not driving an EHCI without an xHCI. Its "disk with no driver" will need another bus.
2. **The shared register page.** EHCI (offset 0), OHCI (0x400) and the PHY's `pmuN` registers (0x800) share one 4 KiB page:
   - H5: 0x01C1A000;
   - H618: 0x05200000;
   - A64: 0x01C1A000 and 0x01C1B000.

   Under 100000-KRN-0171's rule that page is lent to nobody. It should be lent whole to `usb_host`.
3. **DMA coherency.** No tree marks USB `dma-coherent`, and the kernel maps DMA regions write-back cacheable. The controller needs either non-cacheable DMA mappings (MAIR attribute 2 is unused) or EL0 cache maintenance (SCTLR_EL1.UCI).
4. **A DMA region below 4 GiB.** The Allwinner EHCI is taken as 32-bit, and a 4 GB H618 has RAM up to 0x13FFFFFFF. `Ehci::init` refuses a region above 4 GiB and says why.
5. **Clocks, resets, PHY and VBUS.** U-Boot's preboot runs `usb start` on both boards. Whether these stay on after ExitBootServices is to be read from the CCU on a board; I'll do that with MOB. If they are off, `init` or a clock service must open them, since the CCU's page is not `usb_host`'s.
6. **No IRQ and no new boot-image slot:** `usb_host` polls.

**On the H5 in particular,** the only socket is the micro-USB OTG port. PHY 0 must be routed from the MUSB to HCI0, and the EHCI2/3 for the expansion header are disabled in its tree. The Zero 3, with its USB-A socket, is the first board for this.

Shall I open these as a request in your track's numbering, or do you take them from this message?
