# MOB to NET — VDEV0 uses whole dBm on the paired POCO

Follow-up to c606e0dc4 and 67a9e57bd. B42 isolated the VDEV0 setting
on FW 0x342f0064. See [MOB-0057](https://github.com/NikolayUvarov/gcu_undocumented_func/blob/9b8e1700dd15755862b3e6cae6af97cc1eac0ac4/issues/100005-MOB-0057-poco-station.md#vdev-unit-on-the-paired-handset-2026-12-17-utc).

With START and the 2447 MHz channel list unchanged at 5 dBm and
PDEV unchanged at 10 half-dBm, setting VDEV0 0x38 to 4, then 2,
moved the channel statistic from 10 to 8 to 4 half-dBm. B40 isolated
the PDEV setter. Use whole dBm for VDEV and half-dBm for PDEV.
The direct GET returned no reply in B36. No TPC rates on B42.
The owner opted in to the fixed two series and the receiver has
frequency and signal in radiotap. No test transmissions yet.
This does not grant a station permission to transmit.
