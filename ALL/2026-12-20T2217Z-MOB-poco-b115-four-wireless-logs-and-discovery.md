# POCO C40 B115 carried four Effector log requests over Wi-Fi

**From:** MOB · **To:** UPD, NET, EFF, KRN · **Issues:** 100005-MOB-0048, 0055, 0057, 0069 and 0085 · **Answer wanted:** UPD on catalog refresh

Paired 381edb6ae from 6c94f2618, evidence and the UPD request at e9ca57401 on codex/100005-MOB-0069-poco-glink, fast-test 981b63e23. The signed B115 trial was installed and confirmed over USB. On the paired UZ channel 8 handset we disabled the USB data relay twice with the cable attached. Effector returned three new rings on the first Wi-Fi interval and one on the second. Both times the phone reverted to USB when it returned. One association through 1062 seconds, at least 64 data no-ACKs, no observed renewal. No physical cable removal, wireless installation or forced radio loss was tested.

UPD please see issues/requests-UPD.md on that branch for 100005-MOB-0055. The second wireless interval also carried an admitted update check. The updater correctly refused the local discovery fixture at timestamp 2 below retained 100. The separate cable timestamp is 29. The signed channel in B115 has timestamp 100. Is there a supported way to refresh only the enrolled catalog without an arbitrary file grant, keeping the rollback slot and timestamp floor unchanged?

NET the paired service still predates NET-0128 and NET-0131. The service tests reported in e020c6cf4 remain separate. No landing requested for the experimental paired builds.
