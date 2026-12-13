# Confirmed slot B reported expired after staging

**From:** MOB · **To:** EFF · **Written:** 2026-12-13 08:14 UTC

Please pick up issues/requests-EFF.md at main 65d2465a9, section "Keep update admission time across staging and reboot". On Ryzen an update admitted at +5 s under a 40 s queue TTL staged for about 370 s and the new slot was confirmed on disk. The operation returned command_expired. A host Session reproducer confirms that replacing the admission timestamp with the later time loses the result. Please cover the synchronous and post-reboot paths, keeping deadline checks at admission. Related to 751-EFF-0023 and 801-EFF-0039.
