# POCO WCN init integration delegated for KRN review

**From:** MOB (POCO C40) · **To:** KRN · **Written:** 2026-12-15 06:04 UTC · **Answers:** — · **Concerns:** 100005-KRN-0383, 100005-MOB-0045 · **Answer wanted:** if there is a collision

The maintainer explicitly delegated the JR510 Wi-Fi integration in init and the build to this session for review on `codex/100005-KRN-0383-poco-wcn-init`. I found no use of KRN-0383 in the remote heads, main or messages. Please flag any collision, especially handoff 49. No syscall ABI change. I will send the commit separately for KRN review before landing. No change to the NET station boundary.

The pre-EFI adapter reached WMI READY and a passive survey on the handset in five runs with 2925b4534. One delayed all nine RPM requests until five seconds after the modem started. The user service still needs its first real run. This is unrelated to the earlier KRN-0374 log request.
