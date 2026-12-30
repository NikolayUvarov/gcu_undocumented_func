# Holding back a disk's answers in QEMU

**Source:** 000-DRV-0174, LEG9 (WSL2), QEMU 8.2.2, x86-64, 2026-12-30. Tests, not proofs (MC-12.2), of QEMU's devices only (MC-12.1).

How to make an emulated disk answer later than a driver waits, to see what the driver does with the late answer.

## The method

- The disk's `-drive` has an `id`. Over QMP, `block_set_io_throttle` with that `device` and `bps_rd` set, all other limits 0, holds its reads back. The same command with every limit 0 lets them go.
- **The first read after the limit is set passes at once**; the next one waits. A read of N bytes waits N / `bps_rd` seconds.
- Set the limit while the guest runs, or the firmware's reads are slow too. QEMU's trace of the reads (`trace-event-set-state` over QMP) tells when the guest has started reading: `pci_nvme_read`, `virtio_blk_handle_read`, `ide_bus_exec_cmd`.
- Each sector holds its own number, so a read answered with another sector's data is seen at once.
- IDE's PIO reads one sector at a time (READ SECTORS), so a limit for 4 KiB in 14 s passes a sector every 1.75 s and no deadline is missed. Take the sector as the unit there.

## What QEMU 8.2.2 does when the guest gives up

| Device | The guest resets it with a read held back |
|---|---|
| `nvme`, CC.EN 0 | the read ends at once and the controller stops within 1 ms |
| `virtio-blk-pci`, status 0 | the same; the device starts again at once |
| `ide-hd` on the primary channel, SRST | QEMU's main loop waits until the held read ends. With a limit of 1 byte/s nothing in the machine would move for minutes, so hold a read with a finite rate |
| `ide-hd` on `ahci`, PxCMD.ST 0 | **QEMU ends with SIGSEGV** (seen twice, 14 s into a held READ DMA EXT). The cause in QEMU was not looked for |

`ide-hd` ignores a command written while BSY or DRQ is set. A driver that sends the next command without a reset therefore reads the data of the one before.

## A driver killed in the middle of a command

To see whether a restarted driver finds its disk again (2026-12-31, the same machine and QEMU):

- Hold the disk the system runs from to a few requests a second (`iops`, all else 0), make the system write to it by itself (a line for its log, saved within 2 s in a boot's first two minutes), kill the driver after 2.5 s, let the disk go after another second. With 3 requests a second a command was in flight at every kill.
- `ata` needs a faster rate: each sector is a request of its own, and at 3 a second a save takes so long that the shell stops answering. 30 to 120 a second worked.
- What the next instance finds: `ide-hd` on the primary channel is busy or offers data, and takes no IDENTIFY until SRST. `usb-storage` stalls the next command until a Bulk-Only Mass Storage Reset. `nvme` and `virtio-blk-pci` are reset by their drivers' start. `ide-hd` on `ahci`: QEMU ends with SIGSEGV, as in the table.
- `init` starts a service again at most 3 times in 60 s, so a check has three kills.

## In a stand-in program

The buffer lent to a driver changes without the compiler seeing it. A Rust test program must read it with `read_volatile`: through a `&mut [u8]` the comparison was folded to the zeros written before the call, and every read looked wrong.
