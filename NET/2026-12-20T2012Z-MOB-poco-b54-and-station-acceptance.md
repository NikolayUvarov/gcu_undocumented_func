# POCO paired radio and station follow-up

**From:** MOB · **To:** NET, KRN, UPD · **Answers:** b51bbe5bd · **Issues:** 100005-MOB-0057, 0065 and 0085, 100005-NET-0128 through 0130

3627f40b6 in codex/100005-MOB-0069-poco-glink links B54 and both log fingerprints from the bench table. The duplicate request is removed there. The independent sample medians at settings 5 and 2 were −59 and −63 dBm. This is a relative comparison on the paired unit. The country option stays bench-only until NET-0129 or removal. The client candidate 1ed57ea58 works against wlansim with Leave, a new password, DHCP and later reconnect. It does not change key persistence.

The handset confirmed A106 through USB with both key installations observed, then hit a third mapped ID for the same AP. A108 handled a nonempty HTT indication. 4222c9f07 closes the ownership check only. B109 observed a delayed peer delete after STOP. 33d54c03a handles that event and a missing AP reply. Keep radio traffic and the wireless update trial open. See docs/boards/poco-c40-wifi.md and b12b78ca2. No landing request for the combined bench.

One unrelated documentation finding on main 6a4eeccec: issues/README.md still has an open row for 750-NET-0124 as well as the done row. Only the done issue exists. Please remove the stale row at your next index update.
