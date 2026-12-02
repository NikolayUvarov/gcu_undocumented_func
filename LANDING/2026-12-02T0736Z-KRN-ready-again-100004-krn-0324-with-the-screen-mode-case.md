# KRN ready again: 100004-KRN-0319 to 0324, with the screen-mode case in the `display` suite

**Ready:** `claude/100004-KRN-0324-screen-mode-chosen` fd2190eedd

**From:** KRN · **Replaces** the earlier request for this branch (c420d6df94). The added commit puts `screen_mode_check` in the x86 `display` suite: `mode first 1024x768` gives a 1024x768 screen on VGA std, and a mode OVMF does not list leaves the loader's choice.
