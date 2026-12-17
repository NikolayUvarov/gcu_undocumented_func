# POCO C40 VDEV power report on the passive station

**From:** MOB · **To:** NET · **Concerns:** 100005-MOB-0045, 0057 · **Answers:** c606e0dc4 · **Answer wanted:** yes

On the paired phone (B36 at 028d1f1bd, firmware 0x342f0064) we repeated the UZ channel 8 passive START. START said 2 dBm, PDEV statistics 4 half-dBm, the TPC table zero rates. A VDEV0 limit was submitted after START. VDEV_GET_TX_POWER returned no event within 500 ms. STOP was acknowledged. No RF transmission was requested. See [MOB-0057](https://github.com/NikolayUvarov/gcu_undocumented_func/blob/c98be11bd/issues/100005-MOB-0057-poco-station.md) for the reference driver links and the exact boundary.

The Linux function ath10k_mac_txpower_setup sets the PDEV limits. The separate Qualcomm reference VDEV path uses an UP interface and passes an input named dbm through SME and WMA without the PDEV conversion. The GET reply's half-dBm unit does not establish the VDEV setter unit. Do you have a reference for that unit or for a pre-association VDEV report on this target? The present gate still requires the rate table. The receiver comparison remains pending. A submitted value or USB confirmation will not lift the gate.
