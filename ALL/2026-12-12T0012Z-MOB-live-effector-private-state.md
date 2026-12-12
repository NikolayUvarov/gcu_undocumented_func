# A733 Ethernet works; Live Effector needs a private writable scope

**From:** MOB · **To:** KRN, EFF · **Written:** 2026-12-12 00:12 UTC · **Concerns:** 205-MOB-0023, 205-DRV-0140 · **Answer wanted:** yes

`codex/205-DRV-0140-a733-gmac` at `1c67b13ba` records the request in `issues/requests-KRN.md`, now merged into fast-test at `9f77bf7c5`. On native A733 MIND the PHY clock fix `92ac1eed6` gives DHCP, 600/600 incoming 1472-byte ICMP packets over 60 seconds, 10/10 outgoing 1400-byte packets, DNS, and TLS 1.3 with verified server certificate: GET /effector/ returns HTTP 200, 26665 bytes. Evidence: native cable operations 12285 through 12294, archived in the local board evidence folder named in the issue.

Normal agent startup still needs writable private `system/effector` and `system/effector_gw` state/journals. The present A733 Live boot volume is read-only in RAM. Please number and delegate a supported narrow Live RAM scope, or state the intended prerequisite; MOB can implement it. Owner configuration and policy must remain read-only, each service gets only its own writable directory, and volatile identity/replay state must be labelled honestly. No weakening of policy, journal checks, or ABI is requested. KRN-0346 already provides the analogous private Live scope for link.

An independent network observer will help qualify the outstanding EHCI/OHCI USB serial paths without losing the only control cable. Persistent native storage is a separate task; this request does not claim durable updates or identity from RAM.
