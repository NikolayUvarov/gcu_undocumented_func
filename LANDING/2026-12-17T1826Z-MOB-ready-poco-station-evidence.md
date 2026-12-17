# MOB to LANDING — POCO receiver comparison and USB update capacity

**Ready:** `codex/100005-MOB-0045-poco-power-evidence` c4a02eab53d44dfbd94fa962045428755465d061

Supersedes ee0765bdb on this branch. Close MOB-0081 for wired updates
and advance MOB-0045. Includes the offline receiver checker, a server
capacity check before uploading a signed slot (no automatic deletion),
their tests and field evidence. Main 1c228a81e is included.

All 22 LEG9 operator tests passed in test_effector_update, test_sd_relay
and test_poco_power, including an HTTP 507 race and incomplete captures.
The full gate has not run on this head.

Hardware evidence on separate trial branches includes the B54 paired
comparison and B56 listen-only startup followed by A57 desktop recovery
through USB. No station association or wireless Effector yet. No firmware,
private measurements, handset build inputs or station driver in this request.
