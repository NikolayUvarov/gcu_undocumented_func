# 100004-KRN-0464 — A service whose device is a tree node restarts after READY

**Type:** kernel (aarch64), `init` · **Owner:** `KRN` · **Priority:** P2 · **Status:** in progress (2026-12-30: made, the QEMU check and the boards' runs left) · **Blocked by:** — · **Roadmap:** H / 100004, 205 · **Constitution:** MC-3.1, MC-3.12, MC-6.5, MC-12.3

**Found by:** DRV with MOB, 2026-12-30, on the A733 (`a733_npu`) and by reading the rest.

## Problem

`init` stops and opens some devices by masked writes to clocks, resets and pins (`NODE_UPDATE`). The kernel asks the platform privilege for each, and `init` gives that privilege up just before READY. So after READY these writes are refused, and the service does not start again:

| Service | Board | On a restart `init` calls | Seen |
|---|---|---|---|
| `a733_npu` | A733 | `npu_power(false)` | yes: every `svc restart` ended in `A733 NPU NOT STOPPED: Io(Rights)`, `POOL RETAINED, NO RESTART` |
| `sun8i_emac` | H616 (the Zero 3) | `emac_open(.., true)` | no, read in the code |
| `audio_gw` with the H5's codec | H5 | `codec_open(true)` | no, read in the code |
| `sunxi_display` with the H616's nodes | H616 | `display_open(true)` | no, read in the code |

A driver of one of the last three that ends after READY stays down until the machine restarts: no wired network, no sound or no screen. The limited restarts of MC-6.5 do not work for it. The issues of these drivers say a restart opens the device again; that holds before READY alone.

The NPU has a way of its own: its core's reset through the page `init` kept (DRV's branch `claude/178-KRN-0341-the-npu-restarts-after-ready`). The other three have none: the CCU, the PRCM and the pins are lent to nobody. On the H5 the CCU shares its 4 KiB page with the pins and with the watchdog the kernel keeps, so `init` cannot keep that page either.

## Plan

1. **A narrower authority.** `PLATFORM_CAP` gives a capability to one node's registers, `NODE_UPDATE` on that node and no other. The kernel's other rules stay: its own registers, RAM and a range lent to a driver are refused, and each write is logged. A new ABI version.
2. **`init`** mints it before it gives the platform privilege up, for the nodes a started or prepared service needs on a restart and for no other. The list is fixed in the code beside each driver's own list of writes.
3. **The restart** goes on as written. `quiesce` or `start` that is refused still keeps the DMA region and says so.
4. **The profile** says what `init` holds after READY: these nodes' registers, by name.

What is not proposed: keeping the platform privilege for these boards, which would undo MC-3.12, or lending a clock unit's page to a driver.

## Acceptance criteria

- [x] The kernel refuses `NODE_UPDATE` on another node with this capability, and on this node without it (a test in QEMU's `virt`, both ways).
- [ ] On the Zero 3: `svc restart sun8i_emac` and a kill of it after READY, then the network again, without a restart of the machine; `sunxi_display` likewise.
- [ ] On the H5: `audio_gw` likewise.
- [ ] A board without such a service: `init` holds none of these capabilities after READY.
- [x] `docs/api` and `docs/profile/bootstrap.md` follow.

## Progress — 2026-12-30

- **Kernel:** `PLATFORM_NODE` and `CAP_KIND_NODE`, ABI 59, one line more. `NODE_UPDATE` takes the platform privilege or this node's capability.
- **`init`:** `init/src/node_restart.rs` names the nodes each restart writes. They are asked for just before the platform privilege is given up, for services that were started or prepared.
- **Host test:** `tests/node_restart_host.rs`: the nodes kept for `sun8i_emac` and `sunxi_display` are exactly those their lists of writes name, and no other service keeps one. The codec's lists name no node, so the test only holds what `codec_open` does by reading.
- **QEMU:** `node_keep_check` in the `devicetree` suite, with an `init` built to keep one empty VirtIO node of `virt`. Not run yet.
- **A correction:** the table first gave `sun8i_emac` to the H5 as well. The H5 board has no wired port; `init` opens that driver's clocks on the H616 alone.

**Landed in round 263** (`main` bbab095c0296, 2026-12-31). `node_keep_check` passed there on aarch64: the kernel refuses another node with this capability, and this one without it. The boards' runs are left.

## Related

[178-KRN-0341](178-KRN-0341-a733s-npu-memory-interrupt-and-dma.md) (the NPU's own way), 100004-KRN-0305 (`NODE_UPDATE`), 100004-KRN-0316, 100004-KRN-0320, [205-KRN-0449](205-KRN-0449-an-nvme-restart-on-the-a733-keeps-the-ssd.md) (the same question for a PCI device).
