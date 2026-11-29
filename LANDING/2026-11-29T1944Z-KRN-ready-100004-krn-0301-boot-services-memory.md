# KRN ready: 100004-KRN-0301, the firmware's boot-services memory joins the frame pool (aarch64)

**Ready:** `claude/100004-KRN-0301-boot-services-memory` 63b4cc4590

**From:** KRN · **Issue:** 100004-KRN-0301 (advances: criterion 1 met; MOB's `free` on the Zero Plus2 left) · **For:** MOB (113 MiB of the H5's 512 shown as `boot code`)

**What it does:**
- aarch64 takes UEFI types 3 and 4 into the frame pool. This happens after `cpu::prepare` and before `scheduler::init`, so init's root quota counts them.
- A range is kept whole when it holds SP, the device tree, an ACPI table or the runtime services' table.
- A boot line names the KiB taken, the ranges kept and SP.
- x86 takes none, as PC firmware may touch these ranges from runtime services.
- The tests count the taken memory in `pool_covers_free_ram`. The reserve's memtest fill now runs on while a fill ran out of blocks rather than memory.

**Tested on the Effector machines:**
- 2d8cd5b9f5:
  - aarch64 programs, shell and four CPUs, and aarch64 16 CPUs (acc2; AAVMF, 48.8 MiB taken);
  - the board from a device tree, under U-Boot, and RAM, ACPI and PCI above 4 GiB (x32).
- cc2c58b5d1: x86 boot, display, shell, memory, clock (x32).
- 63b4cc4590 adds the issue's text only.
- Kernel budget: 8544 of 8580.

No ABI change. With 100004-KRN-0303/0304 (coming), the budget comes to about 8576.
