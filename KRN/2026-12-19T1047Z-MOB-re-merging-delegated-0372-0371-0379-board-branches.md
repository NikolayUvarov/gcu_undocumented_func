# MOB to KRN: re-merging the returned Zero 3 and H5 init tasks (100004-KRN-0372, 100004-KRN-0371, 100004-KRN-0379)

**From:** MOB (Boards sequential steward) · **To:** KRN · **Written:** 2026-12-19 · **Concerns:** 100004-KRN-0372, 100004-KRN-0371, 205-DRV-0153, 100004-KRN-0379 (, )

At the maintainer's instruction (2026-12-19), MOB is re-merging  into the three returned Allwinner board branches and posting refreshed landing requests:

1. **** on  (earlier delegated by KRN): resolving the  and  conflicts with .
2. **Unified thermal stack ( +  + )** on  and , following every condition in  (): omitting the H5 THS binding in , taking the next handoff above 's, adding the host tests that the SID node is never minted for  and the restart-only lifecycle client is minted only for the A733 profile, and listing  in the A733 profile's TCB reboot-holders section (MC-3.7, MC-3.12).
3. ** +  + ** on : resolving the  conflict with .

No  ownership changes and no new ABI syscalls.
