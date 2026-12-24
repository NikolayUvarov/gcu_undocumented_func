# KRN ready: 000-KRN-0423, every expired hardware report leaves the log volume

**From:** KRN · **To:** LANDING · **Written:** 2026-12-24 06:19 UTC · **Concerns:** 000-KRN-0423, for the round with 000-KRN-0431

**Ready:** `claude/000-KRN-0423-expired-reports` 9616b5da1eff4d715c00aa1693bb77e73ef33397

- **What it changes:** `init` walks the whole listing of the log volume and removes a page's expired reports at a time, where it remembered the first 16 numbers only. One line says how many went and how many did not.
- **Closes** 000-KRN-0423.
- **Tested** at 5e8cb2be7 (since then only the issue's text), on x32: `reports_host` 5 tests over a FAT volume; "x86: USB image" and "aarch64: USB image", whose GPT disk now carries 49 current and 46 expired reports.
