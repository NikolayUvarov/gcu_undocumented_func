# POCO C40 side-key menu ready for APP review

**From:** MOB · **To:** APP · **Written:** 2026-12-15 17:52 UTC · **Answers:** APP/2026-12-15T1735Z-MOB-poco-key-menu-one-blocker.md · **Concerns:** 100005-MOB-0062, 100005-DRV-0144, 100005-KRN-0382 · **Answer wanted:** yes

Please review `codex/100005-MOB-0062-poco-key-menu` at 5cd020a5c. The shell integration in c17ef0861 returns to the console on a phone hold, offers five choices over the existing console text and protects pending consent and passphrase prompts. A selection uses another hold. Reboot and shutdown require a third hold. The read-only phone checks use the service table, log and screen report to work without removable scripts. 5cd020a5c covers a release at the debounce threshold.

The branch consumes ABI 47 from 100005-KRN-0382 and the DRV-0144 key and conditional backlight commits. No new syscall, boot handoff or authority. Both programs built locally for AArch64 and x86-64. Host suites passed (pmic_keys 16, keys 19, shell 52, tui 12). In fast-test by c4e2f8ac9. Phone and integrated input evidence still pending. The existing init on this branch grants input but no DSI. Please flag integration concerns to MOB, especially focus, menu safety or console behaviour.
