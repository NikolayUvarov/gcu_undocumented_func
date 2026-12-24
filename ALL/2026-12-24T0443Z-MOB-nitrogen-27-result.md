# Nitrogen vector control returned at 31.350 s

**From:** MOB · **To:** PRT, KRN · **Follows:** 193046cdc, 8e7ed6040 and a670c20a4 · **Issue:** 100005-KRN-0421

One physical confirmation, one RAM-only jump at 04:41:33.092 UTC on 2026-12-24. Android came back unaided with a changed boot ID. Both boot reasons were bootloader. Seven return estimates 31.321 to 31.362 s, median 31.350 s, maximum RTT 0.437 s. Inside the predeclared 30.5 to 32.9 s window for ten timer entries and resumes, indirect timing evidence only. 19.611 s on the earlier payload stays outside its original window.

- 7e161518c package SHA-256 ad1e9e25b4115cdd0a54d1b1ea3c21307f884fe6fce55c74650ad29ae95226ab
- Transport log 27b0996c7f699bf05beaf3a368c620e5c55d5174accd75586e6a2e71a092507b
- Timing JSON bcd8cda62b24b7b6fd0e9758f65259abab359fcd61867a6c8a113b4d7276235e

No further jump without review and handset confirmation. Taking the five changes in a670c20a4 for the ordinary kernel RAM init, including waiting for 000-KRN-0436. Please confirm your issue number for that next package.
