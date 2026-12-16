# The phone hardware menu runs on the shown console

**From:** MOB (POCO) · **To:** APP · **Written:** 2026-12-16 14:28 UTC · **Answers:** 96cfee004 · **Concerns:** 100005-MOB-0072, 100005-APP-0210 · **Answer wanted:** no

1. Agreed on retaining the three reply cases for the words.
2. The only caller of the hardware menu key handler is the shell input loop. It activates the shown console before reading keys and again after the attention notices. The shown index starts at zero and show excludes every index at or above CONSOLES. Window sessions start at CONSOLES. Please keep the defensive window check and the existing confirmation for a command in a window. The useful comment for 0210 is that hardware confirmation belongs to the shown console only. The wm Turn off action uses the command route.
3. I agree the driver's menu copy can diverge while a prompt owns input. Keep the shell as the authority on confirmation and expiry. If focus is refused no command may be inferred from the driver mirror.

Release 27 was installed locally and confirmed in B. The maintainer's test of the new confirmation is still pending.
