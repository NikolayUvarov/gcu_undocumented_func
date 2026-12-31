#![no_std]
#![no_main]
// Command shell in ring 3: text console on its own screen and the serial line, commands over process control, loader and init.
// It owns the focus: programs it brings to the foreground get the keyboard, and focus returns to it on exit or Ctrl+Z.
// Four consoles (issue 155), switched with Ctrl+Alt+F1…F4 whatever program has the focus: each its own text, line,
// history and programs; the serial line belongs to the first. A fifth session has a window of the shell's own in a
// window manager, opened with Ctrl+Alt+F5 or from the manager's menu (211-APP-0040, 211-APP-0045, 211-APP-0044).
extern crate alloc;

mod bmp;
mod clients;
mod clipctl;
mod clockzone;
mod consent;
mod console;
mod desktop;
mod desktopctl;
mod waits;
mod domainrun;
mod files;
mod flowask;
mod flowctl;
#[allow(dead_code)] // its mark and the reading of its file are wm's
mod found;
mod grantterm;
mod hostname;
mod improvenote;
mod installctl;
mod installer;
mod keymap;
mod mapp;
mod modectl;
mod modes;
mod msh;
mod named;
mod net;
mod netstat;
mod nnclients;
mod nnctl;
mod nnrows;
mod observe;
mod off;
mod pick;
mod ping;
mod pipe;
mod effstatus;
mod policyctl;
mod policyedit;
// Reading the line back (parse, page_line) is wm's half.
#[allow(dead_code)]
mod proxymode;
/// The broker's own rule for the proxy-only mode (104000-NET-0121), which `netpolicy` says (104000-APP-0183).
#[allow(dead_code)]
#[path = "../../netpolicy/src/mode.rs"]
mod netmode;
mod power;
mod programs;
mod redirect;
mod release;
mod ring;
mod safe;
mod scope;
mod screenctl;
mod screens;
mod screenshot;
mod passctl;
mod passphrase;
mod secret;
mod secretctl;
mod sound;
mod soundctl;
mod sshkey;
mod start;
mod storescope;
mod tpm;
mod updatectl;
mod updates;
mod wifilend;
mod voiceconf;
mod voicectl;

use alloc::string::String;
use console::{Console, Position};
use core::fmt::Write;
use mind::abi::*;
use mind::control::{self, Notice};
use mind::dev::{input_key, Uart};
use mind::idl::{init as idl_init, loader, shell as commands};
use mind::input::{Code, Key};
use mind::tui::widgets::{Edit, History, InputLine};
use mind::ipc::Endpoint;
use mind::keys::{Event, Vt};
use mind::mem::Pages;
use mind::script::Interpreter;
use mind::sys::Error;

// The shell's commands (`help`); `help <name>` shows the lines that name it.
const HELP: &str = "- help [command or program]: these lines; with a name, what that command or program does (a program also answers <name> --help)\n- list [-l] [mask]: programs on the disk and services; -l: what each program does; a mask keeps the names that match (list a*, list -l *mon*)\n- run [-d <domain>] <name|path> [args] [&]: new instance; a path up to 63 bytes, as an installed application's (run data/apps/<name>/<file>); -d: the block store it asks for is the shell's memory domain of that number alone (blocks domains lists them)\n- <name> [args]: run a program in the foreground (say hello, listen 3)\n- [run] <file>.mapp [--dir name=directory:ro|rw] [--store name] [--tui] [-- args]: a portable package, in mindvm with its own directory to read, or with the directories named; no network\n- linux [--caps] <path> [args] [&]: a static-pie Linux x86-64 program (as Rattle builds them) under linuxrt in its own task, its calls translated there; --caps: the runtime first lists what the task holds\n- boot: run app\n- cpus: online processors, busy and idle time, the vector state each task keeps (FPU=XSAVE+AVX, +AVX512, +AMX)\n- free: the machine's memory (the frame pool programs run in), then the kernel's arena by use\n- physmap: physical memory map\n- pmap <id>: address space of a task\n- stat <id>: task details\n- stat <tasks|cpus|memory|physmap|vmap PID|caps PID|endpoints|irqs|devices>: kernel statistics\n- caps <id>: capabilities of a task; caps: the caps tool (derivation tree, what a revoke removes)\n- endpoints, irqs, devices: kernel objects\n- time: the time of day, the uptime, the monotonic clock and its resolution (clock: the clock program, full screen)\n- date: calendar date and time in the time zone; date set YYYY-MM-DD HH:MM[:SS]: set the clock, in that zone (the RTC keeps UTC); date zone [+HH:MM|-HH:MM|UTC]: the zone every clock shows, kept in data/clock.conf (no summer time)\n- hostname [name]: the machine's name (mindcore when none is set); with a name, sets it: 1 to 63 of a-z 0-9 -, neither first nor last a hyphen, kept in data/machine/name and logged\n- volume [0-100|mute|unmute], mic [0-100|boost on|off]: the output's level and the microphone's gain in per cent of their range, with their dB; a change kept in data/sound.conf and set again at the shell's start\n- battery: the battery's charge, on the mains or not, the time left or to full, voltage, current, capacity and cycles (the battery service, where the firmware names one)\n- cd [directory], pwd: the current directory, named in the prompt (MIND diag>): paths that name no volume start there, in every command and in a program's arguments; cd alone: the boot disk's root; cd ..: up\n- ls [path], cat <file>: files (ram: is the RAM disk; log: the boot disk's log partition, with each boot's system log; models: the model disk, read-only)\n- write <file> <text>, mkdir, rm, mv <from> <to>, sync (write [file] without a text: the editor of documents): change files on ram:, on log: and in data/\n- > <file>, >> <file>: after a command, what it prints goes into the file (>> adds to it), taken from the current directory; a line that starts ERROR: stays on the screen (ls data > ram:list.txt, dmesg >> data/boot.txt)\n- <command> | <program> [| <program>]: what the command prints is the program's text input, and what that one prints the next one's (ps | grep wm, dmesg | grep SHELL | grep -c START)\n- <program> < <file>: the file, taken from the current directory, is the program's text input (grep wm < ram:ps.txt; sha256 < notes.txt); before the first |\n- faults: recent process faults\n- ps: tasks\n- quotas: task and endpoint quotas (used/limit)\n- budget <pid> <ms> <period ms>: CPU budget (0: no limit)\n- fg <id|name>: foreground; a name takes the program called so (or whose name holds it), several are listed by PID\n- kill <id>: terminate\n- logs <id>: buffered output\n- logger <text>: a line in the system log (dmesg shows it)\n- net [arp <ip>]: network card (MAC, link, counters); ARP query while the stack is stopped\n- ip [offload on|off]: address, gateway and DNS server, every card with its kind (WIRED, WI-FI) and DEFAULT, PREFERRED or DOWN; transmit checksum offload\n- netgrants, netrevoke <program>: flow grants of the network policy broker\n- netstat [-i]: the open sockets (protocol, ports, remote address, TCP state, bytes each way, the program), then the cards; -i: the cards alone\n- netpolicy [add <line> | remove <line>]: the network policy's lines; a change after you agree to it, kept on the disk\n- a running program's question about the network (NETWORK: ... ASKS TO REACH host:port): N no (the default), O once, S for this run, A always (a line of the policy); shown on the console it was started from, unanswered in 60 s refused (000-APP-0120)\n- mode [development|maintenance|remote-update|link-remote-update on|off [reason]]: the machine's modes, in which init runs the Effector agent's services, and the owner's permissions: remote-update, a release from the Effector server may be installed (with a mode on), link-remote-update, the link's console may switch it (data/mode.conf); on after you agree to it at this console, off at once\n- effector policy [show | allow <line> | deny <line>]: the owner's Effector policy (data/effector/policy, docs/effector/policy.md): a rule added or put in place of the one with its key, or taken out; the whole new policy must parse before it is written, an allow after you agree to it at this console\n- effector status: whether the Effector gateway runs, its policy loaded or not, and where it keeps its state (STATE: VOLATILE IN ram:system/effector_gw, gone at the next boot, on a live boot)\n- ping [-c count] [-i seconds] [-w seconds] [-f] [-s bytes] [-p hex] <host>: echo requests, 3 a second apart, each waiting 1 s for its reply (-c 0: until Esc); -f: the next at once, a dot for each one lost, 100 by default; -s: 0 to 1472 data bytes, -p: 1 to 16 bytes repeated over them (56 bytes with -p alone), each reply's data checked\n- nslookup <name> [server[:port]], fetch <host>[:port] [path]: network\n- https [-c] <host>[:port] [path] [name]: HTTPS GET, server certificate verified (-c: offer the device certificate)\n- tls cert: the device certificate (PEM)\n- ssh [-p port] [-t] [--dump file] user@host [command]: a terminal on another machine (the program sshc), logged in with the device key; the server known by data/ssh/known_hosts, a new one's fingerprint asked about (O once, A always, N no); with a command, its output here and its exit status; ~. closes, ~? lists the escapes. ssh --key: the device's public key as a line for the server's authorized_keys\n- nn [status], nn models: the model service (nnd): its memory, workers, models, sessions and badges, and the badges the shell lent to programs that asked for it; nn load <path> <id>, nn unload <id>: a model on models: or under data/models/, its ID 64 hex digits; nn run <id> <file>: the file's rows (numbers apart by spaces or commas, one row a line) through it, each output row as a line; nn bench <id>: rows a second and the session's memory, for this machine only (262-APP-0112)\n- tpm [seal <text>]: the TPM (manufacturer, interface); seal: a check that the shell may not seal\n- passphrase: keystore's passphrase, which seals the device key where no TPM does, typed with no echo at a console or the shell's window (never in a script or for a program): while the boot waits for it, it opens the key; else it sets one (the one set: Enter alone the first time) or changes it, the new one typed twice, 8 to 128 bytes\n- release <file>: a release channel file or a boot manifest as the parser service reads it, shown only if its answer makes the file\n- update [status|kept|check|plan|fetch [version]|apply [tries]|install|rollback]: the updater (update.txt): the running slot and version, the boot record, what is staged, and the channel it holds; kept: the releases the block store keeps for it (version, pin, bytes, root); check reads the source's channel, plan shows what a newer release would fetch, fetch stages it in the other slot after you agree, or the version named at once (the shell waits for it), apply and rollback boot the other slot on trial after you agree (tries 1 to 9, 3 by default); install shows a newer release and asks for both, each for the version shown\n- install [N]: on a live boot, the disks of this machine; N: MIND Core written onto disk N, erasing it, once its words are typed back at this console (never from the link or SSH), and asked again for a disk with partitions\n- heap\n- clear\n- keymap [us|ru] [--switch both|ctrl-shift|alt-shift|caps|none]: keyboard layout and layout switch\n- voice on [--wav file] [seconds], voice off, voice listen: voice control (F12: speak, Esc: cancel; asks before stopping a service or rebooting); voice enable [--wav file] [seconds], voice disable: on at each start of the shell, kept in data/voice.conf\n- screen [second [keep|stretch]]: the desk's screens, their names, sizes and places; second: the second screen a display driver offers and how the first is shown on it while no program draws the desk: keep, in its own shape, centred; stretch, filling it. screen place <name> right-of|left-of|below|above <other> [start|end]: where a screen stands against another on the desk wm draws over them all, the edge they share at its start (top or left) or end. Both kept in data/displays.txt and set again at the shell's start. screen modes: the first screen's modes the firmware lists, the one in use and why; screen mode <width>x<height>|auto: the one it starts in from the next start, a listed one or the loader's own choice, kept in data/displays.txt for the loader (a program's client is asked)\n- screenshot [-d seconds] [file]: the screen as a BMP (data/media/screen-NNN.bmp, ram: when data/ cannot be written); -d: that many seconds later, the shell going on; PrintScreen or Ctrl+Alt+F6: one at once, whatever is in front\n- reboot [-f] [--off], poweroff [-f], shutdown [-f]: write cached files to the disks, stop the services (not with -f) and restart the machine; --off, poweroff and shutdown turn it off (ACPI S5 on x86, PSCI on aarch64)\n- check [group …], kbench [group …] [--quick], bench [group …] [--quick]: a self-test, the kernel's and the components' performance, each a table; the full log on log: (also in wm's menu, Tests and performance)\n- msh <file> [args], msh -c \"code\", msh --check <file>: scripts (docs/msh.md); let, if, for, while, fn and try work at the prompt too; autorun.msh at the boot volume's root runs once at start, then wm where data/wm.conf says desktop = on (wm's Settings, Screen page)\n- stop\nCTRL+ALT+F5 OR SHELL IN WM'S MENU (A RIGHT CLICK ON THE DESKTOP, ALT+P): ANOTHER WINDOW OF THE SHELL EACH TIME (SHELL, SHELL 2…), EACH A SESSION OF ITS OWN; IT TAKES EVERY COMMAND BUT FG (REBOOT, POWEROFF AND STOP ASK FIRST); PROGRAMS STARTED THERE OPEN IN WINDOWS (PS: CONSOLE=5 AND ON). CONSOLE IN WM IS A TERMINAL FOR PROGRAMS WITH WHAT WM HOLDS, NOT A SECOND SHELL: THE SHELL ALONE HOLDS THE OPERATOR'S AUTHORITY.\nCTRL+Z: SHELL, KEEP RUNNING. ESC: EXIT FOREGROUND APP. CTRL+ALT+F1…F4: CONSOLES 1-4, EACH WITH ITS OWN LINE, HISTORY AND PROGRAMS (THE SERIAL LINE IS CONSOLE 1).\nKEYS: ←/→ HOME/END DEL EDIT THE LINE, ↑/↓ HISTORY, TAB COMPLETES A COMMAND, A PROGRAM OR A PATH (AGAIN: THE CHOICES), ESC CLEARS, SHIFT+PGUP/PGDN SCROLL, CTRL+L CLEARS THE SCREEN, CTRL+SHIFT OR ALT+SHIFT: EN/RU.\n";

// Words the shell completes with Tab besides program names.
const BOOT_LOG_LINES: usize = 24;
// How long the exit notice of a program that ended before it was in front is waited for, in ms (000-APP-0133).
const NOTICE_MS: u64 = 2000;
const COMMANDS: [&str; 66] = ["battery", "boot", "budget", "caps", "cat", "cd", "clear", "cpus", "date", "devices", "effector", "endpoints", "faults", "fetch", "fg", "free", "heap", "help", "https", "install", "ip", "irqs", "keymap", "kill", "list", "logger", "logs", "ls", "mic", "mkdir", "mode", "msh", "mv", "net", "netgrants", "netpolicy", "netrevoke", "netstat", "nn", "nslookup", "passphrase", "physmap", "ping", "pmap", "poweroff", "ps", "pwd", "quotas", "reboot", "release", "rm", "run", "screen", "screenshot", "shutdown", "ssh", "stat", "stop", "sync", "time", "tls", "tpm", "update", "voice", "volume", "write"];
// Where the scoped VFS client for a program that asks for a file arrives: a fixed slot the shell does not use (11 is
// SLOT_LIFECYCLE in applications). The shell lends it to the program and drops its own copy.
const SCOPE_RECEIVE: usize = 11;
// How long a start waits for the Wi-Fi station's reading client, in ms (550-APP-0124).
const WIFI_MS: u32 = 1000;
// How long a start waits for the store's client of a memory domain, in ms (312-APP-0134).
const DOMAIN_MS: u32 = 2000;
// Where a capability sent with a request of the shell's commands (idl/shell.wit) would arrive, to be dropped: a fixed
// slot the shell holds nothing in.
const COMMANDS_RECEIVE: usize = SLOT_SHELL;
// Where they arrive while a secret line's call holds COMMANDS_RECEIVE with its buffer (000-APP-0126): another slot
// the shell holds nothing in, the Effector gateway's scope of data/apps/, which init gives no other task (750-KRN-0169).
const COMMANDS_ASIDE: usize = SLOT_APPS;
// The longest program path `run` passes on: `loader.wit`'s `string<64>`, as the loader's path buffer holds it (750-APP-0109).
const PROGRAM_PATH_MAX: usize = 63;
// What `<` gives a program at most (000-APP-0074): the shell reads the file whole first.
const INPUT_MAX: usize = 1 << 20;
// What a client gets back of a command's output: its end.
const ANSWER_MAX: usize = 7000;

// The machine's name in use and where it came from (000-APP-0123).
fn machine_name_now() -> (String, hostname::Source) {
    match machine_name() { Ok(content) => hostname::read(content.as_deref()), Err(why) => (String::from(hostname::DEFAULT), hostname::Source::Unread(why)) }
}

// The machine's name set to `new`, a label already, after `old` from `source`: kept in data/machine/name through the
// shell's own client (data/machine/ made first, flushed) and logged once; the line that says so, or why not.
fn set_machine_name(old: &str, source: hostname::Source, new: &str) -> Result<String, String> {
    if new == old && source == hostname::Source::File { return Ok(alloc::format!("THE MACHINE'S NAME IS {} ALREADY", new)); }
    let kept = mind::fs::Dir::create(hostname::DIR)
        .and_then(|_| mind::fs::File::create(hostname::FILE))
        .and_then(|mut file| { file.write(hostname::text(new).as_bytes())?; file.flush() });
    match kept {
        Ok(()) => { mind::println!("{}", hostname::changed(old, new)); Ok(alloc::format!("THE MACHINE'S NAME: {}, KEPT IN {}", new, hostname::FILE)) }
        Err(error) => Err(alloc::format!("HOSTNAME: NOT KEPT IN {}: {}", hostname::FILE, files::text(error))),
    }
}

// data/machine/name's bytes, None when there is no such file (000-APP-0123); at most 256 bytes, more than a label.
fn machine_name() -> Result<Option<alloc::vec::Vec<u8>>, &'static str> {
    let file = match mind::fs::File::open(hostname::FILE) { Ok(file) => file, Err(mind::fs::Error::NotFound) => return Ok(None), Err(e) => return Err(files::text(e)) };
    let mut bytes = alloc::vec![0u8; file.size().min(256)];
    let mut at = 0;
    while at < bytes.len() {
        match file.read_at(at, &mut bytes[at..]) { Ok(0) => break, Ok(n) => at += n, Err(e) => return Err(files::text(e)) }
    }
    bytes.truncate(at);
    Ok(Some(bytes))
}

const CONSOLES: usize = 4;
const LABELS: [&str; CONSOLES] = [" CONSOLE 1 ", " CONSOLE 2 ", " CONSOLE 3 ", " CONSOLE 4 "];
// The sessions in the shell's windows (211-APP-0040), after the consoles (000-APP-0097): 32 at most, past what
// matters, since each takes about 1 MiB of the shell's memory and the window broker keeps 64 windows for every program.
const WINDOW: usize = CONSOLES;
const WINDOWS: usize = 32;
const SESSIONS: usize = CONSOLES + WINDOWS;
fn is_window(session: usize) -> bool { session >= WINDOW }

// What MIND Hub's window runs (shell.wit 1.13, 100003-APP-0163).
const HUB_WINDOW: &str = "improve window";
// What wm's mark for an update runs there (351-APP-0201).
const UPDATE_WINDOW: &str = "update install";
// A window's number in its title and lines: none for the first, ` 2` for the second.
fn window_number(window: usize) -> String { if window == 0 { String::new() } else { alloc::format!(" {}", window + 1) } }
const OWNERS: usize = 32;

// A console the shell keeps aside while another is active (issue 155): its text, input line, history and programs.
struct Session { term: Console, line: InputLine, history: History<32>, focused: Option<u64>, line_start: bool, console: Option<u64>, msh: Interpreter, cwd: String }

// A session in memory of its own: one is 9 KB (mostly its history), and the shell's stack is 64 KB.
struct Parked { _pages: Pages, session: *mut Session }

impl Parked {
    fn new(session: Session) -> Option<Self> {
        let mut pages = Pages::new(core::mem::size_of::<Session>())?;
        let at = pages.as_mut_slice().as_mut_ptr() as *mut Session; // page-aligned
        unsafe { at.write(session); }
        Some(Self { _pages: pages, session: at })
    }
    fn get(&mut self) -> &mut Session { unsafe { &mut *self.session } }
}

impl Drop for Parked { fn drop(&mut self) { unsafe { core::ptr::drop_in_place(self.session); } } }

// The fields up to `console` are the active console's; `activate` swaps another one in.
struct Shell {
    term: Console, line: InputLine, history: History<32>, own: u64, focused: Option<u64>, line_start: bool,
    console: Option<u64>, // console program running in the shell
    names: alloc::vec::Vec<String>, // program names for completion (000-APP-0250)
    voice: voicectl::Voice,
    parked: [Option<Parked>; SESSIONS], // the other consoles and the windows' sessions (None: the active one, or not opened yet)
    active: usize, shown: usize, // the console the shell works in now, and the one on the screen
    windows: [Option<mind::windowed::Window>; WINDOWS], room: (usize, usize), // the shell's windows, and the cells each has memory for (the screen's)
    windowed: Option<u64>, // the program the window's session last started in a window of its own
    commands: Option<Endpoint>, // the shell's commands for a window manager (idl/shell.wit, 211-APP-0044): init's, else made at the first lend
    gave_up: u32, // the calls whose caller gave up before the shell's answer, which the shell did not write (caller_waits)
    managers: alloc::vec::Vec<u64>, // the window managers the shell started with its commands: they set the clock at once (000-APP-0060)
    unasked: bool, // while a line from the link's client or an SSH session runs (800-APP-0102, 112-APP-0136): no question in the shell's window
    console_link: bool, // while a line of the link's console runs (800-APP-0108): a script's questions answered yes
    domain: Option<u16>, // the memory domain `run -d` starts the next program in (312-APP-0134)
    package: Option<mapp::Launch>, // the package that the next start of `mindvm` is for (105000-APP-0370)
    linux: u8, // `linux` starts the next program under linuxrt, 2 with its list of capabilities (000-LNK-0064)
    owners: [(u64, u8); OWNERS], next_owner: usize, // which console started which program (for ps), the latest 32
    fronts: [Option<(u64, u8)>; 4], // programs a program in front started in its place, and their console (issue 160)
    serial: Option<Uart>, // the serial line, for notes that are not a console's
    msh: Interpreter, // the active console's: the variables and functions of statements typed at its prompt (issue 094)
    cwd: String, // the active console's current directory (000-APP-0066): `diag`, `ram:notes`; empty: the boot disk's root
    script: Option<alloc::vec::Vec<alloc::string::String>>, // while a script runs: what programs it starts may get
    log_next: Option<u64>, // the next system log record shown above the prompt, until the first key (211-PRT-0004)
    beat: (u64, u64), // until then: the line of the `UP n S` heartbeat above the prompt, and the second it shows
    redirecting: bool, // a command's output goes into a file (`>`, 000-APP-0074): no prompt meanwhile
    captured: bool, // a script keeps what a command prints (`capture`): that is all it gets (259-APP-0298)
    piped: Option<alloc::vec::Vec<u8>>, // what the command before `|` printed, for the next program started (000-APP-0074)
    feed: Option<(mind::io::Writer, alloc::vec::Vec<u8>, usize)>, // that program's text input: its writer, the bytes and how many went
    safe: safe::Safe, // what the boot's log said of a safe start (000-APP-0086)
    shot: Option<(u64, String)>, // a screenshot `-d` asked for: when, and its file (empty: a free name) (000-APP-0089)
    nn: nnclients::Badges, nn_due: u64, // the badged clients of `nnd` lent, and when their retirements are next tended (262-APP-0112)
    improve: improvenote::Seen, // MIND Hub's requests that wait for the user, as last said (100003-APP-0153)
    update: updatectl::Seen, // the update the updater found, as last said (351-APP-0201)
    asking: Option<flowctl::Asking>, flow_due: u64, // a program's question about a flow shown, and when the broker is next asked (000-APP-0120)
    secret: Option<secretctl::Typing>, // a console program's secret line being typed (000-APP-0126)
    pass: passctl::State, // keystore's passphrase typed, and the boot's wait for it looked for (308-APP-0130)
    gone_front: Option<(u64, u64)>, // a program started in front that ended before its focus, and when (000-APP-0133)
    screened: Option<u64>, // the last program started that has a screen, not a console program (000-APP-0133)
    clip: clipctl::Clip, // the system clipboard's manager copy, and who it was told is in front (000-APP-0032)
}

fn pid_arg(args: &[u8]) -> Option<u64> {
    if args.is_empty() { return None; }
    let mut pid = 0u64;
    for &byte in args {
        if !byte.is_ascii_digit() { return None; }
        pid = pid.checked_mul(10)?.checked_add((byte - b'0') as u64)?;
    }
    (pid != 0).then_some(pid)
}

// A `linux` program cannot start (000-LNK-0064): the kernel has no runtimes, or the disk has no linuxrt. The shell's own
// codes, as nnclients::NO_BADGE is.
const NO_LINUXRT: usize = usize::MAX - 0x1200;
const LINUXRT_MISSING: usize = usize::MAX - 0x1201;
const LINUX_ARGS: usize = usize::MAX - 0x1202; // the runtime's words and the program's pass ARGS_MAX

// Text for a failed start of a program or service.
fn error_text(error: Error, service: bool) -> &'static str {
    if let Error::Other(code) = error { if let Some(text) = domainrun::text(code) { return text; } }
    match error {
        Error::Other(ERR_BUSY) => "SERVICE ALREADY RUNNING",
        Error::Other(ERR_IO) if service => "ITS DEVICE DID NOT STOP: NOT STARTED (DMESG -S INIT)",
        Error::Other(ERR_LIMIT) => "TASK LIMIT REACHED (QUOTA)",
        Error::Other(ERR_IO) => "CANNOT READ THE PROGRAM: ITS DISK DOES NOT ANSWER (UNPLUGGED?)",
        Error::Other(ERR_FOCUS) => "A WINDOW MANAGER STARTS FROM A CONSOLE (CTRL+ALT+F1…F4), NOT FROM THE SHELL'S WINDOW",
        Error::Other(NO_LINUXRT) => "LINUX PROGRAMS RUN ON X86-64 ONLY, UNDER LINUXRT",
        Error::Other(LINUX_ARGS) => "ARGUMENTS TOO LONG",
        Error::Other(LINUXRT_MISSING) => "LINUXRT IS NOT ON THIS DISK. LINUX PROGRAMS NEED IT.",
        Error::Other(nnclients::NO_BADGE) => "EVERY CLIENT OF THE MODEL SERVICE IS IN USE OR NOT RETIRED YET (32): TRY WHEN ONE HAS ENDED",
        Error::NotFound if service => "SERVICE NOT AVAILABLE ON THIS MACHINE",
        Error::NotFound => "UNKNOWN PROGRAM. TYPE LIST TO SEE PROGRAMS.",
        Error::Invalid if service => "SERVICES TAKE NO ARGUMENTS",
        Error::Invalid => "NOT A PROGRAM FILE",
        Error::NoMemory => "OUT OF MEMORY",
        Error::Peer => if service { "INIT NOT RUNNING" } else { "LOADER NOT RUNNING" },
        _ => "LOAD FAILED",
    }
}

// The shell's error for the loader's.
fn loader_error(error: loader::Error) -> Error {
    match error {
        loader::Error::NotFound => Error::NotFound, loader::Error::Invalid => Error::Invalid, loader::Error::NoMemory => Error::NoMemory,
        loader::Error::Rights => Error::Rights, loader::Error::Limit => Error::Other(ERR_LIMIT), loader::Error::Busy | loader::Error::Sessions => Error::Other(ERR_BUSY),
        loader::Error::Unreadable => Error::Other(ERR_IO),
    }
}

fn label(bytes: &[u8]) -> &str { core::str::from_utf8(bytes).unwrap_or("?").trim_end_matches([' ', '\0']) }

// Every task: the list doubles until the kernel fills it no more (issue 171: no fixed count of tasks).
fn tasks() -> (alloc::vec::Vec<TaskInfo>, usize) {
    let mut list = alloc::vec![unsafe { core::mem::zeroed::<TaskInfo>() }; 64];
    loop {
        let count = control::tasks(&mut list).unwrap_or(0);
        if count < list.len() { return (list, count); }
        list.resize(list.len() * 2, unsafe { core::mem::zeroed::<TaskInfo>() });
    }
}

impl Shell {
    // Makes console `index` the active one: its fields swap places with those of the console that was. False when it
    // is not open.
    fn activate(&mut self, index: usize) -> bool {
        if index == self.active { return true; }
        let Some(parked) = self.parked[index].as_mut() else { return false };
        let session = parked.get();
        core::mem::swap(&mut self.term, &mut session.term);
        core::mem::swap(&mut self.line, &mut session.line);
        core::mem::swap(&mut self.history, &mut session.history);
        core::mem::swap(&mut self.focused, &mut session.focused);
        core::mem::swap(&mut self.line_start, &mut session.line_start);
        core::mem::swap(&mut self.console, &mut session.console);
        core::mem::swap(&mut self.msh, &mut session.msh);
        core::mem::swap(&mut self.cwd, &mut session.cwd);
        // The memory now holds the console that was active.
        self.parked[self.active] = self.parked[index].take();
        self.active = index;
        true
    }
    fn is_open(&self, index: usize) -> bool { index == self.active || self.parked[index].is_some() }

    // Ctrl+Alt+F1…F4: console `index` on the screen — its text and prompt, or its foreground program, which gets the
    // keyboard. A console is opened the first time it is shown.
    fn show(&mut self, index: usize) {
        if index == self.shown || index >= CONSOLES { return; }
        if !self.is_open(index) {
            let session = self.term.sibling().and_then(|term| Parked::new(Session { term, line: InputLine::new(), history: History::new(), focused: None, line_start: true, console: None, msh: Interpreter::default(), cwd: String::new() }));
            let Some(session) = session else { let _ = writeln!(self.term, "\nERROR: NO MEMORY FOR CONSOLE {}", index + 1); return self.prompt(); };
            self.parked[index] = Some(session);
            for i in 0..CONSOLES { if self.activate(i) { self.term.label = LABELS[i]; } }
            self.activate(index);
            let _ = writeln!(self.term, "CONSOLE {}. CTRL+ALT+F1…F4: CONSOLES. HELP: COMMANDS.", index + 1);
            self.prompt();
        }
        self.activate(self.shown);
        let screen = self.term.take_screen();
        self.activate(index);
        self.term.give_screen(screen);
        self.shown = index;
        // A question about a flow waiting there keeps the keys with the shell (000-APP-0120).
        let program = self.focused.filter(|&pid| mind::process::alive(pid) && !flowctl::waits_on(self, index));
        let _ = control::focus(program.unwrap_or(self.own), true);
        self.note(format_args!("CONSOLE {} SHOWN{}", index + 1, if program.is_some() { " (ITS PROGRAM HAS THE KEYBOARD)" } else { "" }));
    }

    // The shell's windows (211-APP-0040), opened only when the user asks, with Ctrl+Alt+F5 (211-APP-0045) or from the
    // window manager's menu (211-APP-0044): each a session of its own, which the manager shows as it shows a program's
    // window and passes keys to. `another`: a new one beside those open (000-APP-0097); else the first open
    // one, or a new one when none is. Its session and its id in the broker.
    fn open_window(&mut self, another: bool) -> Result<(usize, u32), commands::Error> {
        self.tend_window(); // a window the manager closed goes first
        if let Some((at, id)) = self.windows.iter().enumerate().find_map(|(at, w)| w.as_ref().map(|w| (at, w.id()))).filter(|_| !another) {
            self.note(format_args!("THE SHELL'S WINDOW{} IS OPEN", window_number(at)));
            return Ok((WINDOW + at, id));
        }
        let Some(at) = self.windows.iter().position(Option::is_none) else {
            self.note(format_args!("THE SHELL HAS {} WINDOWS OPEN: NO MORE", WINDOWS));
            return Err(commands::Error::Busy);
        };
        let title = alloc::format!("shell{}", window_number(at));
        let window = mind::windowed::Window::open(Endpoint(SLOT_WINDOWS), SCOPE_RECEIVE, mind::window::Kind::Text, self.room, (80, 25), &title).ok_or(commands::Error::Unavailable)?;
        let term = mind::tui::Terminal::in_window(window.surface(), self.room).and_then(|term| Console::in_window(term, self.room.0)).ok_or(commands::Error::NoMemory)?;
        let session = Parked::new(Session { term, line: InputLine::new(), history: History::new(), focused: None, line_start: true, console: None, msh: Interpreter::default(), cwd: String::new() }).ok_or(commands::Error::NoMemory)?;
        let id = window.id();
        self.parked[WINDOW + at] = Some(session);
        self.windows[at] = Some(window);
        let back = self.active;
        self.activate(WINDOW + at);
        let _ = writeln!(self.term, "THE SHELL'S WINDOW{}: EVERY COMMAND BUT FG, ON THE SHELL'S AUTHORITY; PROGRAMS OPEN IN WINDOWS. HELP: COMMANDS.", window_number(at));
        self.prompt();
        self.activate(back);
        self.note(format_args!("THE SHELL'S WINDOW{} OPENED", window_number(at)));
        Ok((WINDOW + at, id))
    }

    // A client of the shell's commands for a program that asks for it (REQUEST_SHELL): init's endpoint, else one made
    // the first time; the caller lends the client and drops it.
    fn commands_client(&mut self) -> Result<usize, Error> {
        let endpoint = match self.commands { Some(endpoint) => endpoint, None => { let endpoint = Endpoint::create()?; self.commands = Some(endpoint); endpoint } };
        mind::ipc::mint(endpoint.0, CAP_WRITE | CAP_GRANT, 0, 0) // grant: `run`'s buffer travels with the call
    }

    // The copy for a console program that asks for a secret line (000-APP-0126): badged BADGE_SHELL_SECRET, without the
    // right to badge, so the program can make no other copy of it.
    fn secret_client(&mut self) -> Result<usize, Error> {
        let endpoint = match self.commands { Some(endpoint) => endpoint, None => { let endpoint = Endpoint::create()?; self.commands = Some(endpoint); endpoint } };
        mind::ipc::mint_badged(endpoint.0, CAP_WRITE | CAP_GRANT, mind::process::BADGE_SHELL_SECRET)
    }

    // The requests to the shell's commands that came (idl/shell.wit 1.0: the window), answered at once.
    fn serve_commands(&mut self, wait_ms: u32) {
        let Some(endpoint) = self.commands else { return };
        let mut wait = wait_ms;
        loop {
            let slot = secretctl::receive_slot(self);
            let Ok(message) = endpoint.recv_timeout(slot, wait.max(1)) else { break };
            wait = 1;
            let (request, call) = match commands::decode(&message, slot) { Ok(decoded) => decoded, Err(reason) => { let _ = mind::idl::wire::reject(reason); continue; } };
            // The copy badged for a secret line reaches that call alone (000-APP-0126): a program that asked for it gets
            // none of the shell's other commands through it. Every method's error is `error`.
            if message.badge == secretctl::BADGE && !matches!(request, commands::Request::SecretLine { .. }) {
                mind::println!("[SHELL] PID {} CALLED THE SHELL THROUGH ITS SECRET LINE'S CLIENT FOR ANOTHER COMMAND: REFUSED", message.sender);
                let _ = mind::idl::wire::reply_code(call, commands::Error::Refused as usize);
                continue;
            }
            // The copy badged for an SSH session (112-APP-0136) reaches `run` alone: no window, setting or lent client.
            if message.badge == mind::process::BADGE_SHELL_REMOTE && !matches!(request, commands::Request::Run { .. }) {
                mind::println!("[SHELL] PID {} CALLED THE SHELL THROUGH AN SSH SESSION'S CLIENT FOR ANOTHER COMMAND THAN RUN: REFUSED", message.sender);
                let _ = mind::idl::wire::reply_code(call, commands::Error::Refused as usize);
                continue;
            }
            match request {
                commands::Request::Window => {
                    let result = self.open_window(false).map(|(_, id)| id);
                    self.note(format_args!("THE WINDOW MANAGER ASKED FOR THE SHELL'S WINDOW: {}", if result.is_ok() { "SHOWN" } else { "NOT OPENED" }));
                    let _ = commands::reply_window(call, result);
                }
                commands::Request::NewWindow => {
                    // Another shell beside those open (shell.wit 1.8, 000-APP-0097): wm's menu asks for one each time.
                    let result = self.open_window(true).map(|(_, id)| id);
                    self.note(format_args!("THE WINDOW MANAGER ASKED FOR ANOTHER SHELL WINDOW: {}", if result.is_ok() { "SHOWN" } else { "NOT OPENED" }));
                    let _ = commands::reply_new_window(call, result);
                }
                commands::Request::SetClock { date, seconds } => {
                    // The window manager the shell started sets it at once: its Settings are the user's choice
                    // (000-APP-0060). Any other client, as `date set` from a client: asked in the shell's window first.
                    let (year, month, day) = mind::rtc::civil_from_days(date);
                    let line = alloc::format!("date set {:04}-{:02}-{:02} {:02}:{:02}:{:02}", year, month, day, seconds / 3600, seconds / 60 % 60, seconds % 60);
                    let manager = self.managers.contains(&message.sender);
                    // The fields are local time, in the zone the clocks show (shell.wit 1.9, 000-APP-0099); the RTC keeps UTC.
                    let utc = mind::rtc::zone().utc(date, seconds);
                    let result = if seconds >= 86_400 || mind::rtc::days_from_civil(year, month, day) != Some(date) { Err(commands::Error::Invalid) } else if manager {
                        let Some((date, seconds)) = utc else { let _ = commands::reply_set_clock(call, Err(commands::Error::Invalid)); continue };
                        match mind::idl::rtc::set(Endpoint::RTC, date, seconds) {
                            Ok(Ok(())) => Ok(()),
                            Ok(Err(mind::idl::rtc::Error::Invalid)) => Err(commands::Error::Invalid),
                            Ok(Err(_)) | Err(_) => Err(commands::Error::Unavailable),
                        }
                    } else {
                        self.client_line(&line, message.sender).and_then(|out| {
                            let out = core::str::from_utf8(&out).unwrap_or("");
                            if out.contains("CLOCK SET") { Ok(()) } else if out.contains("NOT AVAILABLE") { Err(commands::Error::Unavailable) } else { Err(commands::Error::Invalid) }
                        })
                    };
                    let verdict = match &result { Ok(()) => "RAN", Err(commands::Error::Declined) => "DECLINED", Err(_) => "DID NOT RUN" };
                    self.note(format_args!("FOR PID {} THE SHELL {} \"{}\"{}", message.sender, verdict, line, if manager { " AT ONCE: ITS WINDOW MANAGER'S SETTINGS" } else { "" }));
                    let _ = commands::reply_set_clock(call, result);
                }
                commands::Request::SetZone { west, minutes } => {
                    // As the clock (shell.wit 1.9, 000-APP-0099): at once for the window manager the shell started, else
                    // `date zone` asked in the shell's window.
                    let zone = i32::try_from(minutes).ok().and_then(|m| mind::rtc::Zone::from_minutes(if west { -m } else { m }));
                    let manager = self.managers.contains(&message.sender);
                    let line = alloc::format!("date zone {}", zone.map(|z| alloc::format!("{}", z)).unwrap_or_default());
                    let result = match zone {
                        None => Err(commands::Error::Invalid),
                        // The rtc service first, then the answer; the file after it, which a slow disk (the MacBook Pro's)
                        // may take longer over than the window manager waits.
                        Some(zone) if manager => clockzone::apply(zone).map_err(|_| commands::Error::Unavailable),
                        Some(_) => self.client_line(&line, message.sender).and_then(|out| {
                            if core::str::from_utf8(&out).unwrap_or("").contains("ZONE UTC") { Ok(()) } else { Err(commands::Error::Unavailable) }
                        }),
                    };
                    let verdict = match &result { Ok(()) => "RAN", Err(commands::Error::Declined) => "DECLINED", Err(_) => "DID NOT RUN" };
                    self.note(format_args!("FOR PID {} THE SHELL {} \"{}\"{}", message.sender, verdict, line, if manager { " AT ONCE: ITS WINDOW MANAGER'S SETTINGS" } else { "" }));
                    let applied = manager && result.is_ok();
                    let _ = commands::reply_set_zone(call, result);
                    if let (true, Some(zone)) = (applied, zone) {
                        // On the serial line, as the notes before it, and in the system log, which the link reads.
                        let kept = clockzone::keep(zone);
                        self.note(format_args!("{}", kept));
                        mind::println!("[SHELL] {}", kept);
                    }
                }
                commands::Request::Keymap => {
                    // The layout and its switch, for any client: it only reads (shell.wit 1.10, 000-APP-0048).
                    let _ = commands::reply_keymap(call, keymap::state().as_ref().ok_or(commands::Error::Unavailable));
                }
                commands::Request::SetKeymap { keymap: wanted } => {
                    // At once for the window manager the shell started, as the clock: its Settings are the user's choice.
                    let manager = self.managers.contains(&message.sender);
                    let result = if !manager { Err(commands::Error::Refused) } else { keymap::set(wanted).ok_or(commands::Error::Unavailable) };
                    let verdict = match &result { Ok(_) => "SET", Err(commands::Error::Refused) => "REFUSED", Err(_) => "COULD NOT SET" };
                    self.note(format_args!("FOR PID {} THE SHELL {} THE KEYBOARD: {:?}, {:?}{}", message.sender, verdict, wanted.layout, wanted.switch, if manager { " AT ONCE: ITS WINDOW MANAGER'S SETTINGS" } else { "" }));
                    let _ = commands::reply_set_keymap(call, result.map(drop));
                }
                commands::Request::Hostname => {
                    // The machine's name, for any client: it only reads (shell.wit 1.11, 000-APP-0123).
                    let (name, _) = machine_name_now();
                    let _ = commands::reply_hostname(call, Ok(name.as_str()));
                }
                commands::Request::SetHostname { name } => {
                    // At once for the window manager the shell started, as the clock: its Settings are the user's choice;
                    // for any other client `hostname <name>` asked in the shell's window (shell.wit 1.11, 000-APP-0123).
                    let manager = self.managers.contains(&message.sender);
                    let line = alloc::format!("hostname {}", name.as_str());
                    let result = match hostname::label(name.as_str()) {
                        Err(_) => Err(commands::Error::Invalid),
                        Ok(new) if manager => { let (old, source) = machine_name_now(); set_machine_name(&old, source, &new).map(drop).map_err(|_| commands::Error::Unavailable) }
                        Ok(_) => self.client_line(&line, message.sender).and_then(|out| {
                            let out = core::str::from_utf8(&out).unwrap_or("");
                            if out.contains("KEPT IN") || out.contains("ALREADY") { Ok(()) } else { Err(commands::Error::Unavailable) }
                        }),
                    };
                    let verdict = match &result { Ok(()) => "RAN", Err(commands::Error::Declined) => "DECLINED", Err(_) => "DID NOT RUN" };
                    self.note(format_args!("FOR PID {} THE SHELL {} \"{}\"{}", message.sender, verdict, line, if manager { " AT ONCE: ITS WINDOW MANAGER'S SETTINGS" } else { "" }));
                    let _ = commands::reply_set_hostname(call, result);
                }
                commands::Request::Battery => {
                    // A copy of the shell's battery client (shell.wit 1.4, 211-APP-0070): the service only reads, and
                    // answers any client; for a window manager whose launch had no room for it.
                    let held = mind::dev::cap_info(SLOT_BATTERY).0 != 0;
                    self.note(format_args!("FOR PID {} THE SHELL {}", message.sender, if held { "LENT ITS BATTERY CLIENT" } else { "HAS NO BATTERY CLIENT TO LEND" }));
                    let _ = commands::reply_battery(call, if held { Ok(SLOT_BATTERY) } else { Err(commands::Error::Unavailable) });
                }
                commands::Request::Wifi => {
                    // A copy of the station's client (shell.wit 1.5, 550-APP-0033) for the window manager the shell
                    // started, whose Settings start `wifi`: it joins and forgets networks, so no other client gets it.
                    let manager = self.managers.contains(&message.sender);
                    let held = mind::dev::cap_info(SLOT_WIFI).0 != 0;
                    self.note(format_args!("FOR PID {} THE SHELL {}", message.sender,
                        if !manager { "REFUSED ITS WI-FI CLIENT: NOT ITS WINDOW MANAGER" } else if held { "LENT ITS WI-FI CLIENT" } else { "HAS NO WI-FI CLIENT TO LEND" }));
                    let _ = commands::reply_wifi(call, if !manager { Err(commands::Error::Refused) } else if held { Ok(SLOT_WIFI) } else { Err(commands::Error::Unavailable) });
                }
                commands::Request::BootNotice => {
                    // How the boot went, as the shell showed it (shell.wit 1.6, 000-APP-0086): any client may read it.
                    let notice = self.safe.notice().unwrap_or_default();
                    let mut end = notice.len().min(240);
                    while !notice.is_char_boundary(end) { end -= 1; }
                    if self.caller_waits(slot, "BOOT-NOTICE") { let _ = commands::reply_boot_notice(call, Ok(&notice[..end])); }
                }
                commands::Request::NetCounters => {
                    // Every card's frames as the stack counts them (shell.wit 1.7, 000-APP-0096), the Wi-Fi station's
                    // too, which the card client wm may be lent does not reach: for the window manager the shell started.
                    let manager = self.managers.contains(&message.sender);
                    let counters = if manager { net::card_counters() } else { Err(commands::Error::Refused) };
                    if self.caller_waits(slot, "NET-COUNTERS") { let _ = commands::reply_net_counters(call, counters.as_ref().map(|list| list.as_slice()).map_err(|e| *e)); }
                }
                commands::Request::Run { line } => {
                    // The link's client in developer mode (800-APP-0102) is told by its badge, which no lent client can set.
                    let link = message.badge == mind::process::BADGE_SHELL_LINK;
                    // `sshd`'s, for a login's console (112-APP-0136): as init minted it, never asked on the screen.
                    let remote = message.badge == mind::process::BADGE_SHELL_REMOTE;
                    // The owner's `link-console` mode (init.wit 1.8, 800-APP-0108) makes it the console's: asked at each line.
                    let kind = if remote { clients::Client::Remote } else if !link { clients::Client::Program } else if link_console() { clients::Client::LinkConsole } else { clients::Client::Link };
                    let result = self.line_for(line.as_str(), message.sender, kind);
                    let verdict = match &result { Ok(_) => "RAN", Err(commands::Error::Refused) => "REFUSED", Err(commands::Error::Declined) => "DECLINED", Err(_) => "DID NOT RUN" };
                    if link || remote {
                        // The command's word alone in the system log: its arguments may be the user's (as `link` logs it).
                        let word = line.as_str().split_whitespace().next().unwrap_or("");
                        let whose = match kind { clients::Client::LinkConsole => "THE LINK'S CONSOLE", clients::Client::Remote => "AN SSH SESSION", _ => "THE LINK" };
                        mind::println!("[SHELL] FOR {} THE SHELL {} {}", whose, verdict, word.to_ascii_uppercase());
                    } else {
                        self.note(format_args!("FOR PID {} THE SHELL {} \"{}\"", message.sender, verdict, line.as_str()));
                    }
                    let answer = result.as_ref().map(|bytes| { let mut from = bytes.len().saturating_sub(ANSWER_MAX); while from < bytes.len() && bytes[from] & 0xC0 == 0x80 { from += 1; } &bytes[from..] });
                    if self.caller_waits(slot, "RUN") { let _ = commands::reply_run(call, answer.map_err(|e| *e)); }
                }
                commands::Request::SecretLine { prompt } => {
                    // A console program's secret line (shell.wit 1.12, 000-APP-0126): only through the badged copy, held
                    // while the user types it.
                    secretctl::ask(self, call, message.sender, message.badge, slot, prompt.as_str());
                }
                commands::Request::HubWindow => {
                    // MIND Hub's window (shell.wit 1.13, 100003-APP-0163): for the window manager the shell started, whose
                    // mark a click asks it. A program wm starts has no network of wm's, so improve runs here.
                    let result = if self.managers.contains(&message.sender) { self.hub_window() } else { Err(commands::Error::Refused) };
                    self.note(format_args!("THE WINDOW MANAGER ASKED FOR MIND HUB'S WINDOW: {}", match result { Ok(()) => "STARTED IN THE SHELL'S WINDOW", Err(commands::Error::Busy) => "THE SHELL'S WINDOW IS BUSY", Err(_) => "NOT STARTED" }));
                    let _ = commands::reply_hub_window(call, result);
                }
                commands::Request::UpdateWindow => {
                    // The update the updater found (shell.wit 1.15, 351-APP-0201): the caller has its answer before the
                    // questions, which wait for the user.
                    let manager = self.managers.contains(&message.sender);
                    let result = if !manager { Err(commands::Error::Refused) } else if !updatectl::holds() { Err(commands::Error::Unavailable) } else { self.in_window(|_| Ok(())) };
                    self.note(format_args!("THE WINDOW MANAGER ASKED ABOUT THE UPDATE: {}", match result { Ok(()) => "ASKED IN THE SHELL'S WINDOW", Err(commands::Error::Busy) => "THE SHELL'S WINDOW IS BUSY", Err(_) => "NOT ASKED" }));
                    let _ = commands::reply_update_window(call, result);
                    if result.is_ok() {
                        let _ = self.in_window(|shell| {
                            let _ = writeln!(shell.term, "{}", UPDATE_WINDOW);
                            shell.command(UPDATE_WINDOW.as_bytes());
                            if shell.focused.is_none() && shell.console.is_none() { shell.prompt(); }
                            Ok(())
                        });
                    }
                }
                commands::Request::StartProgram { line } => {
                    // A program of wm's menu that needs what only the shell lends (shell.wit 1.14, 260-APP-0185): run
                    // as `run` typed in the shell's window, for the window manager the shell started alone.
                    let manager = self.managers.contains(&message.sender);
                    let result = if manager { self.program_window(line.as_str()) } else { Err(commands::Error::Refused) };
                    self.note(format_args!("THE WINDOW MANAGER ASKED TO START \"{}\": {}", line.as_str(), match result {
                        Ok(()) => "STARTED IN THE SHELL'S WINDOW", Err(commands::Error::Busy) => "THE SHELL'S WINDOW IS BUSY",
                        Err(commands::Error::Refused) => "REFUSED: NOT ITS WINDOW MANAGER", Err(commands::Error::Invalid) => "NOT A PROGRAM'S NAME", Err(_) => "NOT STARTED" }));
                    if self.caller_waits(slot, "START-PROGRAM") { let _ = commands::reply_start_program(call, result); }
                }
            }
        }
    }

    // `improve window` in the shell's window, opened if need be, as typed there: shown after its prompt, run in its
    // session, which lends what improve asks for. Busy while a program runs in the front of that window.
    fn hub_window(&mut self) -> Result<(), commands::Error> {
        self.in_window(|shell| { let _ = writeln!(shell.term, "{}", HUB_WINDOW); shell.command(HUB_WINDOW.as_bytes()); Ok(()) })
    }

    // The program `line` names, `<name> [arguments]`, in the shell's window as `run` typed there starts it: a program
    // on the boot disk alone, never a command, a script or a service (shell.wit 1.14).
    fn program_window(&mut self, line: &str) -> Result<(), commands::Error> {
        let (name, args) = line.trim().split_once(' ').map_or((line.trim(), ""), |(n, a)| (n, a.trim()));
        let service = BOOT_SERVICES.iter().chain(SERVICE_INSTANCES.iter()).any(|s| s.eq_ignore_ascii_case(name));
        let fits = !name.is_empty() && name.len() <= NAME_MAX && !name.starts_with('-') && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
        if !fits || service || args.len() > ARGS_MAX { return Err(commands::Error::Invalid); }
        self.in_window(|shell| {
            let _ = writeln!(shell.term, "run {}", line.trim());
            match shell.start_front(name.as_bytes(), args.as_bytes(), false) {
                Ok(pid) => { shell.started(pid, name.as_bytes(), false); Ok(()) }
                Err(error) => { shell.report(error_text(error, false)); Err(commands::Error::Unavailable) }
            }
        })
    }

    // `then` in the shell's window, opened if need be, as typed there; busy while a program runs in its front.
    fn in_window(&mut self, then: impl FnOnce(&mut Self) -> Result<(), commands::Error>) -> Result<(), commands::Error> {
        let (session, _) = self.open_window(false)?;
        let back = self.active;
        if !self.activate(session) { return Err(commands::Error::Unavailable); }
        let busy = self.focused.is_some() || self.console.is_some();
        let result = if busy { Err(commands::Error::Busy) } else { then(self) };
        self.activate(back);
        result
    }

    // The one `wm` running when this shell starts, which a shell before this one started: it gets the screen again. Its
    // calls that only the window manager this shell starts may make (the clock, the zone, the radio) stay refused or asked,
    // as a program named wm is not proof of which one it is.
    fn give_back_wm(&mut self) {
        let (list, count) = tasks();
        let mut found = list[..count].iter().filter(|t| t.service == 0 && label(&t.name) == "wm").map(|t| t.pid);
        let (Some(pid), None) = (found.next(), found.next()) else { return };
        match self.focus(pid, false) {
            Ok(()) => { mind::println!("[SHELL] WM (PID {}) RAN BEFORE THIS SHELL STARTED: THE SCREEN IS ITS AGAIN", pid); self.note(format_args!("WM (PID {}) RAN BEFORE THIS SHELL STARTED: THE SCREEN IS ITS AGAIN", pid)); }
            Err(error) => self.note(format_args!("WM (PID {}) RUNS, BUT THE SCREEN DID NOT GO BACK TO IT: {:?}", pid, error)),
        }
    }

    // The program `text` names for fg: its PID when one is called so (or holds the text in its name); with none or several
    // the shell says so, listing the several by PID.
    fn named(&mut self, text: &str) -> Option<u64> {
        let (list, count) = tasks();
        let programs = list[..count].iter().filter(|t| t.service == 0 && t.pid != self.own).map(|t| (t.pid, label(&t.name)));
        match pick::picked(pick::matching(text, programs.clone())) {
            pick::Picked::One(pid) => Some(pid),
            pick::Picked::None => { let _ = writeln!(self.term, "ERROR: NO PROGRAM CALLED {} RUNS (PS LISTS THEM)", text); None }
            pick::Picked::Several => {
                let _ = write!(self.term, "SEVERAL PROGRAMS ANSWER TO {}:", text);
                for (pid, name) in pick::matching(text, programs) { let _ = write!(self.term, " PID {} {},", pid, name); }
                let _ = writeln!(self.term, " FG <PID> TAKES ONE");
                None
            }
        }
    }

    // Whether the caller of the call being answered still lends its buffer. One that gave up revoked it (`wire::call_buffer`
    // after `with_timeout`), and the kernel cleared our copy and its mapping: a write there faulted the shell on the MacBook
    // Pro (LNK's and EFF's reports, 2026-10-22). The call is then dropped unanswered. The rule that closes the moment left
    // between this check and the write is the kernel track's (ASR's request to KRN, 2026-10-22).
    fn caller_waits(&mut self, slot: usize, what: &str) -> bool {
        if mind::dev::cap_info(slot).0 != CAP_KIND_NONE { return true; }
        self.gave_up += 1;
        if self.gave_up.is_power_of_two() { mind::println!("[SHELL] A CALLER GAVE UP ON {} BEFORE ITS ANSWER: NOT WRITTEN ({} SO FAR)", what, self.gave_up); }
        false
    }

    // A command line from a client of the shell's commands (`console` in a window manager, 211-APP-0044), run on the
    // shell's authority as if typed: what it printed. One that changes the machine runs in the shell's window, shown as
    // typed there with the client's PID, once the user agrees (reboot, poweroff and stop ask themselves).
    fn client_line(&mut self, line: &str, client: u64) -> Result<alloc::vec::Vec<u8>, commands::Error> { self.line_for(line, client, clients::Client::Program) }

    // A client's line, as `kind` may have it run: at once, after the user agrees in the shell's window, or not at all.
    fn line_for(&mut self, line: &str, client: u64, kind: clients::Client) -> Result<alloc::vec::Vec<u8>, commands::Error> {
        let line = line.trim();
        let word = line.split_whitespace().next().unwrap_or("").to_ascii_lowercase();
        let taken = clients::taken_by(line, kind);
        // The window manager this shell started chooses the screen's mode for the user in its Settings (000-APP-0111).
        let taken = if taken == clients::Taken::Asked && kind == clients::Client::Program && self.managers.contains(&client) && clients::for_managers(line) { clients::Taken::Now } else { taken };
        if taken == clients::Taken::Refused { return Err(commands::Error::Refused); }
        if taken == clients::Taken::Now {
            // The link's line runs with no question in the shell's window: no one is there to answer (800-APP-0102).
            self.unasked = kind != clients::Client::Program;
            self.console_link = kind == clients::Client::LinkConsole;
            let outer = self.term.capture.replace(alloc::vec::Vec::new());
            self.command(line.as_bytes());
            (self.unasked, self.console_link) = (false, false);
            return Ok(core::mem::replace(&mut self.term.capture, outer).unwrap_or_default());
        }
        self.note(format_args!("FOR PID {} THE SHELL ASKS IN ITS WINDOW: \"{}\"", client, line));
        let (window, _) = self.open_window(false)?;
        let back = self.active;
        self.activate(window);
        if self.console.is_some() { self.activate(back); return Err(commands::Error::Busy); }
        let _ = writeln!(self.term, "{}    (ASKED BY PID {} THROUGH THE SHELL'S COMMANDS)", line, client);
        let agreed = matches!(word.as_str(), "reboot" | "poweroff" | "shutdown" | "stop") || msh::ask(self, "RUN IT?");
        let result = if agreed {
            self.term.tee = true;
            let outer = self.term.capture.replace(alloc::vec::Vec::new());
            self.command(line.as_bytes());
            self.term.tee = false;
            Ok(core::mem::replace(&mut self.term.capture, outer).unwrap_or_default())
        } else { Err(commands::Error::Declined) };
        if self.console.is_none() { self.prompt(); } // a package that still runs there (105000-APP-0370) brings it at its end
        self.activate(back);
        result
    }

    // The shell's windows between keys: the keys and wheel the manager queued, their size, their close; drawn whatever
    // console is on the screen. Closed, a window goes with its session.
    fn tend_window(&mut self) {
        for at in 0..WINDOWS { self.tend_one_window(at); }
    }
    fn tend_one_window(&mut self, at: usize) {
        let Some(closed) = self.windows[at].as_ref().map(mind::windowed::Window::closed) else { return };
        let session = WINDOW + at;
        let back = if self.active == session { self.shown } else { self.active };
        if closed {
            self.activate(back);
            self.parked[session] = None;
            self.windows[at] = None;
            return self.note(format_args!("THE SHELL'S WINDOW{} CLOSED", window_number(at)));
        }
        self.activate(session);
        while let Some(word) = self.windows[at].as_ref().and_then(mind::windowed::Window::event) {
            if mind::abi::event_key(word) == KEY_POINTER {
                let wheel = mind::abi::pointer_absolute_fields(word).map_or(0, |(_, _, _, wheel)| wheel);
                if wheel != 0 { self.term.scroll(wheel < 0); } // away from the user: back
            } else if let Some(key) = Key::from_event(word) {
                if flowctl::waits_on(self, session) && flowctl::key(self, key) {} else if secretctl::waits_on(self, session) && secretctl::key(self, key) {} else if passctl::waits_on(self, session) && passctl::key(self, key) {} else if self.focused.is_none() { self.key(key); }
            }
        }
        self.term.fit();
        let cursor = (self.focused.is_none() && self.console.is_none()).then(|| self.cursor());
        self.term.render(cursor);
        self.activate(back);
    }

    /// A key for the active session: in the shell's window from the keys its manager queued, else from the keyboard.
    pub(crate) fn next_key(&mut self) -> Option<Key> {
        if !is_window(self.active) { return mind::input::read_key(); }
        let window = self.windows[self.active - WINDOW].as_ref()?;
        while let Some(word) = window.event() { if let Some(key) = Key::from_event(word) { return Some(key); } }
        None
    }

    // A line on the serial line that belongs to no console (which console is shown).
    fn note(&mut self, text: core::fmt::Arguments) {
        let Some(uart) = &self.serial else { return };
        let mut line = mind::util::FixedBuf::<128>::new();
        let _ = write!(line, "\r\n[SHELL] {}\r\n", text);
        for &byte in line.as_bytes() { uart.write(byte); }
    }

    // The active console's programs between keys: the foreground one's output; a console program's output and end;
    // a foreground program that ended while its console was not shown (no notice comes for it).
    fn tend(&mut self) {
        if let Some(pid) = self.focused {
            self.mirror(pid);
            if self.active != self.shown && !mind::process::alive(pid) {
                self.focused = None;
                let _ = writeln!(self.term, "\nPID={} EXITED.", pid);
                self.prompt();
            }
            // One that ended before it was in front and whose exit notice did not come (000-APP-0133): the shell's again.
            let now = mind::time::uptime_ms() as u64;
            if self.gone_front.is_some_and(|(gone, since)| gone == pid && now >= since + NOTICE_MS) && !mind::process::alive(pid) {
                self.gone_front = None;
                self.focused = None;
                let _ = writeln!(self.term, "\nPID={} EXITED. SHELL RESUMED.", pid);
                self.prompt();
            }
        }
        self.feed_more();
        if let Some(pid) = self.console { self.pump_console(pid); }
        self.mirror_fronts();
    }

    // Programs started in front by the foreground one (issue 160): their output too, each until it ends.
    fn mirror_fronts(&mut self) {
        for index in 0..self.fronts.len() {
            let Some((pid, _)) = self.fronts[index].filter(|f| f.1 as usize == self.active) else { continue };
            let ended = !mind::process::alive(pid);
            self.mirror(pid);
            if ended { self.fronts[index] = None; }
        }
    }

    // NOTICE_FRONT: the program in front of the shown console started `pid` in its place.
    fn add_front(&mut self, pid: u64) {
        if let Some(free) = self.fronts.iter_mut().find(|f| f.is_none()) { *free = Some((pid, self.shown as u8)); }
    }

    // The shell is in front of `console` again: the programs started in front there are not mirrored any more.
    fn drop_fronts(&mut self, console: usize) {
        for index in 0..self.fronts.len() {
            if let Some((pid, _)) = self.fronts[index].filter(|f| f.1 as usize == console) { self.mirror(pid); self.fronts[index] = None; }
        }
    }

    // The console whose foreground program `pid` is (the one shown when none).
    fn console_of(&self, pid: u64) -> usize {
        if self.focused == Some(pid) { return self.active; }
        (0..SESSIONS).find(|&i| self.parked[i].as_ref().is_some_and(|p| unsafe { (*p.session).focused } == Some(pid))).unwrap_or(self.shown)
    }

    fn owner(&self, pid: u64) -> Option<usize> { self.owners.iter().find(|o| o.0 == pid).map(|o| o.1 as usize) }

    fn report(&mut self, error: &str) { let _ = writeln!(self.term, "ERROR: {}", error); }

    // `hostname [name]` (000-APP-0123): the machine's name, or a new one kept in data/machine/name through the shell's
    // own client of data/, logged; who may ask is `clients.rs`'s.
    fn hostname(&mut self, args: &[u8]) {
        let text = core::str::from_utf8(args).unwrap_or("\u{fffd}").trim();
        let (old, source) = machine_name_now();
        if text.is_empty() { let _ = writeln!(self.term, "{}", hostname::shown(&old, source)); return; }
        let new = match hostname::label(text) { Ok(name) => name, Err(why) => return self.report(&alloc::format!("HOSTNAME: {}: {}", why, hostname::RULE)) };
        match set_machine_name(&old, source, &new) { Ok(line) => { let _ = writeln!(self.term, "{}", line); } Err(why) => self.report(&why) }
    }
    // A screenshot taken outside a command line (a key, `-d`): its line goes to the system log, and to the screen when
    // the shell is in front; a program in front keeps its screen as it is (000-APP-0089).
    fn screenshot_now(&mut self, file: String, why: &str) {
        let line = screenshot::take(&file, SCOPE_RECEIVE);
        mind::println!("[SHELL] {} ({})", line, why);
        if self.focused.is_none() && self.console.is_none() { let _ = writeln!(self.term, "{}", line); self.prompt(); }
    }
    // The prompt and whatever was typed so far (output may have interrupted the line).
    // The system log on the screen only, not the serial line (211-PRT-0004): the last BOOT_LOG_LINES records of the boot,
    // then each new record above the prompt until the first key, for a machine whose keyboard does not work yet. The
    // scrollback keeps the banner; the whole log is on the log partition (211-KRN-0019).
    fn show_log(&mut self, before_prompt: bool) {
        let Some(mut next) = self.log_next else { return };
        let mut text = alloc::string::String::new();
        let mut lines = alloc::collections::VecDeque::new();
        let safe = &mut self.safe;
        while let Ok(count) = mind::log::read(next, |entry| {
            next = entry.seq + 1;
            safe.line(entry.text.as_str());
            lines.push_back(alloc::string::String::from(entry.text.as_str()));
            if lines.len() > BOOT_LOG_LINES { lines.pop_front(); }
        }) {
            if count == 0 { break; }
        }
        for line in &lines { text.push_str(line); text.push('\n'); }
        self.log_next = Some(next);
        if before_prompt { self.term.put_str(&text); return; }
        // A heartbeat: the seconds since boot, so a still screen tells a stopped system from one waiting for keys.
        let second = mind::time::uptime_ms() as u64 / 1000;
        if text.is_empty() && second == self.beat.1 { return; }
        self.term.truncate(Position { line: self.beat.0, col: 0 });
        self.term.put_str(&text);
        self.beat = (self.term.position().line, second);
        let mut line = mind::util::FixedBuf::<32>::new();
        let _ = writeln!(line, "UP {} S", second);
        self.term.put_str(core::str::from_utf8(line.as_bytes()).unwrap_or(""));
        let prompt = self.prompt_text();
        self.term.put_str(&prompt);
        self.term.mark();
    }

    // Whether the console shown has something a line of the shell's own may not come over: a program in front, a script,
    // a question or a secret line.
    fn occupied(&self) -> bool {
        self.focused.is_some() || self.script.is_some() || self.asking.is_some() || self.secret.is_some() || passctl::boot_asks(self)
    }

    // `MIND> `, with the current directory when it is not the boot disk's root (`MIND diag> `, 000-APP-0066).
    fn prompt_text(&self) -> String { alloc::format!("MIND{}> ", mind::path::prompt(&self.cwd)) }

    // `path` as typed, taken from the current directory.
    fn path(&self, path: &str) -> String { mind::path::resolve(&self.cwd, path) }

    fn prompt(&mut self) {
        if self.script.is_some() || self.redirecting { return; } // a script's commands, or one sent into a file, do not prompt
        if passctl::waits_on(self, self.active) { return; } // keystore's passphrase is typed here (308-APP-0130)
        let prompt = self.prompt_text();
        let _ = write!(self.term, "{}", prompt);
        self.term.mark();
        if !self.line.is_empty() { self.redraw_input(true); }
    }

    // Output of the focused program goes to the serial line only, each line prefixed with its PID; in the consoles
    // without it, to their text, which shows it when the program has ended.
    fn mirror(&mut self, pid: u64) {
        let mut buffer = [0u8; 1024];
        let serial = self.term.serial.is_some();
        while let Ok(len @ 1..) = control::console(pid, &mut buffer) {
            for &byte in &buffer[..len] {
                if self.line_start && byte != b'\r' && byte != b'\n' {
                    let mut prefix = mind::util::FixedBuf::<32>::new(); let _ = write!(prefix, "[PID {}] ", pid);
                    for &b in prefix.as_bytes() { if serial { self.term.serial(b) } else { self.term.print_char(b) } }
                }
                if serial { self.term.serial(byte) } else { self.term.print_char(byte) }
                self.line_start = byte == b'\n';
            }
        }
    }

    // Kernel statistics (STAT), one record per line.
    fn stat(&mut self, args: &[u8]) {
        let text = core::str::from_utf8(args).unwrap_or("");
        // `stat <class> [pid] [from N]`: `from` pages through a class with more records than the buffer holds (issue 171).
        let words: alloc::vec::Vec<&str> = text.split_whitespace().collect();
        let name = words.first().copied().unwrap_or("");
        let from = words.iter().position(|w| *w == "from");
        let first = from.and_then(|i| words.get(i + 1)).and_then(|w| w.parse::<usize>().ok()).unwrap_or(0);
        let pid = words.get(1).filter(|_| from != Some(1)).and_then(|w| w.parse::<usize>().ok()).unwrap_or(0);
        let class = match name { "tasks" => STAT_TASKS, "cpus" => STAT_CPUS, "memory" => STAT_MEMORY, "physmap" => STAT_PHYSMAP, "vmap" => STAT_VMAP, "caps" => STAT_CAPS, "endpoints" => STAT_ENDPOINTS, "irqs" => STAT_IRQS, "devices" => STAT_DEVICES, _ => { self.report("STAT <CLASS> [PID]: SEE HELP"); return; } };
        let Some(mut page) = Pages::new(4 * 4096) else { self.report("OUT OF MEMORY"); return };
        // `stat memory` also asks for the largest free block (argument 1).
        let pid = if class == STAT_MEMORY { 1 } else { pid };
        let header = match control::stat_from(class, pid, first, page.as_mut_slice()) { Ok(h) => h, Err(error) => { self.report(if error == Error::NotFound { "NO SUCH PID" } else { "STAT FAILED" }); return; } };
        let buffer = page.as_slice(); let t = &mut self.term;
        let _ = writeln!(t, "STAT {} VERSION={} COUNT={} TOTAL={} FROM={}", Upper(name), header.version, header.count, header.total, first);
        match class {
            STAT_TASKS => for r in control::records::<StatTask>(buffer, header) { let _ = writeln!(t, "{} PARENT={} {} WAIT={}:{} CPU={} RUN_MS={} SENDS={} RECEIVES={} HEAP={} SHARED={} CAPS={} KERNEL={}{}", r.pid, r.parent, label(&r.name), r.wait, r.wait_on, r.cpu, r.run_ns / 1_000_000, r.sends, r.receives, r.heap_bytes, r.shared_bytes, r.caps, r.kernel_bytes, if r.focus != 0 { " FOCUS" } else { "" }); },
            STAT_CPUS => for (i, r) in control::records::<StatCpu>(buffer, header).enumerate() { let _ = writeln!(t, "CPU {} APIC={} ONLINE={} BUSY_MS={} IDLE_MS={} INTERRUPTS={} SWITCHES={} PID={}", i, r.apic_id, r.online, r.busy_ns / 1_000_000, r.idle_ns / 1_000_000, r.interrupts, r.switches, r.current_pid); },
            STAT_MEMORY => for r in control::records::<StatMemory>(buffer, header) { let _ = writeln!(t, "ARENA={} USED={} FREE={} LARGEST={} IMAGES={} STACKS={} TASK_PAGES={} PAGE_TABLES={} SCREENS={} HEAPS={} SHARED={} OBJECTS={} DMA={} TASKS={}/{} ENDPOINTS={}/{} FRAMES={} FRAMES_FREE={}", r.arena, r.used, r.free, r.largest_free, r.images, r.stacks, r.task_pages, r.page_tables, r.screens, r.heaps, r.shared, r.objects, r.dma, r.tasks, r.tasks_limit, r.endpoints, r.endpoints_limit, r.frames, r.frames_free); },
            STAT_PHYSMAP => for r in control::records::<StatPhys>(buffer, header).filter(|r| r.kind >= PHYS_PLATFORM) { let _ = writeln!(t, "KIND={:#x} INDEX={} START={:#x} PAGES={}", r.kind, r.index, r.start, r.pages); },
            STAT_VMAP => for r in control::records::<StatRegion>(buffer, header) {
                let kind = ["?", "IMAGE", "STACK", "SCREEN", "INFO", "MAILBOX", "EXIT", "HEAP", "SHARED", "DEVICE", "GUARD"].get(r.kind as usize).copied().unwrap_or("?");
                let _ = writeln!(t, "{:#x} {} {} {}{}{}", r.start, r.size, kind, if r.flags & REGION_READ != 0 { 'R' } else { '-' }, if r.flags & REGION_WRITE != 0 { 'W' } else { '-' }, if r.flags & REGION_EXECUTE != 0 { 'X' } else { '-' });
            },
            STAT_CAPS => for r in control::records::<StatCap>(buffer, header) { let _ = writeln!(t, "SLOT={} GEN={} KIND={} RIGHTS={} SIZE={} BADGE={} EP={} NODE={} PARENT={}", r.slot, r.generation, r.kind, r.rights, r.size, r.badge, r.endpoint, r.node, r.parent); },
            STAT_ENDPOINTS => for r in control::records::<StatEndpoint>(buffer, header) { let _ = writeln!(t, "EP {} RECEIVERS={} SENDERS={} WAITING={} CREATOR={} SERVER={} HOLDERS={} IRQ={} MESSAGES={} BUSY={} TIMEOUTS={}", r.index, r.receivers, r.waiting_senders, r.waiting_receivers, r.creator, r.server, r.holders, r.irq, r.messages, r.busy, r.timeouts); },
            STAT_IRQS => for r in control::records::<StatIrq>(buffer, header) { let _ = writeln!(t, "IRQ {} ENDPOINT={} MASKED={} HOLDER={} HOLDERS={} COUNT={}", r.line, r.endpoint, r.masked, r.holder, r.holders, r.count); },
            _ => for r in control::records::<StatDevice>(buffer, header) { let _ = writeln!(t, "DEVICE {:02x}:{:02x}.{} CLASS={:06x} IRQ={} HOLDER={} BARS={:?} IO_BARS={:#x}", r.location >> 8, r.location >> 3 & 31, r.location & 7, r.class, r.irq, r.holder, r.bar_sizes, r.io_bars); },
        }
    }

    // The clipboard's first line into the line being typed (000-APP-0032); without a clipboard, or refused, nothing.
    fn paste_line(&mut self) {
        match self.clip.paste() {
            Ok(text) => { for ch in clipctl::line_of(&text) { if !self.line.insert(ch) { break; } } self.redraw_input(true); }
            Err(mind::clipboard::Error::NoClient) => {}
            Err(error) => mind::println!("[SHELL] NOT PASTED: {}", error.text()),
        }
    }

    // The line being typed to the clipboard (000-APP-0032).
    fn copy_line(&mut self) {
        let text = alloc::string::String::from(self.line.as_str());
        match self.clip.copy(&text) {
            Ok(generation) => mind::println!("[SHELL] THE LINE COPIED: {} BYTES, GENERATION {}", text.len(), generation),
            Err(mind::clipboard::Error::NoClient) => {}
            Err(error) => mind::println!("[SHELL] NOT COPIED: {}", error.text()),
        }
    }

    // A program to the foreground of the active console; it gets the keyboard if that console is shown. A program in
    // the foreground of another console leaves it.
    fn focus(&mut self, pid: u64, keep_output: bool) -> Result<(), Error> {
        if self.active == self.shown { control::focus(pid, keep_output)?; }
        else if !tasks().0.iter().any(|t| t.pid == pid && t.screen != 0) { return Err(if tasks().0.iter().any(|t| t.pid == pid) { Error::Invalid } else { Error::NotFound }); }
        for parked in self.parked.iter_mut().flatten() { let session = parked.get(); if session.focused == Some(pid) { session.focused = None; } }
        self.focused = Some(pid); self.line_start = true;
        Ok(())
    }

    // Boot services are (re)started by init. Applications are started by the loader in a launch session: the shell, as
    // the user's agent, gives a program what it asks for in its ELF and the shell itself holds (MC-3.11): a sysmon
    // client for `REQUEST_SYSINFO`, a VFS client confined to the named file's directory for `REQUEST_FILE` (its own
    // VFS client, which writes on `ram:` and in `data/`, for `REQUEST_FILES`), its log
    // client (reads the system log) for `REQUEST_LOG`, its client of init (lifecycle control) for `REQUEST_LIFECYCLE`,
    // its sysmon client with the authority badge (who holds what) for `REQUEST_AUTHORITY`, in SLOT_SYSINFO in place of
    // the plain one, its compositor client (what is on the screen) for `REQUEST_DISPLAY`. Nothing is granted by
    // program name.
    fn start(&mut self, name: &[u8], args: &[u8], service: bool) -> Result<u64, Error> { self.start_with(name, args, service, &[], false) }
    // `start` in the foreground: a program with a screen is in front from its start (issue 160), so one that ends at once
    // still leaves its output and the exit notice.
    fn start_front(&mut self, name: &[u8], args: &[u8], service: bool) -> Result<u64, Error> { self.start_with(name, args, service, &[], true) }

    // A program's arguments with their paths taken from the current directory (see `start_with`).
    fn program_args(&self, args: &str, file_first: bool) -> String {
        args.split(' ').enumerate().map(|(i, word)| {
            // `a.rs:12:5` (257-APP-0320) is no volume's when there is such a file; `/` keeps the next reader from taking it for one.
            let placed = mind::path::place(word).filter(|&(file, ..)| i == 0 && file_first && mind::path::relative(file)).map(|(file, ..)| (self.path(file), &word[file.len()..]));
            if let Some((file, place)) = placed.filter(|(file, _)| mind::fs::metadata(file).is_ok()) { return alloc::format!("{}{}{}", if file.contains(['/', ':']) { "" } else { "/" }, file, place); }
            if self.cwd.is_empty() { return String::from(word); }
            if !mind::path::relative(word) { return String::from(word); }
            let full = self.path(word);
            if (i == 0 && file_first) || mind::fs::metadata(&full).is_ok() { full } else { String::from(word) }
        }).collect::<alloc::vec::Vec<_>>().join(" ")
    }

    // `start`, lending `extra` (slot in the program, capability here) too.
    fn start_with(&mut self, name: &[u8], args: &[u8], service: bool, extra: &[(usize, usize)], front: bool) -> Result<u64, Error> {
        let domain = self.domain.take();
        let package = self.package.take();
        let alone = package.as_ref().is_some_and(|p| p.alone); // the package's own directory alone, to read
        if service && domain.is_some() { return Err(Error::Other(domainrun::SERVICE)); }
        if service {
            if !args.is_empty() { return Err(Error::Invalid); }
            let name = core::str::from_utf8(name).map_err(|_| Error::Invalid)?;
            return idl_init::run(Endpoint::INIT, name);
        }
        let name = core::str::from_utf8(name).map_err(|_| Error::Invalid)?;
        let args = core::str::from_utf8(args).map_err(|_| Error::Invalid)?;
        let failed = loader_error;
        let needs = loader::inspect(Endpoint::LOADER, name)?.map_err(failed)?;
        // The arguments from the current directory (000-APP-0066): a program has none of its own, so a word that names
        // a file or directory there, and the first word of one that asks for its file (`edit new.txt`), go as full paths.
        // A package's line has its paths already (mapp::launch).
        let resolved = if package.is_some() { String::from(args) } else { self.program_args(args, needs.file && !needs.files) };
        let args = resolved.as_str();
        if args.len() > ARGS_MAX { return Err(Error::Invalid); }
        // Requests `needs` has no field for (loader.wit 1.2): the network (issue 102), the authority client (issue 081).
        let requests = loader::inspect_requests(Endpoint::LOADER, name)?.map_err(failed)?;
        // The second word (loader.wit 1.13, 100005-KRN-0416), said on the serial line when a program asks in it.
        let more = loader::inspect_more_requests(Endpoint::LOADER, name)?.map_err(failed)?;
        let authority = requests & mind::process::REQUEST_AUTHORITY != 0;
        // A window manager gets the window broker's manager client, a program in a window a plain client (issue 157).
        let window_manager = requests & mind::process::REQUEST_WINDOW_MANAGER != 0;
        // From the shell's window a program that is not a console one opens a window of its own, as one `wm` starts
        // does; a window manager starts from a console (211-APP-0040).
        if window_manager && is_window(self.active) { return Err(Error::Other(ERR_FOCUS)); }
        let in_window = is_window(self.active) && !needs.console && !mind::process::console_run(requests, args);
        let window = (requests & mind::process::REQUEST_WINDOW != 0 || in_window) && !window_manager;
        let display = requests & mind::process::REQUEST_DISPLAY != 0;
        // A program a script starts gets only what the script declared (issue 094); it runs without the rest.
        let granted = |word: &str| self.script.as_ref().is_none_or(|words| words.iter().any(|w| w == word));
        // The pin controller service's control client, where the board has one (issue 207).
        let gpio = requests & mind::process::REQUEST_GPIO != 0 && mind::dev::cap_info(SLOT_GPIO).0 != 0 && granted("gpio");
        // The shell's commands (idl/shell.wit, 211-APP-0044): for a window manager, which opens the shell's window from its
        // menu and passes them on to console, and for what the shell's window starts; that is, where the shell's window
        // can ask before a command that changes the machine.
        let commands = requests & mind::process::REQUEST_SHELL != 0 && (window_manager || is_window(self.active)) && granted("shell");
        // A console program's secret line (000-APP-0126, 000-KRN-0224): a copy of the shell's client badged
        // BADGE_SHELL_SECRET, through which it answers `secret-line` alone. Not in a script, whose wait serves no call of
        // the shell's commands, and not beside the plain client, which takes the same slot.
        let secret_line = requests & mind::process::REQUEST_SECRET_LINE != 0 && mind::process::console_run(requests, args) && self.script.is_none() && !commands;
        // The block store client (300-KRN-0001), where the store runs.
        let blockstore = requests & mind::process::REQUEST_BLOCKSTORE != 0 && package.as_ref().is_none_or(|p| p.store) && mind::dev::cap_info(SLOT_BLOCKSTORE).0 != 0 && granted("blockstore");
        // A program that asks only to read gets the client with the get badge alone, in the same slot (300-KRN-0024).
        let blockstore_read = !blockstore && requests & mind::process::REQUEST_BLOCKSTORE_READ != 0 && mind::dev::cap_info(SLOT_BLOCKSTORE_READ).0 != 0 && granted("blockstore");
        // `run -d` (312-APP-0134): a memory domain's client in place of the one above, minted after the others are lent.
        if domain.is_some() && requests & (mind::process::REQUEST_BLOCKSTORE | mind::process::REQUEST_BLOCKSTORE_READ) == 0 { return Err(Error::Other(domainrun::NOT_ASKED)); }
        if domain.is_some() && !blockstore && !blockstore_read { return Err(Error::Other(domainrun::NOT_LENT)); }
        // The parser service's client (109-APP-0016): it holds nothing, so lending it gives a program no authority.
        let parse = requests & mind::process::REQUEST_PARSE != 0 && mind::dev::cap_info(SLOT_PARSE).0 != 0 && granted("parse");
        // The battery service's client (211-APP-0070): it only reads.
        let battery = requests & mind::process::REQUEST_BATTERY != 0 && mind::dev::cap_info(SLOT_BATTERY).0 != 0 && granted("battery");
        // The Wi-Fi station's configuration client (550-APP-0033, ABI 10), held while a radio runs: starting `wifi` is the
        // user's request to choose a network.
        // Its reading client (550-APP-0124, wifi.wit 1.3): for a program that asks only to read (REQUEST_WIFI_READ), the
        // one the station mints, which changes nothing, so starting the program is enough; with both bits, the one above.
        let wifi_lend = wifilend::lend(requests & mind::process::REQUEST_WIFI != 0, requests & mind::process::REQUEST_WIFI_READ != 0,
                                       mind::dev::cap_info(SLOT_WIFI).0 != 0, granted("wifi"));
        let (wifi, wifi_read) = (wifi_lend == wifilend::Lend::Changing, wifi_lend == wifilend::Lend::Reading);
        // A network card's counters (000-APP-0049, ABI 10): a copy of the shell's card client with BADGE_COUNTERS, which
        // only reads the card; it reaches nothing on the network, so a script's `network` covers it.
        let counters = requests & mind::process::REQUEST_NET_COUNTERS != 0 && mind::dev::cap_info(SLOT_NET).0 != 0 && granted("network");
        let (needs, authority, window_manager, display) = (loader::Needs { sysinfo: needs.sysinfo && granted("sysinfo"), file: (needs.file || alone) && (granted("file") || granted("files")),
            lifecycle: needs.lifecycle && granted("lifecycle"), log: needs.log && granted("log"), files: needs.files && !alone && granted("files"), ..needs },
            authority && granted("authority"), window_manager && granted("window-manager"), display && granted("display"));
        // `mindvm` gives a package no network yet, so it gets none for one (105000-APP-0370).
        let network_wanted = requests & mind::process::REQUEST_NETWORK != 0 && package.is_none() && granted("network");
        // The TLS service's client (351-APP-0017), lent only with a flow grant: without a flow it reaches nothing.
        let tls = network_wanted && requests & mind::process::REQUEST_TLS != 0 && mind::dev::cap_info(SLOT_TLS).0 != 0 && granted("tls");
        // The SSH service's client (351-APP-0084), lent as the TLS client is: it reads files over the program's own flow.
        let ssh = network_wanted && requests & mind::process::REQUEST_SSH != 0 && mind::dev::cap_info(SLOT_SSH).0 != 0 && granted("ssh");
        // `--help` only prints the program's text (mind::about!): nothing to ask the user for (211-APP-0013).
        let help = args.trim() == "--help";
        // The model service's client (262-APP-0112): a copy badged for this start alone, minted last, before the commit.
        let nn = requests & mind::process::REQUEST_NN != 0 && nnctl::present() && granted("nn") && !help;
        // A store volume (311-APP-0121): the user's files reach it through a copy of the shell's own client of storefs,
        // as they reach vfs_server's volumes; another program, through a read-only scope of the written store volume its
        // arguments name, so it reads what the user named and nothing beside it (KRN, 2026-11-04). A program that asks
        // for its file has its directory's scope already.
        let storefs = mind::dev::cap_info(SLOT_STOREFS).0 != 0;
        let store_files = storefs && needs.files;
        let store_named = (storefs && !needs.files && !(needs.file && !needs.files) && (granted("file") || granted("files")))
            .then(|| storescope::named(args)).flatten();
        let firmware_granted = granted("firmware") && !help;
        let recover_granted = granted("recover") && !help;
        // The updater's reading client (100003-KRN-0291): status, metadata and kept alone, nothing it changes, so nothing is
        // asked; a script names it as `update-read`.
        let update_read = requests & mind::process::REQUEST_UPDATE_READ != 0 && mind::dev::cap_info(SLOT_UPDATE_READ).0 != 0 && granted("update-read");
        // Effector's bench lines (more::BENCH, 100005-APP-0213): a copy of the shell's bench client of effector_gw, with
        // nothing asked, as the gateway hands a line on only under the owner's `bench on`; a script names it `bench`.
        let bench_asked = mind::process::more::BENCH.in_word(more);
        let bench_refused = if !bench_asked { None } else if help { Some("NOT LENT FOR --HELP") } else if !granted("bench") { Some("NOT IN THE SCRIPT'S WORDS") }
                            else if mind::dev::cap_info(SLOT_BENCH).0 == 0 { Some("NO BENCH CLIENT HERE") } else { None };
        // The microphone (more::MICROPHONE, 205-KRN-0429): audio_gw's client that captures sound. As for the camera, starting
        // the program is the user's request and a script must have declared it; the compositor's mark shows an open capture.
        let microphone_asked = mind::process::more::MICROPHONE.in_word(more);
        let microphone_refused = if !microphone_asked { None } else if help { Some("NOT LENT FOR --HELP") } else if !granted("microphone") { Some("NOT IN THE SCRIPT'S WORDS") }
                                 else if mind::dev::cap_info(SLOT_MICROPHONE).0 == 0 { Some("NO MICROPHONE CLIENT HERE") } else { None };
        // The clipboard's client (000-APP-0032), lent below: as decided before any question takes `self`.
        let clip_wanted = requests & mind::process::REQUEST_CLIPBOARD != 0 && granted("clipboard");
        // The camera for a program that asks for it: starting it is the user's request, so nothing more is asked (the
        // maintainer, 2026-10-09); the camera mark shows while a stream is open, and a script must have declared it.
        let camera = requests & mind::process::REQUEST_CAMERA != 0 && mind::dev::cap_info(SLOT_CAMERA).0 != 0 && granted("camera");
        // The firmware's variables (the boot order) only when the user agrees, asked every time (351-KRN-0027).
        let firmware = requests & mind::process::REQUEST_FIRMWARE != 0 && mind::dev::cap_info(SLOT_FIRMWARE).0 != 0 && firmware_granted
            && msh::ask(self, &alloc::format!("{} ASKS TO READ AND CHANGE THE FIRMWARE'S BOOT SETTINGS. ALLOW?", name.to_ascii_uppercase()));
        // The store's recovery client (308-APP-0122, 308-KRN-0204): a copy of the shell's, which makes and takes the keys
        // that open the medium anywhere, only when the user agrees, asked every time.
        let recover = requests & mind::process::REQUEST_RECOVER != 0 && mind::dev::cap_info(SLOT_RECOVER).0 != 0 && recover_granted
            && msh::ask(self, &alloc::format!("{} ASKS TO MAKE OR USE A RECOVERY KEY, WHICH OPENS THE STORE'S MEDIUM ON ANY MACHINE. ALLOW?", name.to_ascii_uppercase()));
        // A program that asks for a file gets a client confined to the file's directory, or to the directory named
        // (260-APP-0185; `ram:` without either), writable where the user may write; one that asks for the user's files
        // gets the shell's own client. A directory lent as itself reaches the program with `/` at its end (scope::passed).
        let scoped = needs.file && !needs.files;
        let mut marked = None;
        let lent_dir = if scoped {
            let path = package.as_ref().map_or_else(|| args.split_whitespace().next().unwrap_or(""), |p| p.path.as_str());
            let (volume, rest) = if path.is_empty() { ("ram", "") } else { mind::fs::split(path) };
            Some(mind::fs::Dir::root(volume).and_then(|root| {
                let mut named = None;
                let dir = scope::lent_dir(rest, |name| { named = root.dir(name, false).ok(); named.is_some() });
                marked = scope::passed(args, rest, dir);
                match named { Some(named) => Ok(named), None => root.dir(dir, false) }
            }).map_err(Error::from)?)
        } else { None };
        let session = loader::begin(Endpoint::LOADER, name, marked.as_deref().unwrap_or(args))?.map_err(failed)?;
        // `linux <path>`: the session's program under linuxrt (000-LNK-0064); the loader refuses it where there is none.
        let linux = core::mem::take(&mut self.linux);
        let under = if linux == 0 { Ok(()) } else {
            match loader::linux(Endpoint::LOADER, session, linux == 2) {
                Ok(Err(loader::Error::Invalid)) => Err(Error::Other(if cfg!(target_arch = "x86_64") { LINUX_ARGS } else { NO_LINUXRT })),
                Ok(Err(loader::Error::NotFound)) => Err(Error::Other(LINUXRT_MISSING)),
                Ok(answer) => answer.map_err(failed),
                Err(error) => Err(error.into()),
            }
        };
        if let Err(error) = under {
            // `not-found` with the session still there is the runtime's; without it, the session's.
            let live = matches!(loader::abort(Endpoint::LOADER, session), Ok(Ok(())));
            return Err(if error == Error::Other(LINUXRT_MISSING) && !live { failed(loader::Error::NotFound) } else { error });
        }
        if let Some(Err(error)) = lent_dir.map(|dir| dir.scope(!alone, SCOPE_RECEIVE)) {
            let _ = loader::abort(Endpoint::LOADER, session);
            return Err(Error::from(error));
        }
        // The firmware privilege goes by its own method (loader 1.6); endpoints by `grant`.
        let lend = |slot: usize, cap: usize| if slot == SLOT_FIRMWARE { loader::grant_firmware(Endpoint::LOADER, session, cap) } else { loader::grant(Endpoint::LOADER, session, slot as u8, cap) }.map(|r| r.map_err(failed));
        let wanted = [(needs.sysinfo && !authority, SLOT_SYSINFO, SLOT_SYSINFO), (authority, SLOT_SYSINFO, SLOT_AUTHORITY), (scoped, SLOT_FILE, SCOPE_RECEIVE), (needs.files, SLOT_FILE, SLOT_VFS), (needs.log, SLOT_LOG, SLOT_LOG),
                      (needs.lifecycle, SLOT_LIFECYCLE, SLOT_INIT), (window, SLOT_WINDOW, SLOT_WINDOWS), (window_manager, SLOT_WINDOW, SLOT_WINDOW_MANAGER),
                      (display, SLOT_DISPLAY, SLOT_DISPLAY), (gpio, SLOT_GPIO, SLOT_GPIO), (camera, SLOT_CAMERA, SLOT_CAMERA), (blockstore && domain.is_none(), SLOT_BLOCKSTORE, SLOT_BLOCKSTORE),
                      (blockstore_read && domain.is_none(), SLOT_BLOCKSTORE, SLOT_BLOCKSTORE_READ), (firmware, SLOT_FIRMWARE, SLOT_FIRMWARE), (parse, SLOT_PARSE, SLOT_PARSE),
                      (wifi, SLOT_WIFI, SLOT_WIFI), (recover, SLOT_RECOVER, SLOT_RECOVER), (update_read, SLOT_UPDATE_READ, SLOT_UPDATE_READ),
                      (microphone_asked && microphone_refused.is_none(), SLOT_MICROPHONE, SLOT_MICROPHONE)];
        let lent = wanted.iter().filter(|w| w.0).map(|&(_, slot, cap)| (slot, cap)).chain(extra.iter().copied())
            .try_for_each(|(slot, cap)| match lend(slot, cap) { Ok(Ok(())) => Ok(()), Err(error) | Ok(Err(error)) => Err(error) });
        if scoped { let _ = mind::ipc::drop_cap(SCOPE_RECEIVE); } // the loader holds its copy now
        if let Err(error) = lent { let _ = loader::abort(Endpoint::LOADER, session); return Err(error); }
        // The domain's client, asked for through the shell's writing client, the domains' owner: for a program that only
        // reads, with the get badge's rights alone (blockstore.wit 2.8 domain-client-with, 312-STO-0049).
        if let Some(id) = domain {
            let store = Endpoint(SLOT_BLOCKSTORE);
            let minted = match mind::idl::wire::with_timeout(DOMAIN_MS, || if blockstore { mind::idl::blockstore::domain_client(store, id, SCOPE_RECEIVE) }
                                                              else { mind::idl::blockstore::domain_client_with(store, id, mind::blockstore::BADGE_GET, SCOPE_RECEIVE) }) {
                Ok(Ok(())) => {
                    let lent = lend(SLOT_BLOCKSTORE, SCOPE_RECEIVE);
                    let _ = mind::ipc::drop_cap(SCOPE_RECEIVE); // the loader holds its copy
                    match lent { Ok(Ok(())) => Ok(()), Err(error) | Ok(Err(error)) => Err(error) }
                }
                Ok(Err(mind::idl::blockstore::Error::NotFound)) => Err(Error::Other(domainrun::NOT_FOUND)),
                Ok(Err(mind::idl::blockstore::Error::Rights)) => Err(Error::Other(domainrun::NOT_OURS)),
                Ok(Err(mind::idl::blockstore::Error::Full)) => Err(Error::Other(domainrun::FULL)),
                Ok(Err(_)) | Err(_) => Err(Error::Other(domainrun::NO_CLIENT)),
            };
            if let Err(error) = minted { let _ = loader::abort(Endpoint::LOADER, session); return Err(error); }
            mind::println!("[SHELL] {} STARTS IN MEMORY DOMAIN {}{}", name.to_ascii_uppercase(), id, if blockstore { "" } else { ", READ ONLY" });
        }
        // Not needed to start: without them the program finds no store volume, as before.
        // The clipboard's client for a program that asks (000-APP-0032): a program's copy, or for a window manager one
        // that may badge its own and its windows' copies. Not needed to start.
        if clip_wanted {
            if let Some(copy) = self.clip.lend(window_manager) { let _ = lend(SLOT_CLIPBOARD, copy); let _ = mind::ipc::drop_cap(copy); }
        }
        if store_files {
            if let Ok(copy) = mind::ipc::mint(SLOT_STOREFS, CAP_WRITE | CAP_GRANT, 0, 0) { let _ = lend(SLOT_STOREFS, copy); let _ = mind::ipc::drop_cap(copy); }
        } else if let Some(volume) = &store_named {
            if storescope::make(volume, SCOPE_RECEIVE) {
                let _ = lend(SLOT_STOREFS, SCOPE_RECEIVE);
                let _ = mind::ipc::drop_cap(SCOPE_RECEIVE); // the loader holds its copy
            }
        }
        // Not needed to start either: without it the program runs as without a radio, and the serial line says why.
        if wifi_read {
            match mind::idl::wire::with_timeout(WIFI_MS, || mind::idl::wifi::reader(Endpoint(SLOT_WIFI), SCOPE_RECEIVE)) {
                Ok(Ok(())) => { let _ = lend(SLOT_WIFI, SCOPE_RECEIVE); let _ = mind::ipc::drop_cap(SCOPE_RECEIVE); } // the loader holds its copy
                Ok(Err(error)) => mind::println!("[SHELL] {}: THE STATION GAVE NO READING CLIENT ({:?}); IT RUNS WITHOUT ONE", name.to_ascii_uppercase(), error),
                Err(error) => mind::println!("[SHELL] {}: THE STATION DID NOT ANSWER FOR A READING CLIENT ({:?}); IT RUNS WITHOUT ONE", name.to_ascii_uppercase(), error),
            }
        }
        // A program that asks for the network gets what the policy broker grants it, or runs without (issue 102).
        let mut network = None;
        if network_wanted {
            match net::grant(&mut self.term, name, SCOPE_RECEIVE, |cap| match lend(SLOT_NETWORK, cap) { Ok(Ok(())) => Ok(()), Err(error) | Ok(Err(error)) => Err(error) }) {
                Ok(badge) => network = badge,
                Err(error) => { let _ = loader::abort(Endpoint::LOADER, session); return Err(error); }
            }
        }
        // Copies without the right to badge: the TLS client badged BADGE_TLS_NO_DEVICE, so a program cannot sign in as the
        // device (351-APP-0083), while the shell keeps its own for `https -c`; the SSH service's as it is.
        let clients = [(tls, SLOT_TLS, mind::network::BADGE_TLS_NO_DEVICE), (ssh, SLOT_SSH, 0)];
        for (_, slot, badge) in clients.into_iter().filter(|c| c.0 && network.is_some()) {
            let copy = if badge != 0 { mind::ipc::mint_badged(slot, CAP_WRITE | CAP_GRANT, badge) } else { mind::ipc::mint(slot, CAP_WRITE | CAP_GRANT, 0, 0) };
            let lent = copy.map(|copy| { let lent = lend(slot, copy); let _ = mind::ipc::drop_cap(copy); lent }); // the loader holds its copy
            if let Ok(Ok(Err(error))) | Ok(Err(error)) | Err(error) = lent { let _ = loader::abort(Endpoint::LOADER, session); return Err(error); }
        }
        if counters {
            // Without room for the copy the program runs without it, and says so.
            if let Ok(copy) = mind::ipc::mint_badged(SLOT_NET, CAP_WRITE | CAP_GRANT, mind::network::BADGE_COUNTERS) {
                let _ = lend(SLOT_NET, copy);
                let _ = mind::ipc::drop_cap(copy); // the loader holds its copy
            }
        }
        // Last, and not needed to start: a launch session holds 5 grants (requests-KRN.md); without it the program
        // runs, as from a console.
        if commands {
            if let Ok(client) = self.commands_client() { let _ = lend(SLOT_SHELL, client); let _ = mind::ipc::drop_cap(client); } // the loader holds its copy
        }
        if secret_line {
            match self.secret_client() {
                Ok(client) => { let _ = lend(SLOT_SHELL, client); let _ = mind::ipc::drop_cap(client); }
                Err(error) => mind::println!("[SHELL] {} RUNS WITHOUT ITS SECRET LINE'S CLIENT: {:?}", name, error),
            }
        }
        // The battery after them, where there is room: a window manager without it asks the shell (shell.wit 1.4).
        if battery { let _ = lend(SLOT_BATTERY, SLOT_BATTERY); }
        // The bench client: without it the program takes its commands from its own console alone.
        let bench_refused = if bench_asked && bench_refused.is_none() && !matches!(lend(SLOT_BENCH, SLOT_BENCH), Ok(Ok(()))) { Some("NO GRANT LEFT FOR IT") } else { bench_refused };
        // `nnd`'s client: the shell keeps the copy until the program has ended, and refuses the start when no badge is
        // free (docs/nn/runtime.md section 1). Without `nnd`'s answer to `retire-all` yet, the program runs without it.
        let nn = if !nn { None } else {
            let lent = nnctl::mint(&mut self.nn).and_then(|copy| match copy {
                Some((badge, copy)) => match lend(SLOT_NN, copy) {
                    Ok(Ok(())) => Ok(Some((badge, copy))),
                    Err(error) | Ok(Err(error)) => { nnctl::failed(&mut self.nn, badge, copy); Err(error) }
                },
                None => { mind::println!("[SHELL] NND HAS NOT ANSWERED RETIRE-ALL YET: {} RUNS WITHOUT ITS CLIENT", name); Ok(None) }
            });
            match lent { Ok(lent) => lent, Err(error) => { let _ = loader::abort(Endpoint::LOADER, session); return Err(error); } }
        };
        let pid = match self.commit(session, front) {
            Ok(pid) => pid,
            Err(error) => { if let Some((badge, copy)) = nn { nnctl::failed(&mut self.nn, badge, copy); } return Err(error); }
        };
        if let Some((badge, copy)) = nn { self.nn.lent(badge, pid, copy); }
        if let Some(badge) = network { net::bind(badge, pid); }
        // A worker of its own it has from the loader (more::WORKER, 000-KRN-0448): nothing is lent for it.
        if more & !mind::process::more::WORKER.0 != 0 {
            let microphone = if microphone_asked { microphone_refused.unwrap_or("MICROPHONE LENT") } else { "" };
            let said = if bench_asked { bench_refused.unwrap_or("BENCH CLIENT LENT") } else if microphone_asked { "" } else { "NOTHING KNOWN HERE" };
            self.note(format_args!("{} PID {} ASKS IN ITS SECOND WORD {:#x}: {}{}{}", name.to_ascii_uppercase(), pid, more, said, if said.is_empty() || microphone.is_empty() { "" } else { ", " }, microphone));
        }
        // A window manager with the shell's commands: its Settings set the clock at once (000-APP-0060). PIDs are never
        // reused, so an ended one names no other program.
        if window_manager && commands {
            self.managers.retain(|&old| mind::process::alive(old));
            self.managers.push(pid);
        }
        self.windowed = in_window.then_some(pid);
        // Whether it has a screen, as the loader's notes say: one ended and reaped before `started()` is told by it.
        self.screened = (!needs.console && !mind::process::console_run(requests, args)).then_some(pid);
        Ok(pid)
    }

    // The commit of a launch session, in front only from the console shown; refused (`rights`) when the shell is not
    // in front: started as before.
    fn commit(&mut self, session: u32, front: bool) -> Result<u64, Error> {
        let failed = loader_error;
        Ok(if let Some(bytes) = self.piped.take() {
            // After `|` (000-APP-0074): started with a text input, whose writer the main loop fills and closes.
            let mut asked = loader::commit_with_input(Endpoint::LOADER, session, front && self.active == self.shown, SCOPE_RECEIVE)?;
            if asked == Err(loader::Error::Rights) { asked = loader::commit_with_input(Endpoint::LOADER, session, false, SCOPE_RECEIVE)?; }
            asked.map_err(failed)?;
            let copy = mind::ipc::mint(SCOPE_RECEIVE, u8::MAX, 0, 0); // SCOPE_RECEIVE takes the next start's scope
            let _ = mind::ipc::drop_cap(SCOPE_RECEIVE);
            let writer = copy.ok().and_then(mind::io::Writer::new).ok_or(Error::Invalid)?;
            let pid = writer.reader();
            self.feed = Some((writer, bytes, 0));
            self.feed_more();
            pid
        } else {
            let committed = if front && self.active == self.shown {
                match loader::commit_in_front(Endpoint::LOADER, session)? { Err(loader::Error::Rights) => loader::commit(Endpoint::LOADER, session)?, other => other }
            } else { loader::commit(Endpoint::LOADER, session)? };
            committed.map_err(failed)?
        })
    }

    // After a start: a program with a screen takes the focus (its output since start is kept); a console program runs
    // in the shell, which shows its output and waits for it.
    // A program that has already exited is named as the loader names tasks; a console program's output is kept.
    fn started(&mut self, pid: u64, name: &[u8], background: bool) {
        let (list, count) = tasks();
        let task = list[..count].iter().find(|t| t.pid == pid);
        let file = name.rsplit(|&b| b == b'/').next().unwrap_or(name);
        let stem = if file.len() > 4 && file[file.len() - 4..].eq_ignore_ascii_case(b".elf") { &file[..file.len() - 4] } else { file };
        // Started from the shell's window in a window of its own: the window's session goes on (211-APP-0040).
        let windowed = self.windowed.take() == Some(pid);
        // The shell's notice, not the program's output: on the screen while that goes into a file (000-APP-0074), and
        // nowhere while a script captures it.
        if !self.captured {
            let held = if self.redirecting { self.term.capture.take() } else { None };
            let _ = write!(self.term, "STARTED PID={} NAME=", pid);
            match task { Some(t) => { let _ = write!(self.term, "{}", label(&t.name)); } None => for &b in stem { self.term.print_char(b.to_ascii_lowercase()); } }
            let _ = writeln!(self.term, " {}", if windowed { "IN A WINDOW" } else if background { "BACKGROUND" } else { "FOREGROUND" });
            if self.redirecting { self.term.capture = held; }
        }
        self.owners[self.next_owner] = (pid, self.active as u8);
        self.next_owner = (self.next_owner + 1) % OWNERS;
        if background || windowed { return; }
        // One with a screen that ended, and was perhaps reaped already, before it was in front (NET's reports,
        // 000-APP-0133): its lines and its exit notice come before the prompt, as when the focus succeeds; the notice is
        // waited for NOTICE_MS at most.
        let screened = self.screened.take() == Some(pid);
        let gone = |shell: &mut Self| {
            shell.focused = Some(pid); shell.line_start = true;
            shell.gone_front = Some((pid, mind::time::uptime_ms() as u64));
            mind::println!("[SHELL] PID {} ENDED BEFORE IT WAS IN FRONT: ITS EXIT NOTICE COMES BEFORE THE PROMPT", pid);
        };
        match task {
            Some(t) if t.screen != 0 && is_window(self.active) => {} // behind the manager: `fg` from a console
            Some(t) if t.screen != 0 => { if self.focus(pid, true).is_err() && !mind::process::alive(pid) { gone(self); } }
            Some(t) if t.service != 0 => {}
            None if screened && !is_window(self.active) => gone(self),
            _ => self.console = Some(pid),
        }
    }

    // `<program> --help` (or another help key, 000-APP-0054): a console program prints its own text into the shell; one
    // with a screen would print it out of sight — it exits before it is in front, and its output goes with it — so the
    // shell shows the same text from the program's file instead of starting it.
    fn help_instead(&mut self, name: &[u8], args: &[u8]) -> bool {
        if !mind::process::asks_help(core::str::from_utf8(args).unwrap_or("")) { return false; }
        let Ok(name) = core::str::from_utf8(name) else { return false };
        let console = loader::inspect_requests(Endpoint::LOADER, name).ok().and_then(Result::ok).is_some_and(|r| r & mind::process::REQUEST_CONSOLE != 0);
        !console && programs::show_about(&mut self.term, name)
    }

    // `ssh --key` (265-APP-0169): the device's public key, which keystore gives any of its clients.
    fn ssh_key(&mut self) {
        if mind::dev::cap_info(SLOT_PASSPHRASE).0 != CAP_KIND_ENDPOINT { return self.report("NO KEYSTORE CLIENT IN THIS SESSION: USE A CONSOLE (CTRL+ALT+F1)"); }
        match mind::idl::keystore::public_key(Endpoint(SLOT_PASSPHRASE)) {
            Ok(Ok(key)) => match <[u8; 32]>::try_from(key.as_slice()) {
                Ok(key) => { let _ = writeln!(self.term, "{}", sshkey::line(&key, &machine_name_now().0)); }
                Err(_) => self.report("KEYSTORE GAVE A KEY OF ANOTHER SIZE"),
            },
            Ok(Err(mind::idl::keystore::Error::NoKey)) => self.report("NO DEVICE KEY (WITHOUT A RANDOM SOURCE KEYSTORE MAKES NONE; A PASSPHRASE MAY BE WAITED FOR)"),
            Ok(Err(error)) => { let _ = writeln!(self.term, "ERROR: KEYSTORE: {:?}", error); }
            Err(_) => self.report("KEYSTORE DOES NOT ANSWER"),
        }
    }

    // `run PATH.mapp …` (105000-APP-0370): the package in `mindvm`, with what the line names alone.
    fn run_package(&mut self, name: &[u8], args: &[u8], background: bool) {
        let (Ok(name), Ok(args)) = (core::str::from_utf8(name), core::str::from_utf8(args)) else { return self.report("NOT UTF-8") };
        let path = self.path(name);
        let mut head = [0u8; mapp::MAGIC.len()];
        match mind::fs::File::open(&path).and_then(|file| file.read_at(0, &mut head)) {
            Ok(got) if &head[..got] == mapp::MAGIC => {}
            Ok(_) => return self.report(&alloc::format!("{}: NOT A .MAPP PACKAGE", mind::path::shown(&path))),
            Err(e) => return self.report(&alloc::format!("{}: {}", mind::path::shown(&path), files::text(e))),
        }
        let launch = mapp::launch(&path, args, |word| self.path(word));
        mind::println!("[SHELL] {} {}", mind::path::shown(&path), launch.lent());
        let line = launch.args.clone();
        self.package = Some(launch);
        self.run_program(b"mindvm", line.as_bytes(), background);
        self.package = None;
    }

    fn run_program(&mut self, name: &[u8], args: &[u8], background: bool) {
        let service = BOOT_SERVICES.iter().chain(SERVICE_INSTANCES.iter()).any(|s| s.as_bytes().eq_ignore_ascii_case(name));
        let started = if background { self.start(name, args, service) } else { self.start_front(name, args, service) };
        match started {
            Ok(pid) => self.started(pid, name, background),
            Err(error) => self.report(error_text(error, service)),
        }
    }

    // More of a piped program's text input, as much as its queue takes; closed once all of it went, dropped if it ended.
    fn feed_more(&mut self) {
        let Some((writer, bytes, at)) = self.feed.as_mut() else { return };
        while *at < bytes.len() {
            match writer.write_some(&bytes[*at..]) { Ok(0) => return, Ok(n) => *at += n, Err(_) => { self.feed = None; return; } }
        }
        if let Some((writer, _, _)) = self.feed.take() { let _ = writer.close(); }
    }

    // Output of the console program running in the shell; when it has exited, its last output and the prompt.
    fn pump_console(&mut self, pid: u64) {
        let mut buffer = [0u8; 1024];
        // While captured, 32 KiB at most: the capture keeps more, and its reader empties it between calls.
        let mut room = if self.term.capture.is_some() { 32 } else { usize::MAX };
        while let Ok(len @ 1..) = control::console(pid, &mut buffer) {
            for &byte in &buffer[..len] { self.term.print_char(byte); }
            room -= 1;
            if room == 0 { return; }
        }
        if mind::process::alive(pid) { return; }
        while let Ok(len @ 1..) = control::console(pid, &mut buffer) { for &byte in &buffer[..len] { self.term.print_char(byte); } }
        self.console = None;
        if self.term.position().col != 0 { self.term.print_char(b'\n'); }
        self.prompt();
    }

    // A program of the disk's, which reads a text input, or why `sign` cannot feed `line` (000-APP-0074).
    fn reads_input(&self, line: &str, sign: &str) -> Result<(), alloc::string::String> {
        let word = line.split_whitespace().next().unwrap_or("");
        if COMMANDS.iter().any(|c| c.eq_ignore_ascii_case(word)) || msh::is_statement(line.as_bytes()) || msh::is_script(word.as_bytes()) {
            return Err(alloc::format!("{} FEEDS A PROGRAM (GREP …), NOT THE SHELL'S {}", sign, word.to_ascii_uppercase()));
        }
        Ok(())
    }

    // `command | program [| program …]` (000-APP-0074): what the command prints becomes the next program's text input,
    // and a line that starts `ERROR: ` comes onto the screen. Each program before the last runs to its end, which Esc
    // or Ctrl+C brings sooner; a program after `|` is one of the disk's, not a command of the shell's.
    fn piped_line(&mut self, split: pipe::Split) {
        if let Some(why) = pipe::readers(split).find_map(|reader| self.reads_input(reader, "|").err()) { return self.report(&why); }
        self.piped_stage(split, None);
    }

    // One `|` of the line: `split.writer`, with `input` as its text input after an earlier `|`, gathered for the rest.
    fn piped_stage(&mut self, split: pipe::Split, input: Option<alloc::vec::Vec<u8>>) {
        let outer = self.term.capture.replace(alloc::vec::Vec::new());
        let quiet = core::mem::replace(&mut self.redirecting, true);
        self.piped = input;
        self.command(split.writer.as_bytes());
        self.piped = None;
        let (mut lines, mut out, mut shown) = (redirect::Lines::default(), alloc::vec::Vec::new(), alloc::vec::Vec::new());
        loop {
            let printed = self.term.capture.replace(alloc::vec::Vec::new()).unwrap_or_default();
            lines.feed(&printed, &mut out, &mut shown);
            let Some(pid) = self.console else { break };
            self.feed_more();
            self.pump_console(pid);
            if self.console.is_some() {
                if msh::interrupted(self) { let _ = control::kill(pid); }
                mind::time::sleep(10);
            }
        }
        lines.finish(&mut out, &mut shown);
        (self.term.capture, self.redirecting) = (outer, quiet);
        for &byte in &shown { self.term.print_char(byte); }
        if let Ok(Some(next)) = pipe::split(split.reader) { return self.piped_stage(next, Some(out)); }
        self.piped = Some(out);
        self.command(split.reader.as_bytes());
        self.piped = None; // a program that did not start leaves nothing for the next
    }

    // `program < file` (000-APP-0074): the file, taken from the current directory, is the program's text input.
    fn input_line(&mut self, split: redirect::Input) {
        if let Err(why) = self.reads_input(split.command, "<") { return self.report(&why); }
        let path = self.path(split.file);
        let read = mind::fs::File::open(&path).and_then(|file| {
            if file.size() > INPUT_MAX { return Ok(None); }
            let mut bytes = alloc::vec![0u8; file.size()];
            let got = file.read_at(0, &mut bytes)?;
            bytes.truncate(got);
            Ok(Some(bytes))
        });
        match read {
            Ok(Some(bytes)) => self.piped = Some(bytes),
            Ok(None) => return self.report(&alloc::format!("< {}: LARGER THAN {} KiB, WHAT < GIVES A PROGRAM", mind::path::shown(&path), INPUT_MAX >> 10)),
            Err(e) => return self.report(&alloc::format!("< {}: {}", mind::path::shown(&path), files::text(e))),
        }
        self.command(split.command.as_bytes());
        self.piped = None; // a program that did not start leaves nothing for the next
    }

    // `command > file` and `>> file` (000-APP-0074): what the command prints goes into the file, taken from the current
    // directory; a line that starts `ERROR: ` comes onto the screen. A console program it starts runs to its end, which
    // Esc or Ctrl+C brings sooner.
    fn redirected(&mut self, split: redirect::Split) {
        use mind::fs::{File, MODE_CREATE, MODE_WRITE};
        let path = self.path(split.file);
        let sign = if split.append { ">>" } else { ">" };
        let opened = if split.append { File::open_mode(&path, MODE_WRITE | MODE_CREATE).map(|mut f| { let end = f.size(); f.seek(end); f }) } else { File::create(&path) };
        let mut file = match opened { Ok(f) => f, Err(e) => return self.report(&alloc::format!("{} {}: {}", sign, mind::path::shown(&path), files::text(e))) };
        let outer = self.term.capture.replace(alloc::vec::Vec::new());
        let quiet = core::mem::replace(&mut self.redirecting, true);
        let front = self.focused;
        self.command(split.command.as_bytes());
        let (mut lines, mut out, mut shown) = (redirect::Lines::default(), alloc::vec::Vec::new(), alloc::vec::Vec::new());
        let (mut written, mut failed) = (0usize, None);
        let mut put = |out: &mut alloc::vec::Vec<u8>| {
            if failed.is_none() && !out.is_empty() { match file.write(out) { Ok(n) => written += n, Err(e) => failed = Some(e) } }
            out.clear();
        };
        loop {
            let printed = self.term.capture.replace(alloc::vec::Vec::new()).unwrap_or_default();
            lines.feed(&printed, &mut out, &mut shown);
            put(&mut out);
            let Some(pid) = self.console else { break };
            self.feed_more();
            self.pump_console(pid);
            if self.console.is_some() {
                if msh::interrupted(self) { let _ = control::kill(pid); }
                mind::time::sleep(10);
            }
        }
        lines.finish(&mut out, &mut shown);
        put(&mut out);
        let failed = failed.or_else(|| file.flush().err());
        (self.term.capture, self.redirecting) = (outer, quiet);
        for &byte in &shown { self.term.print_char(byte); }
        if self.focused.is_some() && self.focused != front { self.report("THE PROGRAM HAS A SCREEN: WHAT IT SHOWS IS NOT IN THE FILE"); }
        match failed {
            None => { let _ = writeln!(self.term, "{} BYTES {} {}", written, if split.append { "ADDED TO" } else { "WRITTEN TO" }, mind::path::shown(&path)); }
            Some(e) => self.report(&alloc::format!("{} {}: {}", sign, mind::path::shown(&path), files::text(e))),
        }
    }

    fn command(&mut self, line: &[u8]) {
        let line = line.trim_ascii();
        let split = line.iter().position(|b| b.is_ascii_whitespace()).unwrap_or(line.len());
        let (cmd, args) = (&line[..split], line[split..].trim_ascii());
        let is = |name: &[u8]| cmd.eq_ignore_ascii_case(name);
        if cmd.is_empty() { return; }
        // msh (issue 094): its statements at the prompt, `msh` and script files.
        if msh::is_statement(line) { return msh::statement(self, line); }
        // `command > file`, `command >> file` (000-APP-0074).
        match redirect::split(core::str::from_utf8(line).unwrap_or("")) {
            Ok(Some(split)) => return self.redirected(split),
            Err(why) => return self.report(why),
            Ok(None) => {}
        }
        // `command | program` (000-APP-0074): the command's output, the program's text input.
        match pipe::split(core::str::from_utf8(line).unwrap_or("")) {
            Ok(Some(split)) => return self.piped_line(split),
            Err(why) => return self.report(why),
            Ok(None) => {}
        }
        // `program < file` (000-APP-0074): the file, the program's text input.
        match redirect::input(core::str::from_utf8(line).unwrap_or("")) {
            Ok(Some(split)) => return self.input_line(split),
            Err(why) => return self.report(why),
            Ok(None) => {}
        }
        // `<command> <help key>` (000-APP-0054): the command's lines of `help`, as every program answers the same keys.
        if mind::process::asks_help(core::str::from_utf8(args).unwrap_or("")) && programs::is_command(cmd, HELP) { return programs::help(&mut self.term, cmd, HELP); }
        if is(b"msh") { return msh::command(self, args); }
        if msh::is_script(cmd) { return msh::command(self, line); }
        // `linux [--caps] <path> [arguments] [&]`: a static-pie Linux x86_64 program under linuxrt (000-LNK-0064); not in
        // COMMANDS, so `<` and `|` feed it as they feed a program of the disk's.
        if is(b"linux") {
            let (words, background) = if let Some(rest) = args.strip_suffix(b"&") { (rest.trim_ascii(), true) } else { (args, false) };
            let (caps, words) = match words.strip_prefix(b"--caps") { Some(rest) if rest.first().is_none_or(u8::is_ascii_whitespace) => (true, rest.trim_ascii()), _ => (false, words) };
            let split = words.iter().position(|b| b.is_ascii_whitespace()).unwrap_or(words.len());
            let (name, program_args) = (&words[..split], words[split..].trim_ascii());
            if name.is_empty() { return self.report("USAGE: LINUX [--CAPS] <PATH> [ARGUMENTS] [&]"); }
            self.linux = 1 + caps as u8;
            self.run_program(name, program_args, background);
            self.linux = 0;
            return;
        }
        if is(b"run") || is(b"boot") {
            let (words, background) = if is(b"boot") {
                if !args.is_empty() { return self.report("BOOT TAKES NO ARGUMENTS"); }
                (&b"app"[..], false)
            } else if let Some(rest) = args.strip_suffix(b"&") { (rest.trim_ascii(), true) } else { (args, false) };
            // run [-d <domain>] <name> [arguments] [&]: -d, in a memory domain of the shell's (312-APP-0134).
            let (domain, words) = match domainrun::split(core::str::from_utf8(words).unwrap_or("")) {
                Ok(Some((id, rest))) => (Some(id), rest.as_bytes()),
                Ok(None) => (None, words),
                Err(()) => return self.report(domainrun::USAGE),
            };
            let split = words.iter().position(|b| b.is_ascii_whitespace()).unwrap_or(words.len());
            let (name, program_args) = (&words[..split], words[split..].trim_ascii());
            if name.is_empty() { let _ = writeln!(self.term, "USAGE: RUN <NAME> [ARGUMENTS] [&]"); return programs::list(&mut self.term, false, ""); }
            // A path, as an installed application's under data/apps/ (750-KRN-0169), as long as the loader takes it.
            if name.contains(&b'/') && name.len() > PROGRAM_PATH_MAX { return self.report("PROGRAM PATH TOO LONG (63 BYTES AT MOST)"); }
            if !name.contains(&b'/') && name.len() > NAME_MAX { return self.report("PROGRAM NAME TOO LONG"); }
            if program_args.len() > ARGS_MAX { return self.report("ARGUMENTS TOO LONG"); }
            self.domain = domain;
            if mapp::named(name) { self.run_package(name, program_args, background); }
            else if !self.help_instead(name, program_args) { self.run_program(name, program_args, background); }
            self.domain = None;
        } else if is(b"cd") || is(b"pwd") {
            // The current directory (000-APP-0066): paths that name no volume start there.
            let Ok(text) = core::str::from_utf8(args) else { return self.report("NOT UTF-8") };
            if is(b"pwd") {
                if !text.is_empty() { return self.report("THIS COMMAND TAKES NO ARGUMENTS"); }
                let _ = writeln!(self.term, "{}", mind::path::shown(&self.cwd));
                return;
            }
            if text.split_whitespace().count() > 1 { return self.report("USAGE: CD [DIRECTORY] (CD: THE BOOT DISK'S ROOT; CD ..: UP)"); }
            let target = if text.is_empty() { String::new() } else { self.path(text) };
            let (volume, dir) = mind::fs::split(&target);
            let found = if dir.is_empty() { mind::fs::Dir::root(volume).map(|_| ()) } else {
                mind::fs::metadata(&target).and_then(|m| if m.is_dir { Ok(()) } else { Err(mind::fs::Error::NotDirectory) })
            };
            match found {
                Ok(()) => self.cwd = target,
                Err(error) => { let _ = writeln!(self.term, "ERROR: CD {}: {}", mind::path::shown(&target), files::text(error)); }
            }
        } else if is(b"ls") {
            let path = self.path(core::str::from_utf8(args).unwrap_or(""));
            files::ls(&mut self.term, path.as_bytes());
        } else if is(b"cat") || is(b"mkdir") || is(b"rm") || is(b"mv") || (is(b"write") && args.iter().any(u8::is_ascii_whitespace)) {
            // `write` without a text is the program of that name, the editor of documents (258-APP-0339).
            if args.is_empty() { return self.report("EXPECTED A PATH"); }
            // The paths taken from the current directory: write's first word, every word of the others.
            let text = core::str::from_utf8(args).unwrap_or("");
            let resolved = if is(b"write") {
                let (path, body) = text.split_once(char::is_whitespace).unwrap_or((text, ""));
                alloc::format!("{} {}", self.path(path), body)
            } else { text.split_whitespace().map(|w| self.path(w)).collect::<alloc::vec::Vec<_>>().join(" ") };
            let args = resolved.trim_end().as_bytes();
            if is(b"cat") { files::cat(&mut self.term, args) } else if is(b"write") { files::write(&mut self.term, args) }
            else { files::change(&mut self.term, if is(b"mkdir") { "MKDIR" } else if is(b"rm") { "RM" } else { "MV" }, args) }
        } else if is(b"sync") {
            files::sync(&mut self.term);
        } else if is(b"logger") {
            // A line in the system log; logd records the shell as its source whatever the text says.
            let Ok(text) = core::str::from_utf8(args) else { return self.report("NOT UTF-8") };
            if text.is_empty() { return self.report("EXPECTED A TEXT"); }
            match mind::log::write(mind::log::INFO, text) { Ok(()) => { let _ = writeln!(self.term, "LOGGED"); } Err(_) => self.report("NO SYSTEM LOG") }
        } else if is(b"caps") && args.is_empty() {
            // Without a PID: the caps tool (capabilities and their derivation tree).
            self.run_program(b"caps", b"", false);
        } else if is(b"pmap") || is(b"caps") || (is(b"stat") && pid_arg(args).is_some()) {
            // `stat <id>`: task details; `stat <class> [pid]`: the kernel's records (below).
            let Some(pid) = pid_arg(args) else { return self.report("EXPECTED ONE POSITIVE PID") };
            if is(b"pmap") { observe::pmap(&mut self.term, pid) } else if is(b"caps") { observe::caps(&mut self.term, pid) } else { observe::task_details(&mut self.term, pid) }
        } else if is(b"fg") || is(b"kill") || is(b"logs") {
            // fg also takes a program's name (the maintainer's request, 2026-10-22): one word that is no number; several
            // of that name are listed.
            let name = is(b"fg") && !args.is_empty() && !args.starts_with(b"-") && !args.iter().all(u8::is_ascii_digit) && !args.iter().any(u8::is_ascii_whitespace);
            let named = if name { self.named(core::str::from_utf8(args).unwrap_or("")) } else { None };
            let Some(pid) = pid_arg(args).or(named) else {
                // A name that picks none or several was answered by `named`.
                if !name { self.report("EXPECTED ONE POSITIVE PID"); }
                return;
            };
            let missing = |error: Error| if error == Error::NotFound { "NO SUCH PID" } else { "SERVICE HAS NO SCREEN" };
            if is(b"fg") {
                if pid == self.own { return self.report("THIS IS THE SHELL"); }
                if is_window(self.active) { return self.report("FG WORKS IN A CONSOLE (CTRL+ALT+F1…F4): THE SHELL'S WINDOW HAS NO SCREEN TO GIVE"); }
                match self.focus(pid, false) {
                    Ok(()) => { let _ = writeln!(self.term, "FOREGROUND PID={} (CTRL+Z: SHELL, ESC: EXIT)", pid); }
                    Err(error) => self.report(missing(error)),
                }
            } else if is(b"kill") {
                match control::kill(pid) { Ok(()) => { let _ = writeln!(self.term, "KILLED PID={}", pid); } Err(error) => self.report(missing(error)) }
            } else {
                let mut buffer = [0u8; 4096];
                match control::logs(pid, &mut buffer) {
                    Ok(len) => {
                        let _ = writeln!(self.term, "LOGS PID={} (LAST 4096 BYTES, DRAINED):", pid);
                        for &byte in &buffer[..len] { self.term.print_char(byte); }
                        let _ = writeln!(self.term, "\nEND LOGS");
                    }
                    Err(error) => self.report(missing(error)),
                }
            }
        } else if !args.is_empty() && [&b"cpus"[..], b"faults", b"ps", b"quotas", b"clear", b"stop", b"heap", b"time", b"date", b"free", b"physmap", b"irqs", b"devices", b"endpoints", b"battery"].iter().any(|c| is(c))
                  && !(is(b"date") && matches!(args.split(|&b| b == b' ').next(), Some(b"set" | b"zone"))) {
            self.report("THIS COMMAND TAKES NO ARGUMENTS");
        } else if is(b"help") {
            if args.is_empty() { let _ = write!(self.term, "{}", HELP); } else { programs::help(&mut self.term, args, HELP); }
        } else if is(b"list") {
            // list [-l] [mask...]: `list a*` shows the programs whose names start with a.
            let text = core::str::from_utf8(args).unwrap_or("");
            let long = text.split_whitespace().any(|w| w.eq_ignore_ascii_case("-l"));
            if text.split_whitespace().any(|w| w.starts_with('-') && !w.eq_ignore_ascii_case("-l")) { return self.report("USAGE: LIST [-L] [MASK] (LIST A*: THE PROGRAMS STARTING WITH A)"); }
            let mut masks = mind::util::FixedBuf::<128>::new();
            for word in text.split_whitespace().filter(|w| !w.eq_ignore_ascii_case("-l")) { let _ = write!(masks, "{} ", word); }
            programs::list(&mut self.term, long, core::str::from_utf8(masks.as_bytes()).unwrap_or("").trim());
        } else if is(b"cpus") {
            observe::cpus(&mut self.term);
        } else if is(b"free") {
            observe::free(&mut self.term);
        } else if is(b"physmap") {
            observe::physmap(&mut self.term);
        } else if is(b"irqs") {
            observe::irqs(&mut self.term);
        } else if is(b"devices") {
            observe::devices(&mut self.term);
        } else if is(b"endpoints") {
            observe::endpoints(&mut self.term);
        } else if is(b"faults") {
            let mut faults = [FaultInfo::default(); 16];
            let count = control::faults(&mut faults).unwrap_or(0);
            for f in &faults[..count] { let _ = writeln!(self.term, "FAULT PID={} CPU={} VECTOR={} ERROR={:#x} RIP={:#x} ADDR={:#x}", f.pid, f.cpu, f.vector, f.error, f.rip, f.address); }
        } else if is(b"quotas") {
            // Quotas delegated at spawn (MC-1.7): tasks reserved by live children, endpoints created or delegated.
            let _ = writeln!(self.term, "PID NAME TASKS ENDPOINTS");
            let (list, count) = tasks();
            for t in &list[..count] { let _ = writeln!(self.term, "{} {} {}/{} {}/{}", t.pid, label(&t.name), t.used_tasks, t.quota_tasks, t.used_endpoints, t.quota_endpoints); }
        } else if is(b"ps") {
            let _ = writeln!(self.term, "PID NAME STATE FOCUS CPU RUNS CPU_TICKS SYSCALLS");
            let (list, count) = tasks();
            for t in &list[..count] {
                let _ = write!(self.term, "{} {} {} {} {} {} {} {}", t.pid, label(&t.name), label(&t.state), if t.focus != 0 { "FG" } else { "BG" }, t.cpu, t.runs, t.ticks, t.calls);
                let _ = match self.owner(t.pid) { Some(console) => writeln!(self.term, " CONSOLE={}", console + 1), None => writeln!(self.term) };
            }
            let _ = writeln!(self.term, "{} TASK(S); SHELL PID={}; NO FIXED LIMIT: MEMORY AND QUOTAS DECIDE", count, self.own);
        } else if is(b"clear") {
            self.term.clear();
        } else if is(b"reboot") {
            // Keys in the shell's window come through the window manager: it asks first.
            if is_window(self.active) && !self.unasked && !msh::ask(self, "RESTART THE MACHINE?") { return; }
            power::reboot(&mut self.term, args);
        } else if is(b"poweroff") || is(b"shutdown") {
            if is_window(self.active) && !self.unasked && !msh::ask(self, "TURN THE MACHINE OFF?") { return; }
            power::poweroff(&mut self.term, args);
        } else if is(b"voice") {
            self.voice_command(args);
        } else if is(b"keymap") {
            keymap::command(&mut self.term, args);
        } else if is(b"screen") {
            // The second screen and how the first is shown on it (213-APP-0158, display.wit 1.4).
            screenctl::command(self, args);
        } else if is(b"screenshot") {
            let asked = match screenshot::parse(args) { Ok(asked) => asked, Err(usage) => { let _ = writeln!(self.term, "{}", usage); return; } };
            let file = if !asked.file.is_empty() && mind::path::relative(&asked.file) { self.path(&asked.file) } else { asked.file };
            if asked.delay_ms == 0 { screenshot::command(&mut self.term, &file, SCOPE_RECEIVE); return; }
            // Later, the shell going on meanwhile, so the screen can be arranged (000-APP-0089).
            let _ = writeln!(self.term, "SCREENSHOT IN {} S{}", asked.delay_ms / 1000, if file.is_empty() { String::new() } else { alloc::format!(": {}", file) });
            self.shot = Some((mind::time::uptime_ms() as u64 + asked.delay_ms, file));
        } else if is(b"stop") {
            if is_window(self.active) && !self.unasked && !msh::ask(self, "HALT THE SYSTEM?") { return; }
            files::flush_all(); // what vfs_server still caches goes to the disks first
            let _ = writeln!(self.term, "SYSTEM HALTED. CPU GOING TO SLEEP...");
            control::halt();
        } else if is(b"battery") {
            power::battery(&mut self.term);
        } else if is(b"nn") {
            // `nn run <id> <file>` (262-APP-0112): the file of rows, from the current directory, read first.
            let file = nnrows::run_file(core::str::from_utf8(args).unwrap_or("")).map(|word| {
                let path = self.path(word);
                mind::fs::File::open(&path).and_then(|file| {
                    if file.size() > INPUT_MAX { return Ok(None); }
                    let mut bytes = alloc::vec![0u8; file.size()];
                    let got = file.read_at(0, &mut bytes)?;
                    bytes.truncate(got);
                    Ok(Some(bytes))
                }).map_err(|e| alloc::format!("{}: {}", mind::path::shown(&path), files::text(e)))
                  .and_then(|bytes| bytes.ok_or_else(|| alloc::format!("{}: LARGER THAN {} KiB", mind::path::shown(&path), INPUT_MAX >> 10)))
            });
            nnctl::command(&mut self.term, &self.nn, args, file);
        } else if is(b"hostname") {
            self.hostname(args);
        } else if is(b"passphrase") {
            // keystore's passphrase, typed with no echo after it (308-APP-0130).
            passctl::command(self, args);
        } else if is(b"volume") || is(b"mic") {
            // The levels through the shell's audio client (000-APP-0076, 000-APP-0077), kept in data/sound.conf.
            match soundctl::command(is(b"mic"), core::str::from_utf8(args).unwrap_or("")) {
                Ok(line) => { let _ = writeln!(self.term, "{}", line); }
                Err(why) => self.report(&why),
            }
        } else if is(b"date") {
            // `date zone [offset]` (000-APP-0099): the zone the clocks show the time in, kept in data/clock.conf.
            if let Some(rest) = args.strip_prefix(b"zone") {
                let text = core::str::from_utf8(rest).unwrap_or("").trim();
                if text.is_empty() { let _ = writeln!(self.term, "ZONE: {} (THE RTC KEEPS UTC; DATE ZONE +03:00 SETS IT)", mind::rtc::zone()); return; }
                let Some(zone) = mind::rtc::Zone::parse(text) else { self.report("USAGE: DATE ZONE [+HH:MM | -HH:MM | UTC] (UTC-12:00 TO UTC+14:00, NO SUMMER TIME)"); return; };
                match clockzone::set(zone) { Ok(line) => { let _ = writeln!(self.term, "{}", line); } Err(why) => { self.report(why); return; } }
            }
            // `date set`: the shell's rtc client carries the setting badge (rtc.wit 1.2, 211-APP-0042); the time typed
            // is local, in the zone, and the RTC keeps UTC (rtc.wit 1.3).
            if let Some(setting) = args.strip_prefix(b"set") {
                let text = core::str::from_utf8(setting).unwrap_or("");
                let Some((days, seconds)) = mind::rtc::parse_setting(text) else { self.report("USAGE: DATE SET YYYY-MM-DD HH:MM[:SS] (2000-01-01 TO 2099-12-31)"); return; };
                let zone = mind::rtc::zone();
                let Some((days, seconds)) = zone.utc(days, seconds) else { self.report("THAT TIME IS BEFORE 2000-01-01 UTC, WHICH THE CLOCK DOES NOT TAKE"); return; };
                match mind::idl::rtc::set(Endpoint::RTC, days, seconds) {
                    Ok(Ok(())) => { let _ = writeln!(self.term, "CLOCK SET, IN {} (THE RTC KEEPS UTC).", zone); }
                    Ok(Err(mind::idl::rtc::Error::Rights)) => { self.report("ONLY THE SHELL'S RTC CLIENT MAY SET THE CLOCK"); return; }
                    Ok(Err(mind::idl::rtc::Error::Invalid)) => { self.report("THE CLOCK REFUSED THAT TIME"); return; }
                    Ok(Err(mind::idl::rtc::Error::Unavailable)) | Err(_) => { self.report("RTC NOT AVAILABLE"); return; }
                }
            }
            // Calendar time from the rtc service (idl/rtc.wit 1.3), in the zone it holds.
            match mind::rtc::local_date_time() {
                Some(((y, m, d), s)) => { let _ = writeln!(self.term, "DATE: {:04}-{:02}-{:02} {:02}:{:02}:{:02} {}", y, m, d, s / 3600, s / 60 % 60, s % 60, mind::rtc::zone()); }
                None => self.report("RTC NOT AVAILABLE"),
            }
        } else if is(b"net") {
            net::command(&mut self.term, args);
        } else if is(b"netgrants") {
            net::grants(&mut self.term);
        } else if is(b"netstat") {
            net::netstat(&mut self.term, args);
        } else if is(b"netrevoke") {
            net::revoke(&mut self.term, args);
        } else if is(b"netpolicy") {
            net::policy(self, args);
        } else if is(b"mode") {
            modectl::command(self, args);
        } else if is(b"effector") {
            if args.eq_ignore_ascii_case(b"status") { policyctl::status(self) } else { policyctl::command(self, args) }
        } else if is(b"update") {
            updatectl::command(self, args);
        } else if is(b"install") {
            // MIND Core onto a disk of this machine, on a live boot (352-APP-0157, install.wit 1.0).
            installctl::command(self, args);
        } else if is(b"ip") {
            net::ip(&mut self.term, args);
        } else if is(b"ping") {
            net::ping(self, args);
        } else if is(b"nslookup") {
            net::nslookup(&mut self.term, args);
        } else if is(b"fetch") {
            net::fetch(&mut self.term, args);
        } else if is(b"https") {
            net::https(&mut self.term, args);
        } else if is(b"tls") {
            net::tls_command(&mut self.term, args);
        } else if is(b"tpm") {
            tpm::command(&mut self.term, args);
        } else if is(b"release") {
            let file = self.path(core::str::from_utf8(args).unwrap_or(""));
            release::command(&mut self.term, if args.is_empty() { args } else { file.as_bytes() });
        } else if is(b"time") {
            // One line (`clock` is the clock program, full screen): the time of day from the RTC, then the kernel's clock.
            let (ns, resolution, hz) = mind::time::clock_info();
            let _ = match mind::rtc::local_date_time() {
                Some((_, s)) => write!(self.term, "TIME: {:02}:{:02}:{:02} ", s / 3600, s / 60 % 60, s % 60),
                None => write!(self.term, "TIME: --:--:-- "),
            };
            let _ = writeln!(self.term, "UPTIME MS={} MONOTONIC NS={} RESOLUTION NS={} TSC HZ={}", mind::time::uptime_ms(), ns, resolution, hz);
        } else if is(b"budget") {
            // budget <pid> <ms> <period ms>: CPU budget per period (0: no limit) — scheduling contexts (C7).
            let text = core::str::from_utf8(args).unwrap_or("");
            let numbers: [Option<u64>; 3] = { let mut w = text.split_whitespace().map(|w| w.parse::<u64>().ok()); [w.next().flatten(), w.next().flatten(), w.next().flatten()] };
            match numbers {
                [Some(pid), Some(budget), Some(period)] => match control::sched_set(pid, budget * 1000, period * 1000, BAND_KEEP) {
                    Ok(()) => { let _ = writeln!(self.term, "BUDGET PID={} {} MS PER {} MS", pid, budget, period); }
                    Err(Error::NotFound) => self.report("NO SUCH PID"),
                    Err(_) => self.report("INVALID BUDGET (PERIOD >= 10 MS, BUDGET <= PERIOD)"),
                },
                _ => self.report("BUDGET <PID> <MS> <PERIOD MS>"),
            }
        } else if is(b"stat") {
            self.stat(args);
        } else if is(b"heap") {
            let (used, free, freed) = control::kernel_heap();
            let _ = writeln!(self.term, "Dynamic allocation works! Uptime: {} ms", mind::time::uptime_ms());
            let _ = writeln!(self.term, "HEAP: USED={} FREE={} TEST FREED={}", used, free, freed);
        } else if is(b"ssh") {
            // The SSH client (265-APP-0169) is the program `sshc`, as `ssh` is the SSH service's image; `--key`, the
            // device's public key from the keystore client the shell holds, as a line for a server's authorized_keys.
            if args.trim_ascii() == b"--key" { return self.ssh_key(); }
            if self.help_instead(b"sshc", args) { return; }
            match self.start_front(b"sshc", args, false) {
                Ok(pid) => self.started(pid, b"sshc", false),
                Err(error) => self.report(error_text(error, false)),
            }
        } else if mapp::named(cmd) {
            self.run_package(cmd, args, false); // `PATH.mapp …` is `run PATH.mapp …`
        } else if cmd.len() <= NAME_MAX && cmd.is_ascii() && !BOOT_SERVICES.iter().chain(SERVICE_INSTANCES.iter()).any(|s| s.as_bytes().eq_ignore_ascii_case(cmd)) {
            // Any other word runs the program of that name in the foreground: `say hello`, `listen 3`.
            if self.help_instead(cmd, args) { return; }
            match self.start_front(cmd, args, false) {
                Ok(pid) => self.started(pid, cmd, false),
                Err(Error::NotFound) => self.report("UNKNOWN COMMAND"),
                Err(error) => self.report(error_text(error, false)),
            }
        } else {
            self.report("UNKNOWN COMMAND");
        }
    }

    fn cursor(&self) -> Position { self.term.offset(self.term.marked(), self.line.cursor_chars()) }

    // Redraws the input line after the prompt; `uart` also redraws it on the terminal (VT100: CR, prompt, line,
    // erase to the end, cursor back).
    fn redraw_input(&mut self, uart: bool) {
        let mut copy = [0u8; 256];
        let text = self.line.as_str(); let len = text.len(); copy[..len].copy_from_slice(text.as_bytes());
        let text = core::str::from_utf8(&copy[..len]).unwrap_or("");
        self.term.unmark();
        self.term.put_str(text);
        if uart {
            let prompt = self.prompt_text();
            self.term.serial_str("\r\x1b[K");
            self.term.serial_str(&prompt);
            self.term.serial_str(text);
            let back = text.chars().count() - self.line.cursor_chars();
            if back > 0 { let mut seq = mind::util::FixedBuf::<16>::new(); let _ = write!(seq, "\x1b[{}D", back); self.term.serial_str(core::str::from_utf8(seq.as_bytes()).unwrap_or("")); }
        }
    }

    // Program names from the loader (every page of `list-after`, 000-APP-0250) and the boot services, for completion.
    fn refresh_names(&mut self) {
        self.names.clear();
        let add = |names: &mut alloc::vec::Vec<String>, name: &str| {
            if !name.is_empty() && name.len() <= NAME_MAX && !names.iter().any(|n| n == name) {
                names.push(String::from(name));
            }
        };
        let _ = mind::process::each_program(Endpoint::LOADER, |program| add(&mut self.names, program.name.as_str()));
        for name in BOOT_SERVICES.iter().chain(SERVICE_INSTANCES.iter()) { add(&mut self.names, name); }
    }

    // Tab: completes the word before the cursor with a command or program name; several matches are listed.
    // Tab (000-APP-0066): the first word (and the one after `run`) from the commands and programs; a word holding `/`
    // or `:`, or any later word, from the directory it names, taken from the current one. One match is completed (`/`
    // after a directory), several to what they share; when they share nothing more, Tab lists them.
    fn complete(&mut self) {
        let text = String::from(self.line.as_str());
        if self.line.cursor_chars() != text.chars().count() { return; }
        let start = text.rfind(' ').map_or(0, |i| i + 1);
        let (before, word) = (&text[..start], &text[start..]);
        let first = before.trim().is_empty();
        let after_run = before.split_whitespace().count() == 1 && before.trim().eq_ignore_ascii_case("run");
        let completion = if word.contains('/') || word.contains(':') || !(first || after_run) {
            let (dir, name) = mind::path::split_word(word);
            let mut found: alloc::vec::Vec<(String, bool)> = alloc::vec::Vec::new();
            let _ = mind::fs::list(&self.path(dir), |e| found.push((String::from(e.name_str()), e.is_dir)));
            let names: alloc::vec::Vec<(&str, bool)> = found.iter().map(|(n, d)| (n.as_str(), *d)).collect();
            mind::path::complete(name, &names)
        } else {
            self.refresh_names();
            let programs = self.names.iter().map(String::as_str);
            let names: alloc::vec::Vec<(&str, bool)> = COMMANDS.iter().copied().filter(|_| first).chain(programs).map(|n| (n, false)).collect();
            mind::path::complete(word, &names)
        };
        match completion {
            mind::path::Completion::None => {}
            mind::path::Completion::Add(add) => { for ch in add.chars() { self.line.insert(ch); } self.redraw_input(true); }
            mind::path::Completion::List(names) => {
                let _ = write!(self.term, "\n{}\n", names.join("  "));
                let prompt = self.prompt_text();
                let _ = write!(self.term, "{}", prompt);
                self.term.mark();
                self.redraw_input(true);
            }
        }
    }

    // A key typed while the shell has the focus.
    fn key(&mut self, key: Key) {
        // While a console program runs, Esc or Ctrl+C stops it; other keys are not for the shell.
        if let Some(pid) = self.console {
            if key.is_escape() || key.is_ctrl('c') { if control::kill(pid).is_ok() { let _ = write!(self.term, "^C"); } }
            return;
        }
        // F12: push-to-talk; Esc or Enter answers a question voice control asked (issue 079).
        if self.voice_key(key) { return; }
        if key.shift() && matches!(key.code(), Code::PageUp | Code::PageDown) { self.term.scroll(key.code() == Code::PageUp); return; }
        self.term.unscroll();
        if key.is_ctrl('l') { self.term.clear(); let prompt = self.prompt_text(); let _ = write!(self.term, "{}", prompt); self.term.mark(); self.redraw_input(true); return; }
        // The system clipboard on the line (000-APP-0032): Ctrl+V or Shift+Insert pastes its first line, Ctrl+Insert copies the line.
        if key.is_ctrl('v') || (key.code() == Code::Insert && key.shift()) { self.paste_line(); return; }
        if key.code() == Code::Insert && key.ctrl() { self.copy_line(); return; }
        if self.history.key(key, &mut self.line) { self.redraw_input(true); return; }
        if key.code() == Code::Tab { self.complete(); return; }
        let (old_len, old_at_end) = (self.line.as_str().len(), self.line.cursor_chars() == self.line.as_str().chars().count());
        match self.line.key(key) {
            Edit::Submit => {
                let mut copy = [0u8; 256];
                let text = self.line.as_str(); let len = text.len(); copy[..len].copy_from_slice(text.as_bytes());
                // A passphrase typed on the line by mistake stays out of the history (308-APP-0130).
                if !passphrase::on_line(text) { self.history.push(core::str::from_utf8(&copy[..len]).unwrap_or("")); }
                self.line.clear();
                self.term.print_char(b'\n');
                self.command(&copy[..len]);
                if self.focused.is_none() && self.console.is_none() { self.prompt(); }
            }
            Edit::Cancel => { if !self.line.is_empty() { self.line.clear(); self.history.reset(); self.redraw_input(true); } }
            Edit::Changed => {
                self.history.reset();
                let text = self.line.as_str();
                let at_end = self.line.cursor_chars() == text.chars().count();
                if old_at_end && at_end && text.len() > old_len {
                    // Typing at the end: echo only the new character (the common case on a slow UART).
                    let mut copy = [0u8; 8]; let added = &text.as_bytes()[old_len..]; copy[..added.len()].copy_from_slice(added);
                    for &byte in &copy[..added.len()] { self.term.print_char(byte); }
                } else {
                    self.redraw_input(true);
                }
            }
            Edit::Moved => self.redraw_input(true),
            _ => {}
        }
    }
    // A decoded UART event: the shell's own input, or forwarded to the focused program (Ctrl+Z is the attention key).
    // The serial line is the first console's: keys for its foreground program go to the program with the keyboard
    // only while that console is shown.
    fn uart(&mut self, event: Event) {
        let shown = self.shown == self.active;
        // A question about a flow on this console takes its keys, from the program in front too (000-APP-0120).
        if let Event::Key(word) = event { if flowctl::waits_on(self, self.active) && flowctl::key(self, Key(word)) { return; } }
        // A secret line typed there takes them next, never shown (000-APP-0126).
        if let Event::Key(word) = event { if secretctl::waits_on(self, self.active) && secretctl::key(self, Key(word)) { return; } }
        // keystore's passphrase typed there too (308-APP-0130).
        if let Event::Key(word) = event { if passctl::waits_on(self, self.active) && passctl::key(self, Key(word)) { return; } }
        match event {
            Event::Key(word) if self.focused.is_some() => { if shown { let _ = input_key(word, word, false); } }
            Event::Key(word) => self.key(Key(word)),
            Event::Attention if self.focused.is_some() && shown => { let _ = input_key(0, 0, true); }
            _ => {}
        }
    }
}

// UART events decoded in one pass of the main loop: the loop reads only what they have room for, as QEMU refills the
// 16550's FIFO at each read (000-APP-0115); a byte yields at most two.
struct Events { list: [Option<Event>; 64], len: usize }
impl Events {
    fn new() -> Self { Self { list: [None; 64], len: 0 } }
    fn push(&mut self, event: Event) { if self.len < self.list.len() { self.list[self.len] = Some(event); self.len += 1; } }
    fn room(&self) -> usize { self.list.len() - self.len }
    fn as_slice(&self) -> impl Iterator<Item = &Event> { self.list[..self.len].iter().flatten() }
    fn clear(&mut self) { self.len = 0; }
}

// The commands endpoint init made for the shell (ABI 15, 800-KRN-0148, for 800-APP-0102): the receive side of its
// keeper in SLOT_COMMANDS, whose client badged BADGE_SHELL_LINK `link` holds in developer mode. Without one (a launch
// that does not give it) the shell makes its own at its first lend, as before.
fn given_commands() -> Option<Endpoint> {
    let (kind, _, rights) = mind::dev::cap_info(SLOT_COMMANDS);
    (kind == CAP_KIND_ENDPOINT && rights as u8 & CAP_READ != 0).then_some(Endpoint(SLOT_COMMANDS))
}

// Whether init reports the owner's `link-console` mode (init.wit 1.8, 800-APP-0108); an older init or an error is off.
pub(crate) fn link_console() -> bool { matches!(mind::idl::init::link_console(Endpoint::INIT), Ok(Ok(true))) }

// How many times init started the shell this boot (`init.wit` `starts`): more than once after a fault, a kill or `svc
// restart`; 1 when init does not say.
fn starts() -> u32 {
    match mind::idl::init::list(Endpoint::INIT) {
        Ok(Ok(services)) => services.as_slice().iter().find(|s| s.name.as_str() == "shell").map_or(1, |s| s.starts.max(1)),
        _ => 1,
    }
}

// The shell's state on the heap: the commands and scripts it runs need the 64 KiB stack (issue 094).
#[inline(never)]
fn new_shell(term: Console, own: u64, room: (usize, usize)) -> alloc::boxed::Box<Shell> {
    alloc::boxed::Box::new(Shell { term, line: InputLine::new(), history: History::new(), own, focused: None, line_start: true,
                            console: None,
                            names: alloc::vec::Vec::new(), voice: voicectl::Voice::default(),
                            parked: [const { None }; SESSIONS], active: 0, shown: 0, windows: [const { None }; WINDOWS], room, windowed: None, commands: given_commands(), gave_up: 0, managers: alloc::vec::Vec::new(), unasked: false, console_link: false, domain: None, package: None, linux: 0, owners: [(0, 0); OWNERS], next_owner: 0, fronts: [None; 4], serial: Uart::open(SLOT_SERIAL),
                            msh: Interpreter::default(), cwd: String::new(), script: None, log_next: None, beat: (0, u64::MAX), redirecting: false, captured: false, piped: None, feed: None, safe: safe::Safe::default(), shot: None, nn: nnclients::Badges::new(), nn_due: 0, improve: improvenote::Seen::new(), update: updatectl::Seen::new(), asking: None, flow_due: 0, secret: None, pass: passctl::State::new(mind::time::uptime_ms() as u64), gone_front: None, screened: None, clip: clipctl::Clip::new() })
}

mind::entry!(main);
// Its stack is 256 KiB (linker.ld).
fn main(info: &'static BootInfo) {
    let mut start = start::Start::new(mind::time::uptime_ms() as u64);
    programs::boot_slot(info.boot_slot.slot);
    modectl::launched(info.launch.test_key != 0);
    let term = Console::new(mind::gfx::Screen::new(info), Uart::open(SLOT_SERIAL));
    if !term.has_screen() { start.stop(); mind::println!("[SHELL] NO SCREEN TO DRAW ON: THE SERIAL LINE ONLY"); }
    step(&mut start, "THE SCREEN AND THE SERIAL LINE (THE KERNEL)");
    let own = control::focus(0, false).unwrap_or(0);
    step(&mut start, "THE FOCUS (THE KERNEL)");
    // The shell's window has memory for the screen's cells, as a program's window has (`Terminal::open`).
    let room = ((info.width / 8).clamp(1, mind::window::MAX_COLUMNS), (info.height / 16).clamp(1, mind::window::MAX_ROWS));
    let mut shell = new_shell(term, own, room);
    // Ctrl+Alt+F1…F4 come to the shell whatever program has the focus, and never to that program (INPUT_LISTEN);
    // Ctrl+Alt+F5 opens another of the shell's windows (211-APP-0040, 211-APP-0045, 000-APP-0097).
    for index in 0..=CONSOLES { let _ = mind::input::listen(KEY_F1 + index as u16, MOD_CTRL | MOD_ALT, true); }
    // Ctrl+Alt+F6 and PrintScreen (KEY_PRINT_SCREEN, ABI 15): a screenshot at once, of whatever is in front (000-APP-0089).
    let _ = mind::input::listen(KEY_F1 + 5, MOD_CTRL | MOD_ALT, true);
    let _ = mind::input::listen(KEY_PRINT_SCREEN, 0, true);
    step(&mut start, "THE CONSOLES' KEYS (THE KERNEL)");
    let (used, free, _) = control::kernel_heap();
    let _ = writeln!(shell.term, "MIND CORE v1.6 [Build: 2026-10-03]. SMP / RING 3 SERVICES / RING 3 SHELL.");
    let _ = writeln!(shell.term, "MEMORY MANAGER: {} MB HEAP.", (used + free) / 1024 / 1024);
    let _ = writeln!(shell.term, "LIST: PROGRAMS. RUN <NAME> [&]. PS. FG <ID>. HELP. TAB COMPLETES, ↑/↓ HISTORY, CTRL+SHIFT: EN/RU.");
    // The boot's log after the banner, which stays the first line of the scrollback.
    shell.log_next = Some(0); shell.show_log(true);
    step(&mut start, "THE BOOT'S LOG (LOGD)");
    // A safe start, and how to start what it left out, above the first prompt (000-APP-0086).
    if let Some(notice) = shell.safe.notice() { let _ = writeln!(shell.term, "{}", notice); mind::println!("[SHELL] {}", notice); }
    // A mode that runs the Effector agent, said above the first prompt (750-EFF-0013).
    modectl::notice(&mut shell);
    // MIND Hub's requests that wait for the user, as improve last saw them (100003-APP-0153).
    improvenote::first(&mut shell);
    // An edit of the Effector policy a restart cut, finished or undone (801-APP-0140).
    policyctl::recover();
    shell.beat.0 = shell.term.position().line;
    // Where the boot waits for keystore's passphrase, it is asked in place of the first prompt (308-APP-0130).
    if !passctl::start(&mut shell) { shell.prompt(); }
    // A shell init restarted gives the screen back to the window manager still running (the maintainer: "wm must not fall
    // in such cases", 2026-10-22), and does not run the start script again (EFF's report: its Wi-Fi join, a second time).
    let starts = starts();
    if starts > 1 { shell.give_back_wm(); }
    let mut vt = Vt::new();
    let mut events = Events::new();
    // The start script: tried once a second after the first frame, for a minute at most (000-APP-0079); once a boot.
    let (mut autorun, mut autorun_until) = (Some(0u64).filter(|_| starts <= 1), mind::time::uptime_ms() as u64 + 60_000);
    if starts > 1 { mind::println!("[SHELL] START {} OF THIS BOOT: AUTORUN.MSH RAN AT THE FIRST, NOT AGAIN", starts); }
    // The time zone from data/clock.conf, tried as the start script is, before it (000-APP-0099).
    let mut zone_next = Some(0u64);
    // The levels from data/sound.conf, tried the same way (000-APP-0076, 000-APP-0077).
    let mut sound_next = Some(0u64);
    let mut screens_next = Some(0u64); // the second screen's fit from data/displays.txt (213-APP-0158)
    // Voice control from data/voice.conf, tried the same way once the boot's passphrase is answered (000-APP-0052).
    let mut voice_next = Some(0u64);
    // wm, where data/wm.conf says `desktop = on`: once autorun.msh has ended, at the first start of a boot (000-APP-0178).
    let (mut desktop_next, mut desktop_until) = (Some(0u64).filter(|_| starts <= 1), u64::MAX);
    loop {
        for index in 0..SESSIONS { if shell.activate(index) { shell.tend(); } }
        shell.tend_window();
        // What happened to the program with the keyboard: it is the foreground program of the console shown.
        while let Some(notice) = control::notice() {
            let pid = match notice { Notice::Exited(pid) | Notice::Background(pid) => pid, Notice::Front(pid) => { shell.add_front(pid); continue; } };
            if shell.gone_front.is_some_and(|(gone, _)| gone == pid) { shell.gone_front = None; }
            shell.activate(shell.console_of(pid));
            shell.drop_fronts(shell.active);
            let what = match notice { Notice::Exited(pid) => { shell.mirror(pid); "EXITED" } Notice::Background(_) | Notice::Front(_) => "BACKGROUND" };
            shell.focused = None;
            let _ = writeln!(shell.term, "\nPID={} {}. SHELL RESUMED.", pid, what);
            shell.prompt();
        }
        step(&mut start, "THE CONSOLES' PROGRAMS AND NOTICES (THE KERNEL)");
        // UART: terminal input decoded into key events (VT100/xterm sequences, UTF-8, a lone Esc after a timeout), for
        // the first console.
        shell.activate(0);
        shell.show_log(false);
        step(&mut start, "NEW LINES OF THE LOG (LOGD)");
        let now = mind::time::uptime_ms() as u64;
        // Only as many bytes as this pass's events hold (000-APP-0115, for 000-KRN-0188): QEMU refills the FIFO at each
        // read, and the rest waits in the UART for the next pass rather than being dropped. A byte gives at most two
        // events and the poll below one more.
        while events.room() >= 3 {
            let Some(byte) = shell.term.serial.as_ref().and_then(Uart::read) else { break };
            vt.feed(byte, now, &mut |event| events.push(event));
        }
        step(&mut start, "THE SERIAL LINE");
        vt.poll(now, &mut |event| events.push(event));
        for &event in events.as_slice() { shell.log_next = None; shell.uart(event); }
        events.clear();
        // PS/2 keys arrive in the shell's queue while it has the focus, for the console shown.
        // While a program has the focus only the keys the shell listens for come here (F12: push-to-talk, issue 154;
        // Ctrl+Alt+F1…F4: the consoles, issue 155).
        shell.activate(shell.shown);
        while let Some(key) = mind::input::read_key() {
            shell.log_next = None;
            match key.code() {
                Code::F(n @ 1..=4) if key.ctrl() && key.alt() => shell.show(n as usize - 1),
                Code::F(5) if key.ctrl() && key.alt() => { let _ = shell.open_window(true); }
                Code::F(6) if key.ctrl() && key.alt() => shell.screenshot_now(String::new(), "CTRL+ALT+F6"),
                _ if mind::abi::event_key(key.0) == KEY_PRINT_SCREEN && !key.ctrl() && !key.alt() => shell.screenshot_now(String::new(), "PRINTSCREEN"),
                _ if flowctl::waits_on(&shell, shell.shown) && flowctl::key(&mut shell, key) => {}
                _ if secretctl::waits_on(&shell, shell.shown) && secretctl::key(&mut shell, key) => {}
                _ if passctl::waits_on(&shell, shell.shown) && passctl::key(&mut shell, key) => {}
                _ if shell.focused.is_none() => shell.key(key),
                Code::F(12) => { shell.voice_key(key); }
                _ => {}
            }
        }
        step(&mut start, "THE KEYS AND THE COMMANDS TYPED");
        // The program in front of the console shown, for the clipboard (000-APP-0032): the shell itself (0) at its
        // prompt; in a window of the shell, the window manager names the window in front.
        if !is_window(shell.shown) { shell.activate(shell.shown); let front = shell.focused.or(shell.console).unwrap_or(0); shell.clip.front(front); }
        let cursor = (shell.focused.is_none() && shell.console.is_none()).then(|| shell.cursor());
        if shell.term.render(cursor) && !start.drawn() {
            step(&mut start, "DRAWING THE FIRST FRAME");
            if let Some(line) = start.frame(info.width, info.height, mind::time::uptime_ms() as u64) { mind::println!("{}", line); }
        }
        // A screenshot `-d` asked for, when its time came (000-APP-0089).
        if shell.shot.as_ref().is_some_and(|(due, _)| mind::time::uptime_ms() as u64 >= *due) {
            let (_, file) = shell.shot.take().unwrap();
            shell.screenshot_now(file, "AFTER -D");
        }
        // The start script, once, after the first frame (or at once without a screen) (000-APP-0079).
        let now = mind::time::uptime_ms() as u64;
        if let Some(next) = zone_next.filter(|&next| now >= next) {
            zone_next = match clockzone::load(now >= autorun_until) { clockzone::Load::Later => Some(next.max(now) + 1000), clockzone::Load::Done => None };
        }
        if let Some(next) = screens_next.filter(|&next| now >= next) {
            screens_next = match screenctl::load(now >= autorun_until) { clockzone::Load::Later => Some(next.max(now) + 1000), clockzone::Load::Done => None };
        }
        if let Some(next) = sound_next.filter(|&next| now >= next) {
            sound_next = match soundctl::load(now >= autorun_until) { clockzone::Load::Later => Some(next.max(now) + 1000), clockzone::Load::Done => None };
        }
        if let Some(next) = voice_next.filter(|&next| now >= next && !passctl::boot_asks(&shell)) {
            shell.activate(0);
            voice_next = match shell.voice_load(now >= autorun_until) {
                (clockzone::Load::Later, _) => Some(next.max(now) + 1000),
                (clockzone::Load::Done, printed) => { if printed { shell.prompt(); } None }
            };
        }
        // While the boot asks for keystore's passphrase the start script waits, as what it starts may need the device
        // key, and has its minute after (308-APP-0130).
        if passctl::boot_asks(&shell) { autorun_until = autorun_until.max(now + 60_000); }
        if let Some(next) = autorun.filter(|&next| zone_next.is_none() && start.drawn() && !passctl::boot_asks(&shell) && now >= next) {
            autorun = match msh::autorun(&mut shell, now >= autorun_until) {
                msh::Autorun::Later => Some(next.max(now) + 1000),
                msh::Autorun::Done(ran) => { if ran { shell.prompt(); } None }
            };
        }
        if let Some(next) = desktop_next.filter(|&next| autorun.is_none() && start.drawn() && !passctl::boot_asks(&shell) && now >= next) {
            desktop_until = desktop_until.min(now + desktop::WAIT_MS);
            desktop_next = match desktopctl::load(&mut shell, now >= desktop_until) { clockzone::Load::Later => Some(next.max(now) + 1000), clockzone::Load::Done => None };
        }
        // The ended clients of `nnd` revoked and their badges retired (262-APP-0112): each 100 ms, or a second after
        // `nnd` did not answer.
        if now >= shell.nn_due { shell.nn_due = now + if nnctl::tend(&mut shell.nn) { 100 } else { 1000 }; }
        // A running program's question about a flow, for the user (000-APP-0120).
        flowctl::tend(&mut shell, now);
        // MIND Hub's requests that wait for the user, when improve saw them change (100003-APP-0153).
        improvenote::tend(&mut shell, now);
        // The update the updater found, which the user is asked about (351-APP-0201).
        updatectl::tend(&mut shell, now);
        // A secret line whose program ended or stopped waiting (000-APP-0126).
        secretctl::tend(&mut shell);
        // The boot's wait for keystore's passphrase, and its prompt after keystore's wait (308-APP-0130).
        passctl::tend(&mut shell, now);
        // Wait for the next tick, or for the voice program's call or the window manager's.
        match shell.voice.endpoint {
            Some(endpoint) => {
                if let Ok(request) = endpoint.recv_timeout(voicectl::VOICE_RECEIVE, 10) { shell.voice_message(&request); }
                shell.voice_check();
                shell.serve_commands(1);
            }
            None if shell.commands.is_some() => shell.serve_commands(10),
            None => { let _ = mind::time::sleep(10); }
        }
    }
}

// A step on the way to the first frame, named in the system log when it took longer than 5 s (213-APP-0075).
fn step(start: &mut start::Start, what: &str) {
    if start.drawn() { return; }
    if let Some(line) = start.step(what, mind::time::uptime_ms() as u64) { mind::println!("{}", line); }
}

// Upper-case display of an ASCII word.
struct Upper<'a>(&'a str);
impl core::fmt::Display for Upper<'_> {
    fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result { for c in self.0.chars() { write!(f, "{}", c.to_ascii_uppercase())?; } Ok(()) }
}
