# 178-DRV-0128 — The Ryzen's integrated GPU runs a compute kernel (178 step 3, the AMD GPU first)

**Type:** driver · **Owner:** `DRV` · **Priority:** P1 · **Status:** open (2026-12-09: phase 1 in `main` since round 201, its criteria met; phase 2 not started) · **Blocked by:** phase 2: `KRN`'s grants (below, "What KRN is asked for"; asked on 2026-12-02, no answer yet) and the Ryzen back on MIND Core (it has run Linux since 2026-12-03); programs: 178 step 2 (`accel.wit`, `KRN`'s) · **Main task:** [178](178-models-on-every-accelerator.md) step 3; [174](174-full-use-of-pc-hardware.md) step 7a · **Roadmap:** tracks A and H · **Constitution:** MC-1.5, MC-2.3, MC-3.3, MC-5.1, MC-6.1, MC-6.3, MC-12.1, MC-12.2, MC-12.3

## Problem

The maintainer wants inference faster, and the Ryzen 9 5900HX (Cezanne) is with us only for a while, so work that needs its hardware goes first. `mind::nn` runs on one CPU with AVX2. MIND Core has no GPU compute, and `idl/accel.wit` (178 step 2) does not exist yet. The Ryzen's integrated GPU is the device `display` already drives for its screens: `1002:1638`, GC 9.3.0, which LLVM calls gfx90c. AMD's product data gives it 8 compute units at up to 2.1 GHz, about 2 TFLOPS of f32; this has not been read on the board yet.

This task makes it run one compute kernel. Phase 1, this branch, covers the device facts, the microcode, the design and everything that can be checked without the board. Phase 2 runs a kernel on the Ryzen. Phase 3 is the service behind `accel.wit`.

## The device (read on 2026-12-02)

**Sources.**
- MIND Core's hardware report `log:hw0140.txt` from the Ryzen, collected through Effector `collect_file`. It is the boot of 2026-12-02, ABI 43, build `claude/700-BLT-0015-hid-back-in-seconds` 36ecc697658e. Its GPU section is the same as `hw0099` of 2026-11-22.
- `display`'s ring log of the same boot.
- [hwdocs/cezanne-display.md](../hwdocs/cezanne-display.md): Linux's IP discovery and dmesg on this machine, 2026-11-21.
- Linux v7.0's `drivers/gpu/drm/amd/` (MIT). Read for facts only; no code was copied. Files and the first 16 hex digits of their SHA-256:
  - `include/`: `renoir_ip_offset.h` 0be1f00100bfbb0e (the same bytes as the display survey's), `v9_structs.h` 18f8e59e4cab35d5, `vega10_enum.h` cb4d03b3ee3fa28a;
  - `include/asic_reg/`: `gc/gc_9_0_offset.h` 5ba77de30c7c0d74, `gc/gc_9_0_sh_mask.h` e8e56c241d1c5a74, `gc/gc_9_0_default.h` b6082aa57dd839f1, `nbio/nbio_7_0_offset.h` 18264c4027683062, `hdp/hdp_4_0_offset.h` 5c806e71b11610d0, `mp/mp_12_0_0_offset.h` c93e5b19fc0ad9a8, `smuio/smuio_12_0_0_offset.h` 229f481bcb7c80f2, `smuio/smuio_12_0_0_sh_mask.h` 67c6dde1468518d8;
  - `amdgpu/`: `soc15d.h` f39adef602b90ac3, `gfx_v9_0.c` 03469cb4b20f3670, `gfxhub_v1_0.c` b0dccc3ab88e813d, `gmc_v9_0.c` de41517fecd7e9ad (also the display survey's), `amdgpu_vm.h` 1a4e4e011b7a1773, `amdgpu_ucode.h` 222b508dfd40897e, `amdgpu_ucode.c` 7c7e24d8f8887d80, `psp_gfx_if.h` 81281cf2d6f9fa84, `psp_v12_0.c` 9a9576109ee7b6b5, `amdgpu_psp.c` 918b024b2287aa24, `amdgpu_psp.h` 72e23fad984386cd, `nbio_v7_0.c` e53aab4123ce736c, `amdgpu_amdkfd_gfx_v9.c` 6e7c858c35e068a0, `amdgpu_rlc.c` 181a15cb184290a5, `amdgpu_device.c` c8654a377ba91d09;
  - `pm/swsmu/`: `smu12/smu_v12_0.c` c14f069f59053649, `smu12/renoir_ppt.c` 3bf0a5b919a1af44, `inc/pmfw_if/smu_v12_0_ppsmc.h` 0921b5d684cc8cd1.
- LLVM's "User Guide for AMDGPU Backend" (the code object's format) and the MessagePack specification.

**The function and its memory.**

| | |
|---|---|
| Function | 05:00.0 `1002:1638` rev C4, subsystem `1002:0123`, command 0x0006 (memory and bus master on, as the firmware leaves it) |
| BAR 0 | 64-bit, prefetchable, 256 MiB at 0xD0000000: the first half of the carve-out. The GOP's screen is at its start; `display` has [0x1000000, 0x3800000) for the second and third screens |
| BAR 2 | 64-bit, prefetchable, 2 MiB at 0xE0000000: the doorbells |
| BAR 4 | I/O, 256 bytes at 0xD000 |
| BAR 5 | 32-bit, 512 KiB at 0xFCB00000: the registers. The MSI-X table (4 entries) and PBA are at +0x42000 and +0x43000 |
| Interrupts | MSI, 4 vectors, 64-bit; MSI-X, 4 entries |
| The carve-out | 512 MiB of RAM at physical 0x8_1000_0000. The UEFI map has it reserved (0x80E300000 to 0x82FFFFFFF), so MIND's frame pool never holds it. The GPU sees it at 0xF4_0000_0000 to 0xF4_1FFF_FFFF: `DCN_VM_FB_LOCATION` and `DCN_VM_FB_OFFSET` as `display` read them; Linux's "VRAM: 512M 0x000000F400000000". BAR 0 offset X is GPU address 0xF4_0000_0000 + X: `display`'s second screen in BAR 0 is scanned out from there |
| IP blocks | GC (GFX) 9.3.0, MP0 (PSP) 12.0.1 and MP1 (SMU) 12.0.1, NBIO 7.0, MMHUB 1.5.0, DCN 2.1 (Linux's IP discovery; hwdocs/cezanne-display.md) |
| LLVM's name | gfx90c (`EF_AMDGPU_MACH_AMDGCN_GFX90C` = 0x32); XNACK yes, SRAMECC no |
| GC | 2 MECs, 4 pipes each, 8 queues a pipe (`gfx_v9_0.c`: `num_mec = 2` for 9.3.0); wave64 |
| Firmware's name | `green_sardine`: `amdgpu_device.c` marks Renoir only for devices 0x1636 and 0x164C, every other Renoir-family device is `AMD_APU_IS_GREEN_SARDINE`, and `amdgpu_ucode.c` names GC 9.3.0's files after it |
| IOMMU | AMD-Vi is there (IVRS, IVinfo 0x203041; 00:00.2 `1022:1631`), but MIND Core does not drive it (174 step 5 has Intel VT-d in progress) |

**BAR 5's blocks, page by page.** `renoir_ip_offset.h` gives the segment bases. A register's byte is (segment base + offset) x 4.

| Bytes of BAR 5 | Block | Who needs it |
|---|---|---|
| [0x0, 0x1000) | DCN segments 0 and 1 (0x48, 0x300), NBIF segments 0 and 1 (`PCIE_INDEX2`/`DATA2` at 0x38/0x3C, the indirect path to every SMN register) | `display` |
| [0x3000, 0x4000) | ATHUB, NBIF segment 2 (`GPU_HDP_FLUSH_REQ`/`DONE` 0x3898/0x389C, `RCC_DOORBELL_APER_EN` 0x3780, `HDP_MEM_COHERENCY_FLUSH_CNTL` 0x385C), HDP (`HDP_READ_CACHE_INVALIDATE` 0x3FC4) | compute |
| [0x4000, 0x8000) | OSSSYS (the IH ring), SDMA0 | nobody yet; IH in phase 3 |
| [0x8000, 0xD000) | GC segment 0: GRBM, CP, the HQDs (`CP_MQD_BASE_ADDR` 0xC914 … `CP_HQD_PQ_WPTR_HI` 0xC9F0), the GC hub (VM_CONTEXT*, MC_VM_*, 0xA100–0xA61C), the SH registers (COMPUTE_* 0xB800–0xB93C). Its last register is at 0xCE80 | compute |
| [0xD000, 0x1B000) | DCN segment 2 | `display` |
| [0x28000, 0x3F000) | GC segment 1: `SCRATCH_REG0` 0x30100, `GRBM_GFX_INDEX` 0x30800, RLC (0x3B000…), the microcode ports (0x3E0xx). Its last register is at 0x3ED44; nothing else until IOHC at 0x40000 | compute |
| [0x58000, 0x59000) | MP0 and MP1: the PSP's mailbox (MP0 `C2PMSG_33`–`_81`, 0x58184–0x58244), the SMU's driver mailbox (MP1 `C2PMSG_66`/`_82`/`_90`, 0x58A08/0x58A48/0x58A68), and `display`'s clock mailbox (MP1 `C2PMSG_67`/`_83`/`_91`, Display Core's own channel) | both |
| [0x5A000, 0x5B000) | SMUIO: `SMUIO_GFX_MISC_CNTL` 0x5A320, whose `PWR_GFXOFF_STATUS` is 2 when GFX is on | compute |

The DCN and GC registers share no page. This was computed from the two register headers, and `tests/gfx9_compute_host.rs` checks it for every register `display` names.

**What runs before any driver.** A GOP boot runs no GC driver. GC's reset values (`gc_9_0_default.h`) give `CP_MEC_CNTL` = 0x50000000, both MECs halted. This has not been read on the board yet. GC's registers are read only when SMUIO says GFX is on. On 2026-11-21 a register read of this device under Linux hung the machine, probably on a gated block (hwdocs/cezanne-display.md).

## The microcode, and how it loads on this APU

**The files.** They come from linux-firmware `599764611a8ac213c6aa6dad17c941c2f46b53cb` (the commit of the Realtek files). [`scripts/firmware/green_sardine.py`](../scripts/firmware/green_sardine.py) fetches them into `proprietary/firmware/amdgpu/`, and `scripts/proprietary.sh fetch` calls it. Their terms are in [THIRD_PARTY.md](../THIRD_PARTY.md). Only their headers were read here.

| File | Bytes | SHA-256 (16) | Header | Microcode |
|---|---|---|---|---|
| `green_sardine_ce.bin` | 36 608 | 1ec7ad3699430e8c | gfx v1.0, IP 9.3 | v0x50, feature 54, 36 352 bytes |
| `green_sardine_pfp.bin` | 85 760 | a8233f8f31e26aaa | gfx v1.0 | v0xC4, 85 504 bytes |
| `green_sardine_me.bin` | 69 376 | ff12d18e5075c921 | gfx v1.0 | v0xA7, 69 120 bytes |
| `green_sardine_mec.bin` | 268 224 | 9945c15465f0eab9 | gfx v1.0 | v0x1E1, feature 54, 267 968 bytes; jump table 224 dwords at dword 66 768, its last 896 bytes |
| `green_sardine_rlc.bin` | 39 928 | 66f4397c2e9d19af | rlc v2.1 | v0x3C, 16 896 bytes; save-restore lists CNTL 592 bytes at 26 832, GPM 2 560 at 27 424, SRM 9 944 at 29 984 |
| `LICENSE.amdgpu` | 2 938 | 572872598565dc35 | | |

`green_sardine_mec2.bin` is the same bytes as the MEC's, and GC 9.3 does not load it (`gfx_v9_0_load_mec2_fw_bin_support`). `green_sardine_{asd,ta}.bin` (the PSP's ASD and trusted applications, 205 312 and 37 632 bytes) are not needed to load GC's microcode and are not fetched. `gfx9_compute::firmware` read the real files' headers on 2026-12-02, ad hoc and outside the tests, with the sizes in the table.

**How Linux loads them on this APU.**
- **The default is the PSP.** `amdgpu_fw_load_type` is -1, so `amdgpu_ucode_get_load_type` gives `AMDGPU_FW_LOAD_PSP`. On this machine Linux logged "Loading DMUB firmware via PSP".
- **The PSP's secure OS runs already.** It comes from the platform firmware, and its sign of life is MP0 `C2PMSG_81`. `psp_v12_0_bootloader_load_sysdrv/_sos` return at once when it is nonzero.
- **The driver's steps** (`psp_hw_start`, `psp_load_non_psp_fw`):
  1. Create the kernel-mode ring: 4 KiB; its address in `C2PMSG_69`/`_70`, its size in `_71`, then `2 << 16` in `_64`. The driver waits for bit 31 with status 0.
  2. Set up the 4 MiB TMR: SETUP_TMR, 1 MiB aligned.
  3. Copy each part into a 1 MiB staging buffer and send LOAD_IP_FW for it. The parts go in `AMDGPU_UCODE_ID` order: CE (type 3), PFP (2), ME (1), MEC without its jump table (4), the jump table (5), the RLC's lists CNTL (22), GPM (20) and SRM (21), then the RLC (8).
  4. Each command is a 1 KiB buffer whose answer is at byte 864. A 64-byte frame on the ring points to it, and `C2PMSG_67` moves the ring's write pointer.
- **After the microcode.** Linux loads the ASD, then runs the RLC: `gfx_v9_0_rlc_resume` does its power-gating init and `RLC_CNTL.RLC_ENABLE_F32`, and the RLC's own code is not written by the driver on the PSP path. The MECs then start (`CP_MEC_CNTL` = 0).

**Unknown, for phase 2 to read first.**
- **Direct loading.** A direct path exists: `amdgpu_fw_load_type=0`, which writes `RLC_GPM_UCODE_ADDR/DATA` and `CP_MEC_ME1_UCODE_ADDR/DATA` itself. Whether this platform's PSP lets the host load microcode that way is not known.
- **What the GOP left.** The GOP's driver may have left the PSP a ring or a TMR, for example for the display's DMCUB. Then a new SETUP_TMR could be refused, and the ring should be destroyed first (`GFX_CTRL_CMD_ID_DESTROY_RINGS`), as Linux does on resume.
- **GFXOFF.** Whether the SMU has GFX off at boot is not known (SMUIO's status).
- **Linux's loaded versions.** Linux's `amdgpu_firmware_info` for this machine was read on 2026-11-21, but the copy was lost with `/tmp`. It is to be read again, read-only, in a Linux session.

## The design: the smallest path to one dispatch (phase 2)

**One service, or two.** Two: `display` and a new `gfx9_compute`, with disjoint register windows except the MP page. The reasons:
- **The blocks are apart.** DCN and GC share no 4 KiB page (the table above; checked by the host case).
- **Failures stay contained (MC-6.1).** The compute service runs programs' kernels, and a queue that hangs or faults is restarted. The screens must not go with it. Under Linux, where one driver does both, a GPU reset reinitializes the display too.
- **Least authority (MC-3.3).** `display` needs no GC register and loses them; compute gets no DCN register.
- **The shared MP page carries no shared protocol.** `display` uses only its own SMU channel (MP1 `C2PMSG_67`/`_83`/`_91`, which Linux's Display Core uses). Compute uses the driver channel (`_66`/`_82`/`_90`, Linux's swsmu) and MP0's PSP registers. `gfx9_compute::regs::Reg` refuses `display`'s three registers.
- **The page adds no authority.** Without the IOMMU, both drivers are in the memory TCB anyway (MC-1.5).
- **The cost.** KRN grants five windows of BAR 5, and the shared PCI function cannot be reset by either service alone.

**Memory.** Everything lives in the carve-out, so phase 2 needs no DMA region from the kernel's 16 MiB arena and no system-RAM address goes to the GPU.
- Compute's window of BAR 0 is [0x3800000, 0x10000000), the 200 MiB past the three screens. The CPU writes there through BAR 0, then flushes the HDP by writing 0 to NBIF's `HDP_MEM_COHERENCY_FLUSH_CNTL`. The GPU reads at 0xF4_0000_0000 + offset.
- The TMR goes past BAR 0, at carve-out offset 0x1000_0000 (GPU 0xF4_1000_0000). The CPU never maps it, so the PSP's protection of it cannot fault a CPU access.
- Planned layout from 0x3800000:
  - 0x0000: the PSP's ring;
  - 0x1000: its command buffer;
  - 0x2000: its fence;
  - 0x100000: the 1 MiB staging buffer;
  - 0x200000: the MQD (4 KiB, its CU-mask word after it);
  - 0x201000: the EOP buffer (4 KiB);
  - 0x202000: the read-pointer report, the write-pointer poll word and the dispatch fence;
  - 0x210000: the 64 KiB ring;
  - 0x400000: the code object's image;
  - 0x410000: the kernel arguments;
  - 0x1000000 on: buffers.
- Before the first write, `display`'s DMCUB inbox addresses (its batch 8) are read, to keep clear of any carve-out memory the firmware uses.

**The steps.**
1. **Read only.**
   - SMUIO `PWR_GFXOFF_STATUS` first. GC is read only when it is 2 (on). Otherwise send `DisableGfxOff` (0x8) or `PowerUpGfx` (0x6) on the driver mailbox and wait for 2, as `smu_v12_0_gfx_off_control` does.
   - Then `GRBM_STATUS`, `CP_STAT`, `CP_MEC_CNTL`, `RLC_CNTL`, `RLC_STAT`.
   - The GC hub: `MC_VM_FB_LOCATION_BASE/TOP`, `MC_VM_FB_OFFSET`, `MC_VM_SYSTEM_APERTURE_LOW/HIGH`, `MC_VM_AGP_*`, `VM_L2_CNTL`, `VM_CONTEXT0_CNTL`.
   - The PSP: `C2PMSG_81`, `_64`, `_35`.
   - Each value is logged before the next read.
2. **PSP.**
   - If a ring stands, destroy it. Then create the ring.
   - SETUP_TMR, then LOAD_IP_FW for the nine parts in the order above. Each answer is logged.
   - A refusal stops here: the MECs stay halted, and the log says which part failed and the PSP's status.
3. **GC.**
   - Write the golden registers for 9.3 (`golden_settings_gc_9_1_rn`, twelve masked writes, among them `GB_ADDR_CONFIG` 0x24000042).
   - Set `SH_MEM_CONFIG` (unaligned mode) and `SH_MEM_BASES` = 0 for VMID 0.
   - Run the RLC's power-gating init and start (`gfx_v9_0_rlc_resume` on the PSP path), then run the MECs (`CP_MEC_CNTL` = 0).
4. **The address space.** The first dispatch runs in VMID 0 at carve-out MC addresses inside the system aperture, which needs no page table. This holds if step 1 finds the GC hub's FB location and system aperture covering 0xF4_0000_0000 to 0xF4_1FFF_FFFF, as the firmware set them for MMHUB. If not, they are set as `gfxhub_v1_0_init_system_aperture_regs` does, and VMID 0 gets its flat GART (`vm::Gart`).
5. **The queue.** MEC 1, pipe 0, queue 0 is loaded directly, the way `amdgpu` loads its own kernel queue (`queue::load`).
   - The ring is filled before the queue is activated, and its write pointer goes into the HQD with the rest. The CP is expected to run the dispatch then, with no doorbell. This is a plan: the board shows whether an HQD activated with work runs it. If it does not, the doorbell is phase 2's fallback (BAR 2's first page, `RCC_DOORBELL_APER_EN`, `CP_MEC_DOORBELL_RANGE_*`).
   - Gfx9's compute rings take a write pointer only by doorbell (`gfx_v9_0_ring_set_wptr_compute`), so the next dispatches need BAR 2 (phase 3), or a deactivate-and-reload of the queue.
6. **The dispatch** (`dispatch::program`):
   1. the CP's HDP flush;
   2. ACQUIRE_MEM;
   3. the SH registers: the code's address, RSRC1/2, every CU, the workgroup shape, the user SGPRs (four zero for the private segment, then the arguments' address);
   4. DISPATCH_DIRECT;
   5. CS_PARTIAL_FLUSH;
   6. RELEASE_MEM, which writes the fence at the end of the pipe.

   The CPU polls the fence through BAR 0, with a deadline. Past the deadline it dequeues the queue, halts the MECs and logs both pointers.
7. **Compare.**
   - `vadd` on 1000 f32 and `matmul` 48x32 by 32x64 run against the CPU's result of the same order of operations, bit for bit.
   - The kernels keep FP32 denormals and IEEE mode, and use separate `v_mul_f32` and `v_add_f32` with no fused multiply-add. This was seen in rustc's assembly for gfx90c.

**The kernels.** LEG9 has no clang, and none was installed. The pinned nightly's own `amdgcn-amd-amdhsa` target builds them: LLVM's AMDGPU backend, `core` built from `rust-src`, linked by `rust-lld`. The kernels are written in Rust as `extern "gpu-kernel"` functions using `core::arch::amdgpu`. [`scripts/gpu_kernels.sh`](../scripts/gpu_kernels.sh) builds [`gfx9_compute/kernels`](../gfx9_compute/kernels/src/lib.rs) into a gfx90c code object with these properties:
- ELF ABI version 4, metadata version 1.2, XNACK "any";
- each kernel has six user SGPRs: the private segment buffer and the arguments' pointer;
- no scratch, no LDS, no hidden arguments;
- `vadd`'s workgroups are 64 threads, `matmul`'s 8x8.

## What phase 1 made (host-tested)

The no_std crate [`gfx9_compute`](../gfx9_compute/src/lib.rs) has no libmind and no I/O. `scripts/host_tests.sh` builds it for `x86_64-unknown-none`. Its modules:
- `regs`: the windows, the registers as byte offsets that only `Reg::new` makes (inside the windows, off the MSI-X bytes and off `display`'s mailbox), and the fields.
- `pm4`: type-3 packets (SET_SH_REG, SET_UCONFIG_REG, DISPATCH_DIRECT, EVENT_WRITE, ACQUIRE_MEM, RELEASE_MEM, WRITE_DATA, WAIT_REG_MEM as the HDP flush, NOP padding) and a reader.
- `queue`: the v9 MQD (512 dwords) from what the driver reads, and the steps that load an HQD and activate it last.
- `vm`: four-level page tables (PDB2, PDB1, PDB0, PTB; gfx9's PDE and PTE bits), VMID 0's flat GART, the VM_CONTEXT registers and an invalidation request.
- `code_object` and `msgpack`: the ELF loader, which checks gfx90c, ABI V4 to V6, relocations, the kernel descriptor's alignment and entry, and reads the metadata note.
- `dispatch`: the user SGPRs, RSRC2 with LDS, the packets of one dispatch, and kernel arguments laid out from the metadata.
- `firmware`: the microcode headers, the MEC split, the RLC's lists, and the PSP's ring, frames and commands.

The tests:
- `tests/gfx9_compute_host.rs` (22 cases) checks them against models: the GRBM-selected HQDs, the hub's walk, a CP that keeps the SH registers, code objects written byte by byte, and headers with green_sardine's own numbers. It also checks `display`'s whole register map against the windows.
- `tests/gfx9_kernels_host.rs` (3 cases) reads the kernels that `scripts/host_tests.sh` has just built. It fails, rather than skips, when they are missing.
- 18 hand mutations of the code (an MQD index, the order of activation, a PDE bit, an index shift, the user SGPRs' order, a descriptor offset, the RLC lists' offsets, a header count, a segment base, a window) each made a case fail.

## What KRN is asked for

The text for `KRN`. `DRV` changes nothing in `init`, the kernel, `common/` or `idl/`.

1. **A service `gfx9_compute`** (DRV's), started on a machine whose GPU is `1002:1638`, after `display`.
2. **Its grants**, as windows of the device's BARs (`minted.window`). How the slots are laid out is KRN's choice.

   | BAR | Window | What |
   |---|---|---|
   | 5 | [0x3000, 0x4000) | NBIF segment 2 and HDP |
   | 5 | [0x8000, 0xD000) | GC segment 0 |
   | 5 | [0x28000, 0x3F000) | GC segment 1 |
   | 5 | [0x58000, 0x59000) | MP0/MP1: the same page `display` holds; each uses only its own registers |
   | 5 | [0x5A000, 0x5B000) | SMUIO; read-only would do |
   | 0 | [0x3800000, 0x10000000) | the carve-out past the three screens, uncached until 174 step 6 makes it write-combining |
   | 2 | [0x0, 0x1000) | doorbells: phase 2's fallback (step 5), phase 3's way |

   No DMA region in phase 2. The command register stays 0x0006, as `display`'s grant keeps it. No interrupt in phase 2: completion is polled.
3. **`display`'s engine window split** from [0, 0x1B000) to [0, 0x1000) and [0xD000, 0x1B000), its mailbox page as now.
   - Every register `display` names lies in them (`display_and_compute_share_only_the_mp_page` in tests/gfx9_compute_host.rs).
   - `display`'s side of the change (its slots in `main.rs`) is DRV's, made with the grant.
4. **Interrupts later** (phase 3): MSI (4 vectors) or MSI-X (4 entries, table at BAR 5 + 0x42000, which no window reaches) for the IH ring. The IH ring is OSSSYS, page 0x4000, which is in `display`'s window today and leaves it with the split.
5. **The IOMMU (MC-1.5).** AMD-Vi is present but not driven.
   - Without it, `gfx9_compute` and the GPU are in the memory TCB of every guarantee. Through its page tables, its system aperture or its AGP aperture, the GPU reaches all of RAM. `display` already is in that TCB: its DCN reads through MMHUB, and its page 0 holds the PCIe index/data pair.
   - The profile should say so for the Ryzen until 174 step 5 covers AMD-Vi.
   - Programs' kernels get a VMID of their own and page tables that hold only their buffers (phase 3). That isolation is enforced by the driver, which stays in the TCB.
6. **On `gfx9_compute`'s death (MC-6.3).** The function is shared with `display`, so there is no function reset and bus mastering stays on.
   - Proposed: init writes `CP_MEC_CNTL` = 0x50000000 (both MECs halted) through its BAR capability before it restarts the service.
   - Either way, the service halts them first thing at start, then dequeues what it finds active.
7. **Effector:** nothing new. The service logs through `logd` like the others.

## accel.wit, a first draft for KRN (178 step 2)

A shape, not a contract; KRN owns the interface. A graph-level interface (178 step 2's "a graph handed to the service") sits above it in `mind::nn` or a second interface, as KRN decides.

```wit
/// Accelerators (178 step 2): a device's memory objects, its code, queues and fences, within a budget per client
/// (MC-5.1). A client is known by its badge; nothing of one client is visible to another.
package mind:accel@0.1.0;

interface accel {
    /// `unsupported`: the code asks for what the device or this version does not give (named in the log);
    /// `budget`: past the client's memory, queues or time; `fault`: the device faulted on the client's work (its
    /// queue is stopped, other clients' kept); `timeout`: a fence not reached by its deadline; `lost`: the device
    /// was reset or taken away (the client's objects are gone).
    enum error { not-found, unsupported, malformed, too-large, no-memory, budget, busy, fault, timeout, lost, denied }

    enum kind { gpu, npu }
    /// A device: its kind, name, the code it runs (an LLVM processor name such as `gfx90c`), memory for clients,
    /// compute units and wave size.
    record device { kind: kind, name: string<32>, isa: string<16>, memory: u64, units: u32, wave: u32 }
    devices: func() -> list<device, 4>;

    /// A memory object of `bytes` on a device: mapped into the caller (SHARE_RW) and into the caller's address
    /// space on the device at `address` (its own VMID: no other client's object is mapped there).
    record buffer { id: u32, bytes: u64, address: u64 }
    alloc: func(device: u32, bytes: u64) -> result<tuple<buffer, own<memory>>, error>;
    free: func(buffer: u32) -> result<_, error>;

    /// Code: a code object for the device's ISA, checked (processor, no relocations, no features the service does
    /// not give) and loaded; its kernels and what each takes.
    record kernel { name: string<64>, args-bytes: u32, threads-max: u32, lds-bytes: u32 }
    load: func(device: u32, object: borrow<memory>, bytes: u32) -> result<u32, error>;
    kernels: func(code: u32) -> list<kernel, 16>;
    unload: func(code: u32) -> result<_, error>;

    /// A queue of the caller's on a device; work on it runs in order.
    open: func(device: u32) -> result<u32, error>;
    close: func(queue: u32) -> result<_, error>;
    /// A dispatch: a kernel of loaded code, groups and threads in x, y, z, and its arguments' bytes (buffers by
    /// their `address`). Answers the fence value the dispatch's end reaches.
    record dispatch { code: u32, kernel: string<64>, groups: list<u32, 3>, threads: list<u32, 3>, args: list<u8, 256> }
    submit: func(queue: u32, work: dispatch) -> result<u64, error>;
    /// Waits until the queue's fence reaches `value`, or `timeout-ms` passes.
    wait: func(queue: u32, value: u64, timeout-ms: u32) -> result<_, error>;

    /// The caller's budget and what it uses: device memory, queues, and device time per second.
    record budget { memory: u64, queues: u32, busy-ms-per-s: u32 }
    record usage { memory: u64, queues: u32, busy-ms-per-s: u32 }
    usage: func() -> tuple<budget, usage>;
}
```

## Plan

| Phase | What | Where |
|---|---|---|
| 1 | The device known; the microcode fetched as proprietary files; the design; PM4, the MQD and its load, page tables, the code-object loader, a dispatch's packets, the PSP's buffers, host-tested; the kernels built by rustc's AMDGPU target; the KRN request and the `accel.wit` draft | this branch |
| 2 | After KRN's grants: `gfx9_compute` as a service on a bench build. A run on the Ryzen, coordinated by the DRV owner, which releases no other agent's build: read-only first (step 1 above), then the PSP, GC, the queue and `vadd`, then `matmul`, each compared with the CPU. The microcode reaches the Ryzen's `data/firmware/amdgpu/` with `scripts/proprietary.sh link` or `copy`. Before it: a Linux session's read-only `amdgpu_firmware_info` and `lspci -vvv -s 05:00.0` | the board |
| 3 | Doorbells (BAR 2); a VMID and page tables per client; MSI and the IH ring; the service behind `accel.wit`; `mind::nn` placing matrix products on it (178 step 7) | later issues |

## Acceptance criteria

- **Phase 1:**
  - The fetch script, wired into `scripts/proprietary.sh fetch`, and THIRD_PARTY.md record the files and their source; no firmware file is committed.
  - All of `scripts/host_tests.sh` passes, and each phase-1 case fails without its code.
  - `scripts/gpu_kernels.sh` builds the kernels with the pinned toolchain alone.
  - The KRN request and the `accel.wit` draft are written (above).
- **Phase 2** (evidence for the Ryzen as configured then, MC-12.1):
  - `vadd` on 1000 f32 and `matmul` 48x32 by 32x64 give the CPU's results bit for bit, and each fence is seen.
  - Both of `display`'s pictures stay as they were during and after the run.
  - The log names each stage, every value read and every write. A refused stage leaves the MECs halted and says why.
- Not claimed by this task: isolation between programs on the GPU, budgets (MC-5.1), recovery (MC-6.x). Those come with phase 3 and `accel.wit`.

## Related

[178](178-models-on-every-accelerator.md) (step 3), [174](174-full-use-of-pc-hardware.md) (steps 5 to 7a), [177](177-display-output.md) (the display; `display` shares this function), [262](262-model-runtime-on-the-machines-full-hardware.md) (the model runtime), [hwdocs/cezanne-display.md](../hwdocs/cezanne-display.md).

## Progress

- **2026-12-02, phase 1.**
  - The hardware report and the ring log were read from the Ryzen through Effector, read-only.
  - The Linux agent was offline, so `amdgpu_firmware_info` is still to be read.
  - The microcode was fetched and checked: `scripts/firmware/green_sardine.py`.
  - The crate `gfx9_compute` (no_std library) and the kernels crate `gfx9_compute/kernels` were written; `scripts/gpu_kernels.sh` builds the kernels.
  - Host tests: `tests/gfx9_compute_host.rs` (22) and `tests/gfx9_kernels_host.rs` (3), all in `scripts/host_tests.sh`.
  - On LEG9, on this branch: `scripts/ci_local.sh --group "=build (x86)"` passed, and so did all of `scripts/host_tests.sh` (with `MIND_SSHD`). `tests/gate_test.py` now counts 509 host-test calls and sees each one fail the run.
  - Nothing was released to the Ryzen.
- **2026-12-09: phase 1 is in `main` since round 201** (423725cb41be, 2026-12-03; the branch's commit 1611184b8), with the
  gate of that round green.
  - Phase 1's criteria are met in `main`: `scripts/firmware/green_sardine.py` wired into `scripts/proprietary.sh fetch`
    and named in THIRD_PARTY.md, with no firmware file committed; `gfx9_compute` and its kernels built and their host
    tests run by `scripts/host_tests.sh`; the KRN request and the `accel.wit` draft written. They are host cases, not
    proofs (MC-12.2), and nothing of it has run on the GPU.
  - The request went to `KRN` on `internal-dev-messages`:
    `KRN/2026-12-02T1424Z-DRV-for-178-drv-0128-the-ryzens-gpu-compute-grants-and-accel-wit-draft.md`. No answer has come
    yet, and no `KRN` task holds it.
  - **Phase 2 waits for** those grants, and for the Ryzen back on MIND Core: since 2026-12-03 17:17 UTC it runs Linux for
    the maintainer's other project, and its MIND agent is offline. The Linux session's read-only `amdgpu_firmware_info`
    and `lspci -vvv -s 05:00.0` (phase 2's first step) are not read yet: the machine is the maintainer's until he gives
    it back.
