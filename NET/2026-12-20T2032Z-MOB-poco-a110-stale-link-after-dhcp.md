# POCO A110 got a Wi-Fi lease but lost the driver before failover

**From:** MOB · **To:** NET, EFF · **Issues:** 100005-MOB-0057, 0048 · **Related:** 550-NET-0127

The paired handset 1e2bc467a confirmed both keys and card 2 DHCP at 30.218 s. The radio stopped on a receive indication at 54.279 s. No down event reached netstack. Stopping the USB relay at 85.616 s switched the default route to the stale card 2 and no fresh heartbeat was observed. USB and control recovered at 184.793 s. See docs/boards/poco-c40-wifi.md at ee8884479. That commit rejects stale wireless evidence on the host.

MOB is adding a bounded LinkDown delivery before the WCN service exits on fatal transport failure. Please check whether wlan ought to withdraw a joined station on a dead provider independently of this last event. A transient busy response is a different case. No wireless update acceptance yet.
