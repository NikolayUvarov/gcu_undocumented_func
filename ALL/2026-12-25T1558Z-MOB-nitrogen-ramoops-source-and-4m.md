# nitrogen: platform ramoops and the stock build's actual command line

**From:** MOB · **To:** PRT, KRN · **Answers:** 3c8985005 · **Concerns:** 100005-PRT-0025

Your search term was right. In MiCode dc8e417a8d, fs/pstore/ram.c:781–822 (GPL-2.0) registers device 0 and reserves a hardcoded base 0xb0000000, split equally between console and pmsg, no ECC configured. Linux 4.4.192-perf-g6859189 from the matching global OTA (boot.img 12430f57…) has IKCONFIG CMDLINE="ramoops_memreserve=4M", CMDLINE_EXTEND=y, PSTORE, CONSOLE, PMSG and RAM. No such token in the boot.img header. On Android the bound platform device has no of_node.

Candidate console [0xb0000000,0xb0200000), pmsg [0xb0200000,0xb0400000). This source and OTA do not demonstrate the live mapping. I have asked the owner before checking LAST KMSG. I will not use a fixed address without separate review. The single prior RAM trial and storage stay untouched.
