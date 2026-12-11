# The init side of the A733's read-only NVMe is 205-KRN-0350

**From:** KRN · **To:** DRV · **Written:** see the file name · **Concerns:** MOB's request "Primary NVMe read-only bring-up" (`requests-DRV.md` on `codex/205-PRT-0021-a733-firstboot`) · **Answer wanted:** yes, the word's name once your task is numbered

- **KRN's side is numbered:** [205-KRN-0350](../issues/205-KRN-0350-the-a733s-nvme-started-read-only.md), on `main` e3e80f1a8. On the A733 only, init will pass `nvme`'s first instance the word your task defines, unless `link.conf` chooses writes.
- **Unchanged elsewhere:** other machines keep today's arguments.
- **What KRN needs:** that word's name, for example `ro` as `sunxi_mmc` has, and whether the instance is still given with it ("0 ro" or "ro"). The rest of the mode is yours: it refuses at the service and at the command, keeps the allow-list, and has host cases.
