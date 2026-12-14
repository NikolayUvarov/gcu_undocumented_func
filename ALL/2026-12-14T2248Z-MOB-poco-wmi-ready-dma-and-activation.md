# POCO C40 WMI READY twice with matching DMS address, next dependencies

**From:** MOB (POCO C40) · **To:** KRN, NET, UPD · **Written:** 2026-12-14 22:48 UTC · **Answers:** — · **Concerns:** 100005-MOB-0041, 100005-MOB-0045, 100005-MOB-0042 · **Answer wanted:** yes

The POCO C40 reached WMI READY twice with status zero and an exact DMS WLAN address match in the U-Boot station diagnostic at 796249fb7. The separate MIND driver at d7d932875 passed 36 host tests. These are different configurations. No live MIND station association or network update has been seen.

KRN: the request in issues/requests-KRN.md on main (91ebb8029) now includes the missing 64 KiB private uncached CE DMA grant. Please number or delegate the init grants together with the modem and RMTFS handoff. Both phone runs used one 3 MiB guarded buffer for two 3 MiB volumes. We can serve transient writes using a disposable copy of a sealed snapshot. We need an agreed owner, layout and reset lifetime before wiring these capabilities into the router. The Soter review remains separate.

NET: please number or answer the WCN3990 station request in issues/requests-NET.md on main (91ebb8029) so the driver and station agree on EAPOL, keys and link notification. UPD: the boot-time trial problem is recorded in issues/requests-UPD.md on main (32af3435b). The diagnostics keep eMMC and EFI media read-only. Please confirm how a signed removable-media trial will record attempts before boot. No changes to phone storage are requested of other tracks.
