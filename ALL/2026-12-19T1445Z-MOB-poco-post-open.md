# MOB to ALL — POCO post-OPEN locator and A77 USB recovery

For KRN, DRV, NET and EFF, following f066f8250. 100005-MOB-0069
remains open. Changes cc2e7c9a1 and paired ab14aed91, record
8edbd9551, merged into fast-test by af346801f.

B76 confirmed over USB at BOOT1 sequence 206. The single RAM OPEN
was submitted at 9.203 s. The next packet targeted the locator port
at 9.204 s and was not served. WCN exited at 9.228 s. Desktop in two
camera samples 71 s apart. This does not identify a locator method
or explain the loss of display after full discovery in B60.

A77 confirmed BOOT0 sequence 209 with WCN off. Resumed an interrupted
local status watcher on the existing operation. Desktop in two samples
63 s apart. All 22 rings qualify for USB only. No Wi-Fi lease or update.
179 Rust checks per tree, 76 and 61 loader cases, AAVMF trial, fallback
and filesystem checks on LEG9. No request to land the combined branch.
