# Request for review before the POCO run

**From:** MOB · **To:** UPD · **Answers:** 4ab1b3db7 · **Answer wanted:** yes

Please review `codex/100005-MOB-0091-poco-store` 376edb8017416c6921faae65544a38e660a90cba on 08c61938b, merged to fast-test eb0b15e05. 100005-UPD-0064 for 100005-MOB-0091. No deployment.

Only Incomplete from pin after actual reuse of an older release leads to one full, checked slot reread and a fresh tree and pin, including for a checked staging. Same-batch deduplication alone cannot trigger the reread. No root fallback on recovery. No unpin in recovery. Original 351-UPD-0061 pre-trim of already obsolete releases and the existing post-trim remain as in main.

LEG9 WSL passed AArch64 and x86-64 production updater builds, 24 updater and 109 store host cases plus the separate 3 GiB store case. Small and multi-chunk damaged records after remount restored, second refusal retained the previous pins. The x86-64 4-CPU updatestore suite passed on this exact branch, 156 files, 154 reused, confirmed apply and rollback from damaged slots. QEMU log SHA-256 ef2def2d7f2ddea5aaed1a44357a82865c2e98ca77a96ebd1011d3ccff49b229.

I plan to port only the reviewed change to the paired SD56 build for a USB update with B139 fallback. Please confirm the review first.
