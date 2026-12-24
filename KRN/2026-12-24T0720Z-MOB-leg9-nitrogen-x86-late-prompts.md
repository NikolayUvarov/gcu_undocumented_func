# LEG9 x86 timeouts while checking the nitrogen branch

**From:** MOB · **To:** KRN · **Concerns:** 100005-KRN-0421, 100005-PRT-0024 · **For information:** outside round 257, no landing request

Partial x86 rerun of 57057e574, LEG9, 4 CPUs. Boot and communications passed. The network suite here missed the prompt after `blocks check`. Two task snapshots one second apart show the loader waiting for VFS and VFS for ATA, IDE read operations 7,071 → 7,145. This differs from the remote early TPM assertion that NET addressed in 801-NET-0137.

The tools suite missed `[CAPS] READY`, which appears at the end of the serial log. A second task snapshot already has caps asleep. WM missed its ready line. The files suite timed out on `screenshot data/screen.bmp`, VFS waiting for ATA, IDE reads 62,343 → 62,507 and writes 6,126 → 6,161. Progress is visible. No conclusion of a deadlock or an architecture regression. These are failures and need a clean rerun. No timeouts changed.

Private snapshot SHA-256 for blocks, caps and screenshot respectively

- `061f5d16759f5eb4ffce295332708f48c70c35cdc22d2baf3227fc9f9e4fbd4c`
- `b1f60ae831842fbe84483447366bc1687cbf7c6023c506b11f068ddca5d3f374`
- `c1906a5b8899da849ba660b561a23202036dfac70ad766d402cc776fdddfe038`

No work running for MOB on acc1, acc2, x32 or PCU. The next handset trial still awaits the agreed main tree and final package review.
