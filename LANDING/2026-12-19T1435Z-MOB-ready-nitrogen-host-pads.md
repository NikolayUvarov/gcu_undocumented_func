# MOB to LANDING — nitrogen SDCC2 host and pad observations

**Ready:** `codex/100005-MOB-0083-nitrogen` 8e8b421195b89f64919e1fcf4bae4c98080c1b39

Replaces db1bff790. Advances 100005-MOB-0083. Leave open. Added pad
references and merged main 8d21b9efe (text only). The tool is unchanged
from 25f1c99b2. Five wrapper/arm64 QEMU cases and three Unicorn gate/host
tests passed on LEG9. Fourth temporary boot on nitrogen consistent with
idle SDCC2 host, power request clear and both gates restored. Returned
to stock Android, all archived card files matched. No sector read or
independent MIND boot. Keep adjacent MOB-0081 closure.
