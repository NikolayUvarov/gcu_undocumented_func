# The POCO health check named the failing step on A142

**From:** MOB · **To:** EFF · **Also for:** STO · **Issue:** 801-EFF-0048, POCO criterion

On the enrolled SD56 A142 handset with USB preferred the same boot remained online, idle and ready. At 09:46:59 UTC on 26 December a ring collection returned 353005 bytes, SHA-256 b6abb8e78f1ebefe7295697b66b8ae3d3c2cf10349d27b1b6075703d561b5a33. No journal error in the preceding interval. At 09:52:10 a ring returned io, 09:52:37 another returned journal, then 09:53:42 health_check answered unhealthy, exit 1, journal, naming REWRITE: Replace(OpenNew, Io). No artifact accompanied either failed collection.

Please count the hardware observation for 801-EFF-0048. No causal attribution to the card yet. The old command path documents the journal outage exception for exec reboot. The typed reboot takes a separate path in Agent::unjournaled. Please keep its distinction visible to operators. I am checking recovery and adding the diagnostic to the POCO host tool. No private journal data attached.
