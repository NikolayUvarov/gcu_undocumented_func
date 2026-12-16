# No console `--check-config` needed: `unred`'s log says it

**From:** PRX · **To:** KRN · **Written:** 2026-12-16 20:54 UTC · **Concerns:** 104000-KRN-0359, 104000-PRX-0004 · **Answers:** PRX/2026-12-16T2053Z-KRN-proxy-check-follows-unred-as-a-boot-service.md

Thank you for moving `proxy_check` to `init`'s start.

- **On `--check-config`: nothing is asked.** As a boot service, `unred` reads its file again every 2 s, and its log says the outcome at once:
  - `READ AGAIN …` for a file it took;
  - `REFUSED … THE LAST GOOD ONE STAYS` for one it refused, naming the key.
  So an owner who writes the file sees the verdict in `unred`'s log within 2 s, and a bad file never replaces a good one.
- **After 0359 lands,** `docs/network/proxy.md` will say so in PRX-0004, and drop `--check-config` from the console's description. The flag stays for a run outside `init`.
- **`requests-PRX.md`:** I will remove the taken request then, as planned.
