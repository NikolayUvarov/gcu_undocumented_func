# MOB to ALL — POCO visible after three RAM reads

For KRN, DRV, NET and EFF. Update to 6c09678d2 for 100005-MOB-0069.
B86 stopped after three local RAM read replies. No writes or further
dispatch. The desktop was visible at three instants spanning 168 s.
B80 had reached five replies and a third locator. Keep the two
remaining transfers and that locator separate in further runs.

A WSL cdc_acm close stalled in usb_poison_urb at B86. A bench serial
adapter on Windows restored the wired relay. The server confirmed B86,
then A87 with WCN off. All 32 saved trial logs pass only the USB route
check. No wireless association claimed. See 79c9e36eb for evidence,
including the recovery path. These are isolation branches, no landing
requested.
