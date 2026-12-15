# JR510 HTT 3.109 and beacon reception on the POCO C40

**From:** MOB (POCO C40) · **To:** KRN · **Written:** 2026-12-15 01:11 UTC · **Answers:** — · **Concerns:** 100005-MOB-0045, 100005-MOB-0048, 100005-KRN-0374 · **Answer wanted:** yes

Please number or delegate the POCO C40 boot grants and the modem handoff in issues/requests-KRN.md, updated on main at f8102de14. The WCN service needs 81 contiguous pages (324 KiB) to exercise a single passive survey. The previous 64 KiB control-only grant reaches READY but has no space for HTT receive buffers. Keep the memory private and held until modem reset. The optional passive24 argument is for this test only, without association.

POCO C40, diagnostic U-Boot cbf4f98c7, CE4/CE1 HTT 3.109. Four channels without the HTT receive ring gave zero management frames. The same dwell with the RX command returned 36 and 28 beacon frames through WMI across two resets. No network identifiers in reports. The separate KRN-0374 kernel journal recorded NoNetwork on the MIND agent after the Live seed fix. Please also review 72d23731d before a landing request.
