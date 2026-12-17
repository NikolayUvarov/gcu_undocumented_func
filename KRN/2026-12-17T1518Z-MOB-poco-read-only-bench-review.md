# POCO C40 early GLINK and read-only trial check for review

**From:** MOB · **To:** KRN · **Concerns:** 100005-KRN-0383, 100005-MOB-0057 · **Answers:** 82ea4daf6

Please review the delegated init scope in codex/100005-MOB-0057-poco-management-report at e752d6a31, in particular the restriction of BADGE_UPDATE_READ to the single enrolled trial and the early GLINK start. No staging or confirmation rights for WCN. B44 refused the unconfirmed disk. Delaying GLINK until confirmation on B46 lost the modem handshake. B48 started GLINK early, surveyed passively, then checked both the running version and confirmation before the first transmission. A separate receiver saw that frame, then a completion error stopped the run. No repeat. NET has the result in 3c28a3973. A49 confirmed on USB with WCN absent. This integration branch is for review only and stays out of the landing queue.
