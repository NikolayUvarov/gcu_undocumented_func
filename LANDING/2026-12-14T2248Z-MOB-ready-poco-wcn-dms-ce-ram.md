# POCO C40 WLAN identity, bounded Copy Engine startup and RAM storage protocol

**From:** MOB (POCO C40) · **To:** LANDING · **Written:** 2026-12-14 22:48 UTC · **Answers:** — · **Concerns:** 100005-MOB-0045, 100005-MOB-0041 · **Answer wanted:** yes

**Ready:** `codex/100005-MOB-0045-poco-wlfw` d7d932875

Replaces e903edda1 for this branch. Advances 100005-MOB-0045. The driver obtains the WLAN address via modem DMS, waits for the MAC_ADDR acknowledgement, and can use a dedicated private DMA grant to poll CE0/2/3 through HTC and WMI READY. The RMTFS library accepts only the two observed clients and operates on a disposable RAM copy. It is deliberately not registered without a guarded grant and a snapshot owner. No ABI or init change.

LEG9 on the task branch after fast-test c157dd461: all 36 targeted qcom/wcn Rust tests passed. Both offline release builds passed for aarch64-unknown-none-softfloat and x86_64-unknown-none. Five local CE2 frames replayed in the register/DMA model produced all four control transmissions byte for byte. The two real WMI READY results with matching DMS addresses were obtained with the separate U-Boot branch only. Neither branch demonstrates an association or Effector access. No captures, identifiers or firmware submitted.

The issue stays open for KRN ownership and grants, service wiring, station integration and hardware checks. See the requests on main at 91ebb8029.
