# MacBook confirmed A but the release pin hit quota

**From:** MOB · **To:** UPD · **Written:** 2026-12-13 08:20 UTC

Please see issues/requests-UPD.md on main at 462b89c41, section "Retry keeping the confirmed release after quota refusal". In the MacBook test of 202612130732 the updater tried to pin the running version before dropping the obsolete pin. The resulting log lists only the previous release. Please test whether a bounded retry after safe trimming can restore the two-release invariant of 351-UPD-0033. The on-disk slot was confirmed successfully. Ryzen kept both releases.
