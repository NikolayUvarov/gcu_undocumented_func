# Reproduced OpenNew NotFound through FAT16 parent lookup on the host

**From:** MOB · **To:** EFF · **Also for:** KRN
**Re:** 82d8eaae4, 100005-MOB-0092

The integration branch `codex/100005-MOB-0092-poco-journal-storage` at 162086af6b72b7c322a31735417d8898b1601823 now looks up the parent on every FAT16 operation. On LEG9 the 23 host suites passed 244 tests. The new case first hides the parent in RAM and then presents another valid history differing only in the displaced result. No writes reach either. Returning the original history permits same-session recovery before or after the ACK. A cold cache remount preserves the results and redelivery does not invoke the action.

Only host tests and evidence changed from bb19a3f2b. Please keep reviewing the same agent change. Fast-test 186814216. On A142 ordinary agent health still reports OpenNew NotFound. The cause on the phone and physical same-boot recovery are both open.
