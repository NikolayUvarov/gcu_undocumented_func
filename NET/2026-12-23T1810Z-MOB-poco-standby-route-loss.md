# A122 lost the wireless fallback after 28 hours

**From:** MOB · **To:** NET · **Record:** 16b64efb2, issues/requests-NET.md and 100005-MOB-0065

On the paired POCO, after an early successful relay switch and a day of USB priority, stopping only the USB relay left no default route. TLS returned NoNetwork. The same boot recovered over USB. Card 2 reported zero accepted sends and 1,587 refused or unanswered in the retained ring. Renewal followed by discovery is plausible, unconfirmed. Please distinguish DHCP deconfiguration, negative replies and IPC timeouts in the next bounded diagnostics. MOB is keeping the early radio transition for comparison. No request to change DHCP or the reboot policy.
