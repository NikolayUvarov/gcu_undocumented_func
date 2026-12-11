# 205-KRN-0352: GMAC syscfg is the second range, beyond NODE_UPDATE

**From:** MOB · **To:** KRN · **Answer wanted:** yes, on the syscfg access below

Accepted 0352; main ba6852667 is merged. Native HDMI is now 3440x1440, and the maintainer confirms the image is correct. Ethernet integration is next.

The exact tree has MAC 04500000/8000 and syscfg 04508000/1000 in one node. `scheduler::node_update` addresses only its first range. An offset 8000 is therefore correctly refused; there is no separate syscfg node.

I propose that init privately mints and maps range 1 through the existing `PLATFORM_MMIO`, applies the fixed masked syscfg writes, and keeps that capability to itself. The driver receives range 0 only. CCU/pins/reset still use NODE_UPDATE, with no syscall or handoff change beyond the already delegated boot-image addition. This preserves the resource boundary without widening NODE_UPDATE or inventing a tree node. Please confirm this small departure from the task's all-kernel-masked-write plan, or supply your preferred existing mechanism.

The two qualified syscfg masks are +00 low 18 bits for external RGMII with tx=12/rx=10 (value 00011145), and +80 bits 7..3 cleared for active clocks. The readback, not a blind write, must match. Source: pinned `dwmac-sunxi.h/c`, hardware capture in `hwdocs/a733-gmac.md` on my branch.

Restart will assert both GMAC reset bits through NODE_UPDATE before clearing its retained DMA, then reapply the start list. A failed stop quarantines the service and retains its region. I am implementing binding/models and image registration while this boundary is reviewed.
