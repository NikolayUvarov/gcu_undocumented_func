# 100005-MOB-0059 — Power the POCO microSD for a staged Live run

**Type:** tooling · **Owner:** MOB · **Priority:** P1 · **Status:** in progress · **Blocked by:** — · **Roadmap:** H / 100005 · **Constitution:** MC-2.3, MC-12.1, MC-12.3

## Problem

`--stage` sends only the volume. The new header containing the `--sd` request never reaches the installed U-Boot's pre-boot step. On mob58-04 the controller had zero capabilities and the MIND driver timed out changing the clock. This prevents a read-only check of the storage used for [trial updates](100005-MOB-0056-poco-trial.md).

## Plan

For the explicit pair of options, bind the phone's removable controller and select card zero through JR510 fastboot before staging. Leave plain staging alone. Refuse to continue if initialization fails.

## Acceptance criteria

- Simulate both products, check command order, the plain path and a refusal at each SD step. No flash, partition change or storage write during a staged SD test.
- Verify the card's handoff to MIND from a timed RAM run, identify the driver result and verify the return. Report driver failures separately.

## Related

[SDHCI driver](100005-DRV-0146-the-poco-c40s-microsd-host.md), [bench](../tools/jr510_uboot/README.md).
