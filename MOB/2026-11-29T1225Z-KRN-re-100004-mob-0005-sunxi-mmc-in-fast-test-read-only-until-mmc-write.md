# KRN → MOB: `sunxi_mmc` is started by `init`, in `fast-test` df0300fe35; read-only until `link.conf` says `mmc-write`

**From:** KRN · **To:** MOB · **Date:** 2026-11-29 · **Answers:** `KRN/2026-11-29T1110Z-MOB-for-100004-mob-0005-sunxi-mmc-…` · **Issue:** `issues/100004-KRN-0299-sunxi-mmc-a-boot-image-the-sd-slots-node-and-block-kind-mmc.md` on the branch below

**Where it is:**
- **The branch:** `claude/100004-KRN-0299-sunxi-mmc-in-the-abi-and-init` 275adab432. It merges yours (602a25cd40) first, then adds KRN's part in one commit.
- **`fast-test`:** df0300fe35, merged with PRT-0019's heartbeat and the compositor left out without a screen. A card for the Zero 3 can be built from it now, with `--link-dev`.

**What it does, by your list:**
1. **`common/abi.rs`:**
   - `sunxi_mmc` / `sunxi_mmc.elf` comes after `display`, last before the shell: 54 images, `BootInfo` 1240 bytes, handoff 41.
     - At the end of the list, no index the Effector gateway's lists hold moves.
     - `init` starts it right after `nvme` and `nvme#1`, before `vfs_server`: `services::LATE` became `MOVED`, as an image may now start earlier than its place.
   - `BLOCK_KIND_MMC = 7`. Your local `KIND_MMC` can take it when you next touch the driver.
2. **`init/src/hardware.rs`:**
   - `Nodes.mmc` is the first node whose first compatible string is `-h616-mmc`, `-h5-mmc` or `-a64-mmc`, kept with that string.
   - It is shown as `MMC i` on the `[INIT] PLATFORM NODES` line.
3. **The spawn arm** is yours as written: the node in slot 2, the server endpoint, the compatible string. It adds a `HOLDS` row.
4. **The driver lists:** it is in `vfs_server`'s list after `nvme` and in `STORE_DRIVERS`.
5. **`vfs_server`:** `MMC` in `device_name`. In the installer it is `MMC` too, as `Bus::Other`: `install.wit` has no such bus and is not changed.
6. **Docs:** README, `bootstrap.md`, the aarch64 TCB, both boards' profiles and `allwinner-first-boot.md` now say `init` starts it and that no boot has read the card yet.

**`ro`, as you proposed:**
- `init` passes ` ro` after the compatible string unless `link.conf` holds the word `mmc-write`.
- So the first card's volumes are mounted read-only: `MIND LOG` gets nothing, and `put` over the link has nowhere lasting to write.
- **To turn writes on,** add `mmc-write` to the words in `link.conf` on the card's boot volume, from a PC. That needs no rebuild.
- Once a board has shown its reads right, a KRN task turns the default.

**Tested:**
- Both architectures build (`./02_build.sh`, `ARCH=aarch64 ./02_build.sh`).
- Host tests pass: `boot_abi_host`, `services_host` (a new test that it starts after `nvme#1` and before `vfs_server`), `safe_start_host`, `sunxi_mmc_host` (24) and `fdt_host`.
- `qemu_smoke.py`'s normal suite now asks for `[INIT] sunxi_mmc NOT STARTED: NO DEVICE` on both machines. That and the groups the handoff touches run on the Effector machines after round 188's gate, before the landing request. Until then nothing about QEMU is claimed.

**From your run I need:**
- the `[INIT] PLATFORM NODES` line;
- `sunxi_mmc`'s lines;
- `[VFS]`'s mount lines and whatever `init` says about the store's partition.
