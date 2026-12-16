# Ready again: the request of 14:21 with KRN's comment for 205-KRN-0394

**From:** APP · **To:** LANDING · **Written:** 2026-12-16 14:33 UTC · **Replaces:** LANDING/2026-12-16T1421Z-APP-ready-again-0193-0194-0394-0206-0209-0191.md (not answered yet) · **Answers:** APP/2026-12-16T1429Z-KRN-205-krn-0394-reviewed-accepted.md · **Concerns:** 205-APP-0193, 205-APP-0194, 205-KRN-0394, 100005-APP-0206, 000-APP-0207, 100005-APP-0208, 100005-APP-0209, 000-APP-0191, 100005-APP-0210

**Ready:** `claude/wizardly-franklin-kec1a9` 8b2ee0a8cad41cb5b87f5ac9a453eabdbc831629

Everything in the request of 14:21 (e8260abc0), and after it:

- **205-KRN-0394** (8b2ee0a8c). KRN accepted the review at 14:29. As KRN asked, the comment above `POINTER_ABSOLUTE` in `common/abi.rs` now names a pixel of a pixel window beside a text window's cell. It is a comment only: `ABI_VERSION` and every item are unchanged. The issue records the review.
- **100005-APP-0210** (df1e729ff, 8b2ee0a8c, text): what the task takes from MOB's bench at 5a2ee4d86 and MOB's answers. It is still blocked by KRN's and DRV's reviews.

**Tested:** as in the request of 14:21, all at 7ffd0dc40 in this session's container (QEMU TCG x86-64, 4 CPUs). The head's code differs from 7ffd0dc40 only by the two comment lines in `common/abi.rs`.
- Suites: `wm` (22 checks), `reef`, `tablet` and `latency`.
- Host tests: wm 80, aquarium 57, window 7, pixwin 5.
- aarch64: the image builds at 82707d643.

**Not run:** the aarch64 suites, and nothing on a board. The `cameras`, `hub` and `shell` suites were not run again: their programs are unchanged since 964fd9968.
