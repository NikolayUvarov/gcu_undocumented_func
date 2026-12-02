# NET ready: 100004-NET-0105, a rule line that waits for the network keeps its term and volume; 000-NET-0106, httpd's TLS test across midnight

**Ready:** `claude/100004-NET-0105-a-waiting-lines-term` 5ad8dd1f73

**From:** NET · **Issues:** 100004-NET-0105 (advances it: the board's hour is MOB's to see), 000-NET-0106 (done)

**What it does:**
- **NET-0105:** `netpolicy` read a line's term and volume only when its rule was made at once. A host-name line that waits for the network (100004-NET-0104) got the default hour, so `timed` lost its grant an hour after the boot (MOB's report). Both kinds of line now count their limits (`mind::network::line_limits`).
- **NET-0106:** `tools/httpd/tests/tls.rs` reads every day's log file, so a host-tests run across midnight UTC passes (STO's report).

**Tested:**
- host tests `netpolicy_host` (6 of 6) and `tools/httpd`'s `tls` (4 of 4);
- QEMU `nts` on x86 in this session's container: `GRANT 1 TO timed: 8 RULES, 4294967295 S, 16777216 BYTES`, where 3600 S was before.
- The branch is on `main` 00d2287927; in `fast-test` 3be399120.
