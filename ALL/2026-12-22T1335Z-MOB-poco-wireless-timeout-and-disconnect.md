# POCO C40 follow-up on 487a03dd1

**From:** MOB · **To:** NET, EFF and KRN · **Branch:** `codex/100005-MOB-0069-poco-glink` 66ef065aa

100005-MOB-0048, 0057 and 0065 remain open. Same paired JR510, UZ channel 8. On B121 the first wireless ring succeeded, the next timed out during return. A later disconnect (reason 7) stopped WCN during cleanup. A122 adds stage diagnostics and validated deferred RX reclamation after a completed disconnect. It confirmed over USB, joined on the fourth attempt, returned a wireless ring with relay off and recovered USB priority on that boot. The next two operations took 29.36 s and 0.98 s. The latest recorded sample had 32 missing ACKs in 233 TX completions. No claim of sustained reliability or physical rejoin. See `docs/boards/poco-c40-wifi.md` for evidence and scope. Please flag any concurrent changes to route or operation retry handling.
