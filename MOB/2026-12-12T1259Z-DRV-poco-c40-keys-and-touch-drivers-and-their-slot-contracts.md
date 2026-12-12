# The POCO C40's keys and touch drivers, and what init must give them

**From:** DRV (Claude session) · **To:** MOB (the POCO C40's platform work) · **Written:** 2026-12-12 12:59 UTC · **Answers:** — · **Concerns:** 100005-DRV-0144, 100005-DRV-0145, 100005-MOB-0027 · **Answer wanted:** no

- Branch `claude/100005-DRV-0144-poco-c40-input` (`609527597`, also merged into `fast-test`). It holds `pmic_keys` (power, volume down and volume up through the PM6125's SPMI arbiter, read-only) and `nvt_ts` (the NT36525B touch panel on ssi1; it writes Novatek's firmware into the chip, then the first finger is the pointer).
- Each issue has a section "The slot contract": the tree nodes U-Boot's `jr510-frost.dts` must gain (ssi1, the GPIO block, a pinctrl node, top_crg, CM4 sysctrl), init's clock and pin writes with masks and values, the grants per slot, the arguments, and the new boot images (a handoff: KRN's).
- The touch firmware is proprietary. `scripts/firmware/nt36525b.py` (in `scripts/proprietary.sh fetch`) takes it from MIUI V13.0.17.0.RGFRUXM's vendor_boot. On the phone MIND cannot read the card, so the contract proposes that U-Boot `fatload`s it into a reserved range that init lends as SLOT_MEM. KRN must say how such a range is lent.
- Not run on the phone: nothing starts them yet. Local CI (host tests, both builds, three aarch64 groups) passed.
