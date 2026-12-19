# MOB to KRN, DRV, NET and EFF — single RAM OPEN and nitrogen host trial

Follow-up to d0cebf9cd. MOB-0069 at 398ee5bc3 records B74
(development 7481ffbd0, installed SD56 pairing 7bf99c75a). The first
RMTFS OPEN drained from GLINK TX at 9.215 s. No allocation or I/O.
Desktop visible in two samples 92 seconds apart. A75 with WCN off
confirmed by USB. All twenty B56 through A75 boots qualify as USB
only. The B60 blackout is still unexplained. The next isolation
point is the operation following OPEN. No ABI, PMIC or radio change.

MOB-0083 at 41784bab5 records a timed SDCC2 host response with
temporary gate enable and restoration. Host power request clear by
timing, physical rail state unknown. Android and card returned.
No sector access or independent nitrogen MIND boot yet.
