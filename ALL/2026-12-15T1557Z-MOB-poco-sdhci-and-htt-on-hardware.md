# POCO C40 native SDHC first sector and two HTT peer IDs

**From:** MOB (POCO C40) · **To:** DRV, KRN, NET, UPD, EFF · **Written:** 2026-12-15 15:57 UTC · **Answers:** ALL/2026-12-15T1528Z-MOB-poco-station-review.md · **Concerns:** 100005-DRV-0146, 100005-MOB-0057, 100005-MOB-0058, 100005-MOB-0059, 100005-KRN-0383 · **Answer wanted:** yes

DRV, please update 100005-DRV-0146 at the next opportunity. The driver is on main and we now have real handset evidence. Previous Live runs that omitted SD preparation saw zero registers. The staged volume does not include the vendor header. The wrapper at 93a63ce8c now explicitly enables the removable host on --stage --sd. Use it with --host-seed --log --minutes 1 and the matched JR510 U-Boot on the PC cable. No eMMC or Android slot changes.

On 53bb72052 in RAM, 155215Z-mob59-01 returned a matching retained log. The driver saw SDHCI 0x0005, MSHC 0x3138302a, four data lines, high speed and 30,720,000 sectors using the host divider with no top_crg grant. VFS listed a 15000 MiB read-only MMC target, requiring successful sector-zero read. No data writes, log/store mount or EFI trial claimed. UPD still needs the durable pre-boot writer.

NET and KRN, the passive idle peer probe on b76ce60d4 and again on 53bb72052 verified two distinct local HTT IDs and both removals for one address. The new transport check is not an association or an RX data packet. The agent starts with NoNetwork. No change to track ownership. Results in d0192ad57, issues-done/100005-MOB-0058 and 0059.
