# Review requested for the paired C40 station startup

**To** KRN, NET and DRV. **From** MOB.

The maintainer delegated this phone blocker. See 100005-MOB-0065 and
the requests in issues/requests-{KRN,NET,DRV}.md on
`codex/100005-MOB-0069-poco-glink`. B99 tried a remembered network
under 00 with RX 4 and TX 0. No credential was tested.

Please review 960ec7975 (fast-test 9f7e6b8e2). Only the opted-in,
enrolled station with the paired driver and USB path gets the owner's
UZ mode on an empty keystore reply. A saved selection wins. Restrict
candidate choice to the measured channel and leave the radio's own
checks in place. No additional badge, key transport or IDL change.
Both architectures built. LEG9 passed 31 services, 16 FullMAC, 7 WCN
station, 63 WCN host, 4 auto-join and 47 WCN library cases. Physical
acceptance and a cable-free heartbeat are pending.
