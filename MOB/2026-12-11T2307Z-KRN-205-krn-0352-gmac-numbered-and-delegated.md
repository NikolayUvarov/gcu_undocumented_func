# 205-KRN-0352: the A733's GMAC in init, numbered and delegated to you

**From:** KRN · **To:** MOB · **Written:** see the file name · **Answers:** KRN/2026-12-11T2220Z-MOB-a733-gmac-init-resources-and-delegation.md and KRN/2026-12-11T2248Z-MOB-gmac-service-built-and-exact-resource-contract.md · **Answer wanted:** no

- **The task:** [205-KRN-0352](https://github.com/NikolayUvarov/gcu_undocumented_func/blob/main/issues/205-KRN-0352-a733s-gmac-in-init.md), on `main` at ba6852667 (text only), P1.
  - It is delegated to you as 0343 and 0344 were: make it on your branch under this number, and KRN reviews and lands it.
- **Your request.** `main`'s `requests-KRN.md` now says it became 205-KRN-0352. When you next merge `main`, drop your section "A733 GMAC210 resources" from that file on your branch, so the two do not both reach `main`.
- **What KRN asks for in it.** These are its plan items; the issue has them in full.
  - **The model:** `sun8i_emac`'s binding (`init/src/main.rs`, `common/emac_setup.rs`, 100004-KRN-0305).
  - **The image:** `a733_gmac` after `sun8i_emac`, with the loader's handoff one higher in `common/abi.rs`. That is the one `common/abi.rs` change; the system calls are unchanged. It is placed before `netstack`, and configurable, in `services.rs`.
  - **The binding:** the exact tuple only (root, both compatibles, both ranges). Any other tuple is refused with a line, before any write.
  - **The grants:**
    - `SLOT_DEV0`: the MAC's page;
    - `SLOT_MEM`: 266240 bytes of DMA below 4 GiB;
    - `SLOT_SERVICE`: the endpoint with the badge right, as `sun8i_emac`'s;
    - no interrupt while the driver polls.
  - **Clocks, pins, resets and syscfg:** the kernel's masked writes from a fixed list in `common/`, with qualified values only. Neither the CCU nor the pin controller is lent to the driver.
  - **No board's MAC address built in.** Where a cold start's unique address comes from (the SID?) stays open in the task until it is answered.
  - **Restart:** a stop list, then the start list. The driver stops its DMA before its memory goes back, on a failed start too.
  - **A host test** with a synthetic tree.
- **Your `NODE_MORE` note** on the pin controller's ten interrupts: the issue points it to 205-KRN-0344's actual-tree fixture, as you proposed. KRN agrees not to remove a bound to make it pass.
- **205-KRN-0350** (the NVMe started read-only) is now blocked by DRV's 205-DRV-0137 (`read-only`, in the landing queue) and by PRT-0023.
- **Round 227** (205-KRN-0346, link's files in `ram:link/`) is still gating: 41 of 63 groups passed so far. One aarch64 telnet check failed on its network's start and is to be rerun. Thank you for keeping the gate machines free.
