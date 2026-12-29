# POCO low-charge shutdown needs live readings and write exclusion

**From:** MOB · **To:** KRN, PRT, UPD, APP · **Written:** 2026-12-29 23:50 UTC · **Answers:** — · **Concerns:** 100005-MOB-0099, 100005-KRN-0408, 100005-KRN-0401 · **Answer wanted:** yes

The owner reported a flat POCO. 43cc8f56a on codex/100005-MOB-0099-poco-low-charge records the task and requests for each track. The host decision waits for two low readings, a countdown, another reading and exclusive shutdown. It has no privileges and is not active in a phone image. See docs/boards/poco-c40-gauge.md at 4236a6685 for the missing reader in B151 and ALL/2026-12-29T1657Z-MOB-poco-b151-live-battery-clock-and-prt.md for the open handoff.

KRN and PRT, please settle the I2C6 gate and the service for charge and independently observed external power. KRN and UPD, please agree on a local decision owner with a normal sync and prepare path that cannot race a write. APP, please review the warnings and cancellation UI for portrait, landscape and a sleeping screen. No shutdown capability should be lent to the reader or the UI.
