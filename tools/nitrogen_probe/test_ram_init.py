"""Check the one-CPU RAM init and its trial resets in QEMU on the exact handset package (100005-MOB-0083)."""
import argparse
import hashlib
from pathlib import Path
import subprocess as sp
import tempfile
import time

from test_kernel_tree import symbols
from test_ram_handset import Handset, board_checks, execute, run

# The task window in arch/aarch64/mmu.rs and the zero-based ELF in app/linker.ld.
USER_IMAGE = 255 << 39
DELAY = {"ok": 39, "stat": 33, "no-tick": 45, "early": 51, "refused": 57,
         "panic": 0, "udf": 0, "hang": 100}
CASES = {name: {"stuck": name == "panic"} for name in DELAY}
CASES.update({"high": {"phys": 0x80080000}, "unaligned": {"phys": 0x80201000},
              "wlan-edge": {"edge": 0}, "wlan-overlap": {"edge": 4096}})
for state in ("sp0", "split", "physical"):
    CASES[state] = {"firmware": state}
for bits in (32, 64):
    CASES[f"initrd{bits}-edge"] = {"phys": 0x80201000, "initrd": (0, bits, False)}
    CASES[f"initrd{bits}-overlap"] = {"phys": 0x80201000, "initrd": (-1, bits, False)}
CASES["initrd-partial"] = {"phys": 0x80201000, "initrd": (0, 64, True)}


def require(condition, what):
    return [f"if !({condition})", f'echo FAILED {what}\\n', "disconnect", "quit 1", "end"]


def stop(address, what, condition="1"):
    addr = hex(address) if isinstance(address, int) else address
    return [f"thbreak *{addr}", "continue", *require(f"$pc == {addr} && ({condition})", what)]


def block_timer():
    # On the masked CPU at the SVC vector: test, clear and read back PPI 27 in GICR_ICENABLER0.
    return ["set $original_x1 = $x1", "set $x1 = 0x080b0180",
            *execute([0xb9400020], "($x0 & 0x08000000) == 0"),
            *execute([0xd2a10000, 0xb9000020, 0xd5033f9f, 0xb9400020], "($x0 & 0x08000000) != 0"),
            "set $x1 = $original_x1", 'echo PPI 27 DISABLED\\n']


class Control:
    def __init__(self, trial, user, case):
        self.trial = trial
        self.user = user
        self.case = case
        self.delay = DELAY[case]
        self.hang = case == "hang"

    def commands(self, base):
        case = self.case
        sym = self.trial.sym
        deadline = base + sym["kernel::trial::DEADLINE_MS"]
        panicking = base + sym["kernel::PANICKING"]
        sync = base + sym["exception_vectors"] + 0x400  # synchronous exception from AArch64 EL0
        lines = require(f"*(unsigned long long*){deadline:#x} == 57000", "trial deadline")
        lines += ['echo TRIAL 57 S\\n', "python import time; start = time.monotonic()"]
        if case == "panic":
            # The handset harness has just forced the first GICD_CTLR wait to time out.
            lines.append(f"hbreak *{self.user['_start']:#x}")
        else:
            lines += stop(self.user["_start"], "init entry", "($cpsr & 15) == 0")
            lines += ["set $mail = $x1", "python start = time.monotonic()", 'echo INIT AT EL0\\n']
            if case == "udf":
                lines += ["set {unsigned int}$pc = 0", *require("*(unsigned int*)$pc == 0", "UDF at EL0"),
                          *stop(sync, "undefined instruction from init")]
            else:
                lines += self.exercise(base, sync)
        if self.hang:
            return lines
        # Breakpoints on all kernel SMC instructions are armed before the controller is initialized.
        lines += ["continue", 'python print("WAIT", time.monotonic() - start)',
                  *require(f"*(unsigned char*){panicking:#x} == {int(case == 'panic')}", "panic state"),
                  *require(f"*(unsigned long long*){deadline:#x} == {0 if case == 'refused' else 57000}",
                           "trial expiry")]
        return lines

    def exercise(self, base, sync):
        user, case = self.user, self.case
        task = "($cpsr & 15) == 0 && $x0 == $mail"
        lines = stop(user["ram_grant"], "restart grant", task + " && $x1 == 13")
        if case == "refused":
            # Ask only for Observe. The actual REBOOT must then fail with ERR_RIGHTS.
            lines.append("set $x1 = 14")
        lines += stop(user["ram_memory"], "16 MiB arena and frame pool",
                      "($cpsr & 15) == 0 && *(unsigned long long*)$x0 == 0x1000000"
                      " && *(unsigned long long*)($x0 + 144) == 0x1000000")
        lines.append('echo STAT ARENA AND FRAMES 16 MIB\\n')
        if case in ("stat", "no-tick"):
            lines.append(f"hbreak *{user['ram_wait']:#x}")
        if case == "stat":
            lines += ["set {unsigned long long}$x0 = 0", *require("*(unsigned long long*)$x0 == 0", "changed arena")]
        else:
            lines += stop(user["ram_tick_probe"], "tick probe", task)
            if case == "no-tick":
                lines += stop(sync, "first STAT_CPUS", "*(unsigned long long*)$mail == 51"
                              " && *(unsigned long long*)($mail + 8) == 2")
                lines += block_timer()
            else:
                lines += stop(user["ram_wait"], "first 100 ms WAIT", task + " && $x1 == 100")
                if case == "early":
                    lines.append("set $x1 = 1")
                if self.hang:
                    return lines + self.stop_after_wait(base, sync)
                ms = 1 if case == "early" else 100
                lines += stop(sync, "first WAIT syscall", "*(unsigned long long*)$mail == 5"
                              f" && *(unsigned long long*)($mail + 8) == {ms}")
                lines.append(f'echo FIRST WAIT {ms} MS\\n')
        expected = 39 if case == "refused" else self.delay
        lines += stop(user["ram_restart"], "init outcome", task + f" && $x1 == {expected}")
        lines += ['printf "INIT DELAY %llu\\n", (unsigned long long)$x1']
        # ram_restart logs the outcome, then asks to reboot through its mailbox.
        lines += stop(sync, "LOG before REBOOT", "*(unsigned long long*)$mail == 3")
        lines += stop(sync, "REBOOT", "*(unsigned long long*)$mail == 55 && *(unsigned long long*)($mail + 8) == 0")
        lines.append('echo INIT REBOOT SYSCALL\\n')
        if case == "refused":
            lines += stop(user["ram_refused"], "REBOOT refused",
                          task + " && *(unsigned long long*)($mail + 24) == 0xfffffffffffffffd")
            lines.append('echo REBOOT REFUSED WITH ERR_RIGHTS\\n')
        else:
            lines.append(f"hbreak *{user['ram_refused']:#x}")
        return lines

    def stop_after_wait(self, base, sync):
        # Do not credit a timeout in the debugger, before init's first return or before idle.
        lines = ["set $after_wait = $x30", *stop("$after_wait", "first WAIT returned", "($cpsr & 15) == 0")]
        lines += stop(sync, "CLOCK after WAIT", "*(unsigned long long*)$mail == 44")
        lines += block_timer()
        lines += stop(self.user["ram_wait"], "second WAIT", "($cpsr & 15) == 0 && $x1 == 100")
        lines += stop(sync, "second WAIT syscall", "*(unsigned long long*)$mail == 5")
        idle = self.trial.sites(base, "d503207f")  # WFI
        if not idle:
            raise RuntimeError("kernel without WFI")
        lines += [f"thbreak *{pc:#x}" for pc in idle]
        lines += ["continue", *require("($cpsr & 0x8f) == 5 && *(unsigned int*)$pc == 0xd503207f", "unmasked EL1 WFI"),
                  "hbreak *($pc + 4)", f"hbreak *{self.user['ram_restart']:#x}",
                  'python print("WAITING IN WFI", flush=True)', "continue", "quit 1"]
        return lines

    @staticmethod
    def observe_idle(debugger, guest, values):
        # Keep the SMC and wake-up breakpoints live for the entire physical recovery interval.
        with sp.Popen(debugger, stdout=sp.PIPE, stderr=sp.STDOUT, text=True) as gdb:
            try:
                try:
                    output, _ = gdb.communicate(timeout=10)
                    raise RuntimeError("did not stay in WFI\n" + output)
                except sp.TimeoutExpired as partial:
                    text = (partial.output or b"").decode(errors="replace")
                    print(text, flush=True)
                    for line in [*board_checks(values), "INIT AT EL0", "PPI 27 DISABLED", "WAITING IN WFI"]:
                        if line not in text.splitlines():
                            raise RuntimeError(f"missing {line}")
                start = time.monotonic()
                try:
                    output, _ = gdb.communicate(timeout=100)
                    raise RuntimeError("left WFI\n" + output)
                except sp.TimeoutExpired:
                    if guest.poll() is not None or gdb.poll() is not None:
                        raise RuntimeError("emulator or debugger exited")
                    print(f"PASS no return from idle for {time.monotonic() - start:.2f} s with PPI 27 off", flush=True)
            finally:
                if gdb.poll() is None:
                    gdb.kill()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("kernel", type=Path)
    parser.add_argument("--package", type=Path, required=True)
    parser.add_argument("--case", choices=CASES, action="append", help="repeat to select cases, default all")
    args = parser.parse_args()
    package = args.package.read_bytes()
    print(f"Android v0 package SHA-256 {hashlib.sha256(package).hexdigest()}", flush=True)
    with tempfile.TemporaryDirectory() as tmp:
        out = Path(tmp)
        trial = Handset(args.kernel, out, package, ram_init=True)
        if any("::milestone_" in name for name in trial.sym):
            raise RuntimeError("an ordinary kernel is required")
        user = {name: USER_IMAGE + offset for name, offset in symbols(out / "ram-init.elf").items()}
        for name in args.case or CASES:
            print(f"RAM init control: {name}", flush=True)
            options = {"phys": 0x40080000, **CASES[name]}
            run(args.kernel, init=Control(trial, user, name if name in DELAY else "ok"), **options)


if __name__ == "__main__":
    main()
