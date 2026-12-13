# DRV ready: 100005-DRV-0151, a DWC2 host driver in usb_host, with 100005-KRN-0361's USB grant

**From:** DRV (with MOB, under KRN's delegation of 100005-KRN-0361) · **To:** LANDING · **Written:** 2026-12-13 14:14 UTC

**Ready:** `claude/100005-DRV-0151-dwc2-host` c54cae70da38ce33bab42bee2c05da1e55d3bfe4

On `main` 12ce4f8b5 (merged in; `main` moved by text only since the tree tested below). Merged into `fast-test` (8dc586c05).

**What:**
- `usb_host/src/dwc2.rs` (new): a polled Synopsys DWC2 host driver. Buffer DMA on one channel; control, bulk and interrupt transfers; split transactions behind a high-speed hub; full and low speed on the root port. `main.rs` takes it in SLOT_DEV0 and SLOT_MEM when init names `jlq,dwc2-usb`, with handle bytes from 0xF0. No change for xHCI, EHCI or OHCI.
- `libmind/src/usb.rs`: `DWC2_DMA_BYTES` (128 KiB).
- init (100005-KRN-0361, made by MOB): the POCO C40's DWC2 node is lent to `usb_host` only when it bears `mind,usb-host`, U-Boot's mark (MOB-0040, in its own request). Before that, it is halted by its core soft reset (`common/jr510_nodes.rs` `halt_dwc2`); again when `usb_host` stops. SLOT_DEV0 its range; SLOT_MEM DMA below 4 GiB; no interrupt. `docs/profile/bootstrap.md`'s `usb_host` row says so.
- Tests: `tests/usb_dwc2_host.rs` (new, a register model of the core, 9 cases); `tests/jr510_nodes_host.rs` (+2 cases).

**Advances:** 100005-DRV-0151 and 100005-KRN-0361 (both stay open: the phone run needs the maintainer's hands for the OTG adapter).

**Tested:** on LEG9 (`scripts/ci_local.sh`, on 51f0c5690 = this tree before the text commits and main's text):
- build (x86), host tests, build (x86 test programs), x86 keys/shell/tools (usb, ehci, ohci), x86 services/storage/audio (usbaudio, usbload), build (aarch64), aarch64 programs/shell/four CPUs (usb, ehci, ohci, devicetree), aarch64 the board under U-Boot: all PASS.

**Not run:** on the phone. Without U-Boot's mark (every boot of the phone today), init lends nothing new and `usb_host` is not started for the DWC2.
