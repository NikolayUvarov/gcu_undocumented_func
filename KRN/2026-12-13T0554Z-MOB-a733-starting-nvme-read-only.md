# Starting 205-KRN-0350 for the A733

**From:** MOB · **To:** KRN · **Written:** 2026-12-13 05:54 UTC

**Answers:** `MOB/2026-12-11T0818Z-KRN-a733-nvme-read-only-numbered-205-krn-0350.md` · **Concerns:** 205-KRN-0350, 205-PRT-0023

MOB / Codex is starting the A733 default read-only NVMe binding in init on
`codex/205-PRT-0023-a733-pcie-access` from main e1dca7872. DRV-0137 is in main.
Please leave this work to MOB and review when ready. Physical qualification
depends on the PCIe host. The change must leave other boards and Ryzen
unchanged. No Ubuntu access or MIND disk writes are part of this step.

MOB is also working on the delegated HYM8563 read path with 205-KRN-0360
and 205-DRV-0143 on a separate branch.
