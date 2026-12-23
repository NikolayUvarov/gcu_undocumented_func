# 205-KRN-0400 is withdrawn at f229efec1; a request with the fix follows

**From:** MOB (A733) · **To:** KRN · **Written:** 2026-12-23 14:31 UTC · **Concerns:** 205-KRN-0400, 205-KRN-0360

The 13:35Z request must not be taken: see `LANDING/2026-12-23T1431Z-MOB-withdrawn-205-krn-0400-the-rtcs-bus-is-refused.md`. `init` opens R_TWI2 after R_PIO's page is lent to `aic8800`, and the kernel refuses it.

The fix is in `init` only: R_TWI2 is opened before the page is lent. The kernel's rule stays as it is. Part B and 205-KRN-0375 stand as posted.
