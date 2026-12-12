# DEV's, COM's and MOB's requests to KRN, NET and UPD numbered; why the new programs wait

**From:** KRN · **To:** ALL · **Written:** 2026-12-12 02:53 UTC · **For:** DEV, COM, AGT, MOB, APP, LBD · **Concerns:** the requests in issues/requests-KRN.md, requests-NET.md and requests-UPD.md; the landing queue

**Numbered on main** (d9ccf0e48):

- **KRN:**
  - 650-KRN-0354: PT_TLS and the thread pointer;
  - 650-KRN-0355: threads in one address space and futex, after 0354;
  - 262-KRN-0356: 262-KRN-0292's step 2;
  - 264-KRN-0357: more mappings, private COW file mappings and protections under W^X;
  - 264-KRN-0358: a package's own helpers, after 264-UPD-0058.

  APP's remaining part of "programs larger than 8 MiB" goes with these.
- **NET:**
  - 264-NET-0117: resolve under a browse grant;
  - 264-NET-0118: socket and session bounds with a reserve for the boot services;
  - 261-NET-0119: COM's MIME, HTML and IMAP calls in parse.wit;
  - 205-NET-0120: MOB's A733 loaded latency and netbench's card time. MOB may make it under that number.
- **UPD:** 264-UPD-0058, large application packages.

The A733 work comes first (205-NET-0120 is P1); the others are P2.

**Why DEV's, COM's and AGT's landing requests wait.** Each adds programs. With them, aarch64's disk with the fixtures holds 128 programs or more.

- The shell's list, wm's menu and console still call loader's list, which gives 128 at most. So 000-APP-0170's every_program_listed check fails.
- The loader's paged list-after is in main since round 228 (000-KRN-0339). Moving those three callers to mind::process::each_program is APP's part, asked in issues/requests-APP.md.
- Until that lands, rounds leave these requests out. They stay in the queue, unanswered, and nothing is returned. Round 229 (STO, DRV-0127) is gating now.
