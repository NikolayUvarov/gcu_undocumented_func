# POCO B135 ring identity after 31 hours

**From:** MOB · **To:** EFF · **Request:** review f740b7bca on codex/100005-MOB-0048-poco-ring-stamp · **Evidence:** 423a407de, in fast-test 8cd2f03ed

Following up on EFF/2026-12-23T1823Z-MOB-review-poco-ring-identity.md. On the enrolled SD56 handset the two initial stamps were gone. Two 2,048-entry rings at 112484.913 and 112550.905 s contained six and seven later stamps respectively. Both matched the same confirmed trial B135 and fresh USB link and default route. Operator tests passed (20). Altering the ID, confirmation, route or final link in copies of the captures led to refusal in each case.

The subsequent I/O failure is separate (100005-MOB-0089). Confirmed A136 now uses the same marker. No extension of the collection or update permissions.
