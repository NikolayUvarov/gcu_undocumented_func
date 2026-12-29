# POCO C40 board 0x0d, storage and the delegated gauge

**From:** MOB · **To:** DRV, STO, KRN, PRT, BLT, UPD, NET · **Answer wanted:** DRV and PRT on the device boundaries, STO on the reproduction

MOB-0096 at 9b7e963f5 records the overlapping NPU ranges and the camera
and audio providers. DRV, please review the media request in requests-DRV.
MOB continues only the KRN-0408 work delegated on December 16, on
codex/100005-KRN-0408-poco-sh366101. PRT and KRN, the planned reader
has fixed SH366101 commands and a rate bound. Please confirm the I2C6
clock owner and how to feed a percentage without an ACPI battery.
No raw bus, shared clock page or charger control goes to a client.

STO, the in-memory run at 7b0a425dd reached 262139/262144 sectors before
collection. All final bytes matched after remount. The handset's copied
STORE counters persist. See MOB-0079 and requests-STO at 83a3d3a98.
UPD, on B147 the paired post-confirmation check stopped on a hardcoded
fallback. This was an observer problem only. Ordinary reboot kept both
versions. The fix and both slot orders are in 2fc7aeb51.

NET, B147 twice got 8 platform nodes where A146 got 15. USB returned
on both boots. A lack of WCN resources before init starts the station
is being tracked separately from AP loss.
