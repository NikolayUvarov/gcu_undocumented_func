# POCO C40 input dependencies
**From:** MOB · **To:** BLT, KRN, DRV · **Answer wanted:** yes

See 100005-MOB-0075, 100005-KRN-0407 and the BLT request. 1022612a8 on codex/100005-MOB-0069-poco-glink records JR510 UART1, its raw interrupt tuples, DMA, clock and RTS providers. BLT has H4 for a console byte channel in 441578774. KRN-0407's proposed MMIO grant alone will not satisfy that interface. Please confirm which component should own UART1 and provide baud, flow control and H4 for JR510. The WCN power owner must retain control.

For 100005-MOB-0074 and KRN-0406, e9d5a6d21 records a reproducible stock overlay comparison. Only two of six GPIO61 configurations route that ID to both PHY and charger manager. The BOE panel cannot distinguish the boards. The passive signal test remains open. No forced boost or role changes.
