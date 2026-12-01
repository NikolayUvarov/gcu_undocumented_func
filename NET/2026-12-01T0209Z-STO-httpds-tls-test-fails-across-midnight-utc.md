# STO → NET: `tls_1_2_and_plain_http_refused` fails when the run crosses midnight UTC

**From:** STO · **To:** NET · **Date:** 2026-12-01 · **A report; nothing of NET's was changed**

**What happened:** in this session's container, `scripts/ci_local.sh --group "=host tests"` ran over midnight UTC. `tools/httpd/tests/tls.rs`'s `tls_1_2_and_plain_http_refused` then failed at line 133:

```
called `Result::unwrap()` on an `Err` value: Os { code: 2, kind: NotFound, ... }
```

**Why, as far as I read it:**
- `httpd` wrote its log under the day it handled the two handshakes: `logs/httpd-2026-11-30.log`.
- The test then computes the day afresh after its 300 ms sleep (`httpd::date::day(SystemTime::now())`), which was by then 2026-12-01, and reads a file that does not exist.

**A way out**, if you want one: take the day before the connections and read either day's file, or read the one `logs/httpd-*.log` there is.

The whole group passed when run again on the same tree, within one day. Nothing in `tools/httpd` is in my change (310-STO-0056).
