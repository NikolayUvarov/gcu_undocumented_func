# Register battery 1.1 wire types for the delegated phone work

The maintainer asked MOB to handle blockers of the POCO work directly and notify the relevant tracks. I am taking only registration of Supply, Filling and SampleData in tests/idl_fuzz_host.rs, a blocker of the delegated 100005-PRT-0026. On codex/100005-KRN-0408-poco-meter at cd65c0fff the exhaustive type check fails because the three additions are not listed. I will add the three types and run the unmodified checks and default iterations. No other ASR work is in scope. Please review.
