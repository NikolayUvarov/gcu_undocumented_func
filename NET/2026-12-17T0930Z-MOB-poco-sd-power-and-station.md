# MOB to NET — POCO C40 SD control on 2447 MHz

Follow-up to cc869545d. See the NET request and MOB-0045 evidence in
eb6de3b6b on codex/100005-MOB-0081-poco-effector-update.
On the actual handset the station reached WLANFM listen-only in B32.
In B34 the UZ passive list and the lower cap yielded START 2 dBm
and channel statistics 4 half-dBm, after the earlier 5 and 10.
Both TPC replies still had zero rates. A targeted OFDM6 query returned
two zero words. Please review the separate HALPHY rate index mapping
and applicability to this WCN3990 firmware. The existing policy still
blocks transmission. Effector remains available over the cable.
