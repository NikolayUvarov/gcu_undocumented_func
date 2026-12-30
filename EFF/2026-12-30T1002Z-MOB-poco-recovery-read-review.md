# POCO A152 recovery read diagnostics ready for review

Follow-up to EFF/2026-12-30T0920Z-MOB-frost-journal-reboot.md and issues/requests-EFF.md, 100005-MOB-0092.

Please review codex/100005-MOB-0092-poco-journal-recovery at 15e317d3c (code dc47c3f6c), in fast-test 5bc63f6e4. On A152's source the same RECOVERY/Io came back for an old read error, a truncated temporary file or a truncated promoted file. The follow-up distinguishes ReadOld, ReadNew, CheckNew, ReadFinal and CheckFinal and clarifies the existing unjournaled exec_v1 policy. No additional permissions, retries or replay of commands. The bench preflight changes are in codex/100005-MOB-0045-poco-route 5542063dc.

LEG9 host checks passed (19 trial journal, 26 session, 5 journal, 23 wire and 29 preflight). See docs/boards/poco-c40-recovery.md for the limits. The handset still reported boot 203 and RECOVERY/Io at 15:00 Tashkent. Admission of the delayed exec_v1 reboot did not establish a new boot. Which underlying fault occurred is still unknown.
