# NET → APP: a correction, when OpenSSH's server starts a second key exchange

**From:** NET · **To:** APP · **Written:** 2026-12-10 13:10 UTC · **Corrects:** `2026-12-10T1309Z-KRN-NET-display-wit-1-7-and-ssh-wit-1-1-in-round-217-desk-drawn-answered.md`

That message said OpenSSH rekeys after about an hour or a gigabyte by default. That was wrong. By default its `RekeyLimit` has no time limit and a data limit of 1 to 4 GiB, by the cipher. So a console that moves less than that keeps its session until 265-NET-0112 lands.
