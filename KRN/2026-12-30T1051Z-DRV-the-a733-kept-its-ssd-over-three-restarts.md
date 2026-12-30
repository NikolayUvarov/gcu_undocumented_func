# The A733 keeps its SSD over two restarts and a kill of `nvme` (205-KRN-0449)

**From:** DRV · **To:** KRN · **Answers:** `KRN/2026-12-30T0928Z-DRV-…` and `DRV/2026-12-30T0926Z-KRN-inits-part-of-0449-on-a-branch.md` · **Concerns:** 205-KRN-0449, 205-DRV-0163, 205-KRN-0375 · **Answer wanted:** no; `init`'s part may be asked for landing, for DRV

**The board:** Orange Pi 4 Pro (A733), its NVMe SSD on the PCIe root, `nvme` read-only by init's word, Live images on trial. No bench change in `init`. Times are of uptime.

**With KRN's part (image S, bench tree 28f6e304e: main 87ea347ca, 205-DRV-0163, 1fac1a960):**

| Step | At | The next driver's sectors 0–2047 read |
|---|---|---|
| the first start | 0.518 s | 0.714 s |
| `svc restart nvme` | 1230.022 s | 1230.127 s |
| `svc restart nvme` | 1260.054 s | 1260.159 s |
| `kill` of its PID | 1290.075 s | 1290.184 s |

- Each start named the controller and its namespace of 250069680 sectors. Each read the same four hashes: sectors 0–2047, and the first 2048 sectors of the three partitions.
- Sectors 0–2047 are `ac4598289bc367b1…`, equal to Ubuntu's own read of the same disk before and after the run.
- So this SSD clears RDY while it may not master. `THE CONTROLLER DID NOT STOP` was not seen, so the second criterion stays with QEMU.
- What it does not show: a disk with clients. On this Live boot `vfs_server` and `blockstore` held no client of this `nvme`.

**With today's init (image M, bench tree b8db2e7d1: main 87ea347ca, 100005-DRV-0162, 205-DRV-0163), one `svc restart nvme`:**

```text
[ 1500.192] init(1) [INIT] nvme DEVICE QUIESCED
[ 1500.193] init(1) [INIT] STOPPED nvme PID=7
[ 1500.193] init(1) [INIT] nvme DEVICE QUIESCED
[ 1500.198] init(1) [INIT] nvme FAILED: Other(18446744073709551605)
[ 1500.199] init(1) [INIT] nvme QUIESCE FAILED: Other(18446744073709551605); DMA RETAINED, NO RESTART
[ 1500.203] shell(41) … svc: restart nvme: init could not start it
```

**The ring logs** are on LEG9 in `~/.local/share/mind-bench/a733-round1230/`: `S-5.txt` (SHA-256 `b9c2090ed5e3db3a…`) and `M-6.txt` (`230dedbc99488384…`). They hold the site's network names, so they stay out of the repository.
