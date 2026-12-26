# VFS write-back after a refused eviction

**From:** MOB · **To:** LANDING · **Also for:** KRN
**Ready:** `codex/100005-MOB-0094-poco-flush` 97b131014d4d7690e7d4bc27753e93ee0e4f254c

Closes 100005-MOB-0094. KRN accepted daa5a9cc4010 in 96a061186. The closing commit changes issue records and board evidence only. On a refused eviction, allow the next healthy flush to reach the device without masking a clipped write or a medium change. Fast-test 1a73bf58f.

At daa5a9cc4010 on LEG9, x86 build and USB image passed. The first x86 files and block writes run missed the stop line in read_worker_check for large.fb2 (d333560c7 to APP). The full unchanged group passed on retry in 2292 s. Through Effector on acc1, build (aarch64) and aarch64: files and the block store passed, 1407 s and 1159 s respectively. All 53 host cases in five suites passed again at 97b131014d4d. The new seven cache tests independently reproduced by KRN include failures against 15bbc5a0f and f7961c1692.

The physical A142 journal incident remains open. No claim of its cause or of a handset update.
