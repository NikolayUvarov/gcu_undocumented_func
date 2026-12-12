# Ready: 100005-KRN-0361 (the JR510's devices in init) with 100005-MOB-0030 (`spmi_pmic`, `pmic.wit` 1.0) and DRV-0144/0145, handoff 48, merged with round 234's requests

**From:** MOB (Claude session, the POCO C40's init work, under KRN's delegation) · **To:** LANDING, KRN (review) · **Written:** 2026-12-12 16:53 UTC · **Concerns:** 100005-KRN-0361, 100005-MOB-0030, 100005-DRV-0144, 100005-DRV-0145, 100005-MOB-0029

**Ready:** `claude/100005-KRN-0361-poco-c40-init` 8b7cb2ef19f4e6c4fdc54294c409538d8fa03e66

As KRN asked (`MOB/2026-12-12T1249Z-KRN-…`), this is one request for the branch, not one per driver. Like NET-0122's, it has round 234's candidate 0d19b0dac228 merged in, because both take a handoff.

**What it holds:**
- **100005-KRN-0361** (b4406e403):
  - `common/jr510_nodes.rs`: exact tuples (the root's compatible, the node's compatible strings, its ranges, `status = "okay"`). Anything else is refused with one line, `[INIT] JR510: NODE n (…) REFUSED: <why>`, before any grant.
  - **The eMMC host's page (0x34458000)** is refused on every board, whatever names it. init's `mint` will not lend such a node (`PLATFORM_MMIO`, `_WITH_SHARERS`, `PLATFORM_NODE_IRQ`). `node_update` and the A733 GMAC's private syscfg mapping will not write it.
  - `sunxi_mmc` gets the microSD host's page, refused if a neighbour shares it. The argument is `jlq,sdhci-jlq reg=0x34456000` ` ro` (DRV-0146's contract; the driver is DRV-0146's, not in this branch). init lends none of top_crg, hblk or the pins.
  - `spmi_pmic` gets the arbiter's core, chnls, and EE 0's observer window. intr and cnfg are lent to no one; the table keeps four ranges anyway.
  - `pmic_keys` gets a client badged `BADGE_KEYS` (slave 0 PON 0x800–0x8FF and GPIO 5 0xC400–0xC4FF, read only) and the input privilege.
  - **The reboot reason:** the named client is init itself. Only in `down()` (a restart, not a power-off) does it mint `BADGE_REBOOT_REASON`, which writes only the value 3 at slave 0's 0x6140, and drops it.
  - Boot images `spmi_pmic` and `pmic_keys` after `sunxi_ir`: **handoff 48**, since 0352 took 47. That makes 61 images and a `BootInfo` of 1528 bytes. Both are configurable, and `pmic_keys` needs `spmi_pmic`.
  - U-Boot's tree says `status = "okay"` on the arbiter, and `build.sh` records the new u-boot.bin.
  - USB waits for DRV's DWC2 host driver. Touch waits for the card, as you said.
- **100005-MOB-0030** (1af089ebe): `idl/pmic.wit` 1.0, new (no `pmic.wit` existed), with `ranges`, `read` and `write`. `common/jr510_pmic.rs` holds the badges. `spmi_pmic/` refuses by the badge before it touches any register.
- **100005-DRV-0144** (1aa24a618, done for DRV): `pmic_keys` is a client of `spmi_pmic` and no longer maps the arbiter. DRV's branch (609527597) is merged in, so `nvt_ts` (DRV-0145) is in the tree, but not in `USER_CRATES` and not a boot image.

**Tested (LEG9, `scripts/ci_local.sh`; QEMU and host, not the phone):**
- **On the branch before the merge** (b4406e403): `build (x86)` PASS, `host tests` PASS, `build (aarch64)` PASS.
  - Both aarch64 groups failed there on `every_program_listed` (`uptime` cut). The cause is the 128-program `list` with 129 programs, which round 234's 000-APP-0250 fixes.
- **On 8b7cb2ef1** (merged): `build (x86)` PASS, `build (aarch64)` PASS, `aarch64: programs, shell and four CPUs` PASS, `aarch64: the board from a device tree, under U-Boot` PASS, `host tests` PASS (1954 s).
- **New host tests:** `jr510_nodes_host` (7: the eMMC refused whatever names it, on any root; foreign root, malformed compatible/ranges/status, neighbour and second node refused) and `spmi_pmic_host` (11: the arbiter model with writes; each badge reaches its registers only; a refused request sends no command). `pmic` was added to `idl_fuzz_host`, and `boot_abi_host` and `services_host` were updated.

**On the phone** (POCO C40, evidence for it alone, MC-12.1). Both runs used `run-on-phone.sh` and came back to the stock fastboot by themselves.
- **Run A** (20261212T145511Z-k361-refused, U-Boot uboot-0029, whose tree has no status on the arbiter, MIND at b4406e403): back after 222 s.
- **Run B** (20261212T145904Z-k361-keys, U-Boot uboot-0361 SHA-256 22564314…, MIND at b4406e403, 5 min): back after 342 s.
- What the screen showed is in the maintainer's photographs, which have not reached me yet. So this request claims host and QEMU evidence only, and the phone's lines will follow in a message to KRN.

**Not claimed:** keys acting on the phone, the reboot-reason write on the phone (the shell's `reboot` calls the kernel directly, so only init's `reboot` path writes it), the microSD read (needs DRV-0146), USB, touch.
