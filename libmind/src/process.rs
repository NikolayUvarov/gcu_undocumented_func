use crate::abi::*;
use crate::sys::{call, check, syscall, Result};

pub fn exit() -> ! { exit_with(0) }

/// Ends the program with `code` (0: success; issue 166): its launcher reads it with `control::exit_status`.
/// In a window, a nonzero code leaves the program's last lines on view until a key (211-APP-0039).
pub fn exit_with(code: u32) -> ! {
    if code & 0xFF_FFFF != 0 { crate::windowed::ended(code & 0xFF_FFFF); }
    end(code)
}

fn end(code: u32) -> ! {
    crate::output::finish();
    call(SYSCALL_EXIT, code as usize & 0xFF_FFFF, 0);
    loop { core::hint::spin_loop(); }
}

/// How a program ended (a watch's reason, `control::exit_status`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Exit { Code(u32), Killed, Fault(u8), Memory }

impl Exit {
    pub fn from_reason(reason: usize) -> Self {
        match reason & 0xFF { EXIT_KILLED => Exit::Killed, EXIT_FAULT => Exit::Fault((reason >> 8) as u8), EXIT_MEMORY => Exit::Memory, _ => Exit::Code((reason >> 8) as u32 & 0xFF_FFFF) }
    }
    pub fn success(self) -> bool { self == Exit::Code(0) }
}

/// Writes bytes to the process log (and, line by line, to the system log if the process holds a client: `mind::log`;
/// and to the program that started it if it lent an endpoint for that: `mind::output`).
pub fn log(bytes: &[u8]) {
    // A console whose reader keeps up takes what fits (000-KRN-0030): the rest goes again once it has read.
    let mut rest = bytes;
    while !rest.is_empty() {
        let taken = call(SYSCALL_LOG, rest.as_ptr() as usize, rest.len().min(4096));
        if taken > rest.len() { break; }
        rest = &rest[taken..];
        if !rest.is_empty() && taken < 4096 { call(SYSCALL_WAIT, 2, 0); }
    }
    crate::log::capture(bytes);
    crate::output::send(bytes);
    crate::windowed::keep(bytes);
}

/// Exit code of a program that does not match the kernel's ABI.
pub const ABI_MISMATCH_EXIT: u32 = 126;
/// Stops a program built for another system-call ABI than the kernel's (MC-11.1, issue 172): it says so and exits.
pub fn check_abi(info: &BootInfo) {
    if info.abi_version == ABI_VERSION { return; }
    let mut line = crate::line::Line::new(log);
    let _ = core::fmt::Write::write_fmt(&mut line, format_args!("ABI MISMATCH: PROGRAM {} KERNEL {}\n", ABI_VERSION, info.abi_version));
    drop(line);
    end(ABI_MISMATCH_EXIT); // nothing more: the system calls may not mean what this program thinks
}

/// One line for `println!`: formatted, then written whole with its newline (issue 209).
pub fn log_line(args: core::fmt::Arguments) {
    let mut line = crate::line::Line::new(log);
    let _ = core::fmt::Write::write_fmt(&mut line, args);
    line.push(b"\n");
}

/// Sink for `print!`.
pub struct Log;
impl core::fmt::Write for Log {
    fn write_str(&mut self, text: &str) -> core::fmt::Result { log(text.as_bytes()); Ok(()) }
}

/// Visits every program the loader lists, however many the boot disk holds, in the order of names: `loader.wit` 1.12's
/// `list-after`, a page at a time (000-KRN-0339). Returns how many it visited.
pub fn each_program(endpoint: crate::ipc::Endpoint, mut visit: impl FnMut(&crate::idl::loader::Program)) -> Result<usize> {
    use crate::idl::loader;
    let (mut count, mut last) = (0, loader::Program::default());
    loop {
        let page = loader::list_after(endpoint, last.name.as_str(), last.size)?;
        for program in page.as_slice() { visit(program); }
        count += page.len();
        match page.as_slice().last() { Some(&end) if page.len() == 64 => last = end, _ => return Ok(count) }
    }
}

/// Starts a program from disk (via the loader service, a launch session of idl/loader.wit). `grant` puts a copy of an
/// endpoint (handle, rights) in the child's INIT slot.
pub fn spawn(name: &str, grant: Option<(usize, u8)>) -> Result<u64> {
    use crate::idl::loader;
    use crate::sys::Error;
    let failed = |error: loader::Error| match error {
        loader::Error::NotFound => Error::NotFound, loader::Error::NoMemory => Error::NoMemory, loader::Error::Rights => Error::Rights,
        loader::Error::Limit => Error::Other(ERR_LIMIT), loader::Error::Busy | loader::Error::Sessions => Error::Other(ERR_BUSY), loader::Error::Invalid => Error::Invalid,
        loader::Error::Unreadable => Error::Other(ERR_IO),
    };
    let endpoint = crate::ipc::Endpoint::LOADER;
    let session = loader::begin(endpoint, name, "")?.map_err(failed)?;
    if let Some((handle, rights)) = grant {
        // The loader keeps a copy of what it is lent: lend one with exactly the rights asked for.
        let lent = crate::ipc::mint(handle, rights, 0, 0).and_then(|copy| {
            let result = loader::grant(endpoint, session, SLOT_INIT as u8, copy);
            let _ = crate::ipc::drop_cap(copy);
            result?.map_err(failed)
        });
        if let Err(error) = lent { let _ = loader::abort(endpoint, session); return Err(error); }
    }
    loader::commit(endpoint, session)?.map_err(failed)
}

/// Starts a program from disk with arguments (via the loader service, idl/loader.wit); no endpoint can be passed to the
/// child.
pub fn spawn_with_args(name: &str, args: &str) -> Result<u64> {
    if name.is_empty() || name.len() > NAME_MAX || args.len() > ARGS_MAX || name.contains('\0') || args.contains('\0') { return Err(crate::sys::Error::Invalid); }
    crate::idl::loader::run(crate::ipc::Endpoint::LOADER, name, args)
}

/// Arguments the program was started with (the text after the program name), possibly empty.
pub fn args() -> &'static [u8] {
    let page = (crate::sys::info_address() + ARGS_OFFSET) as *const u8;
    unsafe { let len = u16::from_le_bytes([*page, *page.add(1)]) as usize; core::slice::from_raw_parts(page.add(2), len.min(ARGS_MAX)) }
}

/// Arguments as UTF-8 (empty if they are not valid UTF-8).
pub fn args_str() -> &'static str { core::str::from_utf8(args()).unwrap_or("") }

/// Where SPAWN takes the ELF from.
#[derive(Clone, Copy)]
pub enum Image {
    /// Memory capability holding `len` bytes of ELF (spawn privilege). Children this task starts with one `number` share
    /// their read-only segments, so it stands for one content alone; 0 shares nothing (000-KRN-0434).
    Memory { cap: usize, len: usize, number: u32 },
    /// Boot image by index in `BOOT_FILES` (platform privilege, i.e. init).
    Boot(usize),
}

/// Grant for SPAWN: the child's fixed slot `child` gets a copy of the caller's capability `own` (a handle),
/// endpoints narrowed by `rights`.
pub const fn grant(child: usize, own: usize, rights: u8) -> Grant { Grant { own: own as u64, child: child as u8, rights, flags: 0, reserved: 0 } }

/// Same, but the capability is moved into the child (the caller's handle becomes invalid once the child exists).
pub const fn grant_moved(child: usize, own: usize, rights: u8) -> Grant { Grant { own: own as u64, child: child as u8, rights, flags: GRANT_MOVE, reserved: 0 } }

/// Quotas delegated to a child at SPAWN, taken from the spawner's own: live child tasks and endpoints, and private
/// memory in MiB (0: the default HEAP_MAX_BYTES, SPAWN_MEMORY_ALL: the spawner's whole quota; issue 150).
#[derive(Clone, Copy, Debug, Default)]
pub struct Quota { pub tasks: u16, pub endpoints: u16, pub memory_mib: u16 }

/// Starts a task with exactly the granted capabilities and quotas; `flags` are SPAWN_SERVICE / SPAWN_SCREEN.
/// `name` may be `name\0arguments`.
pub fn spawn_raw(name: &[u8], image: Image, grants: &[Grant], flags: usize, quota: Quota) -> Result<u64> { spawn_packed(name, image, grants, flags, quota, 0) }

/// `spawn_raw` with a screen, in front for `front`, the task that has the focus now; the focus returns to it when the
/// new task ends. `Error::Other(ERR_FOCUS)` when `front` is not in front: nothing is started (issue 160).
pub fn spawn_in_front(name: &[u8], image: Image, grants: &[Grant], quota: Quota, front: u64) -> Result<u64> { spawn_in_front_with(name, image, grants, 0, quota, front) }

/// `spawn_in_front` with further `flags` (SPAWN_WORKERS).
pub fn spawn_in_front_with(name: &[u8], image: Image, grants: &[Grant], flags: usize, quota: Quota, front: u64) -> Result<u64> {
    if front >> 32 != 0 { return Err(crate::sys::Error::Other(ERR_FOCUS)); }
    spawn_packed(name, image, grants, flags | SPAWN_SCREEN | SPAWN_FOREGROUND, quota, front)
}

/// `spawn_raw`, or `spawn_in_front` when `front` is not 0, with a text input (SPAWN_TEXT, 000-KRN-0094): the PID and the
/// handle of the input's writer (`crate::io::Writer::new`), which stays with the caller.
pub fn spawn_fed(name: &[u8], image: Image, grants: &[Grant], flags: usize, quota: Quota, front: u64) -> Result<(u64, usize)> {
    if front >> 32 != 0 { return Err(crate::sys::Error::Other(ERR_FOCUS)); }
    let flags = flags | SPAWN_TEXT | if front != 0 { SPAWN_SCREEN | SPAWN_FOREGROUND } else { 0 };
    let raw = spawn_call(name, image, grants, flags, quota, front);
    check(raw.result).map(|pid| (pid as u64, raw.arg2))
}

/// `spawn_raw` charged to `payer` (a live descendant of the spawner, SPAWN_CHARGED, 264-KRN-0358): the child's image,
/// stack, kernel structures, private memory tree and CPU budget use are bounded by and charged to `payer`, and the child
/// ends when `payer` ends.
pub fn spawn_charged(name: &[u8], image: Image, grants: &[Grant], flags: usize, quota: Quota, payer: u64) -> Result<u64> {
    if payer == 0 || payer >> 32 != 0 { return Err(crate::sys::Error::NotFound); }
    spawn_packed(name, image, grants, flags | SPAWN_CHARGED, quota, payer)
}

/// `spawn_charged` with a text input (SPAWN_TEXT | SPAWN_CHARGED, 264-KRN-0358): returns the PID and the input writer's handle.
pub fn spawn_charged_fed(name: &[u8], image: Image, grants: &[Grant], flags: usize, quota: Quota, payer: u64) -> Result<(u64, usize)> {
    if payer == 0 || payer >> 32 != 0 { return Err(crate::sys::Error::NotFound); }
    let raw = spawn_call(name, image, grants, flags | SPAWN_CHARGED | SPAWN_TEXT, quota, payer);
    check(raw.result).map(|pid| (pid as u64, raw.arg2))
}

/// `spawn_raw`, with a text input if `flags` has SPAWN_TEXT, under a runtime (SPAWN_RUNTIME, 000-KRN-0430): the kernel
/// loads the runtime's ELF, `runtime_len` bytes of the memory capability `runtime`, beside the program and starts the task
/// there. Returns the PID and the input writer's handle (0 without one). x86_64 only: `Error::Invalid` elsewhere.
pub fn spawn_with_runtime(name: &[u8], image: Image, grants: &[Grant], flags: usize, quota: Quota, runtime: usize, runtime_len: usize) -> Result<(u64, usize)> {
    if grants.len() > SPAWN_GRANTS_MAX { return Err(crate::sys::Error::Invalid); }
    let mut all = [Grant::default(); SPAWN_GRANTS_MAX + 1];
    all[..grants.len()].copy_from_slice(grants);
    unsafe { (all.as_mut_ptr().add(grants.len()) as *mut [u64; 2]).write([runtime as u64, runtime_len as u64]); }
    let raw = spawn_call(name, image, &all[..grants.len()], flags | SPAWN_RUNTIME, quota, 0);
    check(raw.result).map(|pid| (pid as u64, raw.arg2))
}

fn spawn_packed(name: &[u8], image: Image, grants: &[Grant], flags: usize, quota: Quota, front: u64) -> Result<u64> {
    check(spawn_call(name, image, grants, flags, quota, front).result).map(|pid| pid as u64)
}

fn spawn_call(name: &[u8], image: Image, grants: &[Grant], flags: usize, quota: Quota, front: u64) -> crate::sys::Raw {
    let (source, len, number) = match image { Image::Memory { cap, len, number } => (cap, len | (front as usize) << 32, number as usize), Image::Boot(index) => (SPAWN_BOOT | index, (front as usize) << 32, 0) };
    let packed = grants.len() | flags << 8 | (quota.tasks as usize) << 16 | (quota.endpoints as usize) << 32 | (quota.memory_mib as usize) << 48;
    syscall(SYSCALL_SPAWN, name.as_ptr() as usize, name.len() | number << 32, [source, len, grants.as_ptr() as usize, packed])
}

pub fn alive(pid: u64) -> bool { call(SYSCALL_TASK_ALIVE, pid as usize, 0) == 1 }

/// This process's own PID: the sender of a message that a thread of it sends over an endpoint nobody else holds.
#[cfg(feature = "alloc")]
pub fn own_pid() -> Result<u64> {
    let own = crate::ipc::Endpoint::create()?;
    let sender = crate::thread::spawn_with_stack(0, move || { let _ = own.send_timeout(&crate::ipc::Message::new(0, 0), 1000); });
    let pid = sender.and_then(|sender| { let received = own.recv_timeout(0, 1000).map(|message| message.sender); sender.join(); received });
    let _ = crate::ipc::drop_cap(own.0);
    pid
}

/// Sends the exit notice of `pid` (a task this process spawned) to `endpoint`, which this process can receive on.
pub fn watch(pid: u64, endpoint: crate::ipc::Endpoint) -> Result<()> { crate::sys::check(crate::sys::call(SYSCALL_TASK_WATCH, pid as usize, endpoint.0)).map(drop) }

/// Starts a worker (262-KRN-0163): a copy of this program on another CPU, holding exactly `grants` (copied or moved into
/// its fixed slots), with `argument` in its `worker()`; `stack` bytes of stack, 0 for what the ELF asks. Only a program
/// its launcher started with SPAWN_WORKERS may (`Error::Rights`): one the owner names in data/memory.conf, or one that asks
/// for a single worker (`more::WORKER`); one live worker per online CPU, two on one (ABI 46), and within the task quota (`Error::Other(ERR_LIMIT)`).
/// The worker ends when this program ends; `watch` gives its exit notice.
pub fn start_worker(argument: u64, stack: usize, grants: &[Grant]) -> Result<u64> {
    check(syscall(SYSCALL_WORKER_START, argument as usize, stack, [0, 0, grants.as_ptr() as usize, grants.len()]).result).map(|pid| pid as u64)
}

/// In a worker: its index among its creator's workers (1, 2, …) and its argument word; None in any other task.
pub fn worker() -> Option<(u64, u64)> {
    let at = (crate::sys::info_address() + WORKER_OFFSET) as *const u64;
    let (index, argument) = unsafe { (at.read_volatile(), at.add(1).read_volatile()) };
    (index != 0).then_some((index, argument))
}

/// What a program may ask its launcher for (`request!`); the launcher decides, the request grants nothing (MC-3.11).
pub const REQUEST_CONSOLE: u32 = 1; // no screen: output goes to the shell's console
pub const REQUEST_SYSINFO: u32 = 2; // a sysmon client in SLOT_SYSINFO
pub const REQUEST_FILE: u32 = 4; // the directory of the file named in the arguments (a client confined to it)
pub const REQUEST_LIFECYCLE: u32 = 8; // service lifecycle control in SLOT_LIFECYCLE
pub const REQUEST_LOG: u32 = 16; // the system log
pub const REQUEST_FILES: u32 = 32; // the user's files: everything the shell may change (ram:, log:, data/), for fm
pub const REQUEST_NETWORK: u32 = 64; // a flow grant from the network policy broker in SLOT_NETWORK (issue 102)
pub const REQUEST_AUTHORITY: u32 = 128; // the sysmon client with the authority badge in SLOT_SYSINFO: who holds what (issue 081)
pub const REQUEST_WINDOW: u32 = 256; // a client of the window broker in SLOT_WINDOW: the program shows itself in a window (issue 157)
pub const REQUEST_WINDOW_MANAGER: u32 = 512; // the broker's manager client in SLOT_WINDOW: a window manager (issue 157)
pub const REQUEST_DISPLAY: u32 = 1024; // the compositor's client in SLOT_DISPLAY: what is on the screen (`record`, issue 093)
pub const REQUEST_GPIO: u32 = 2048; // the pin controller service's client with the control badge in SLOT_GPIO (issue 207)
pub const REQUEST_LINE: u32 = 4096; // with `--line` among its arguments, a console program (no screen): `clock --line`, issue u016
pub const REQUEST_CAMERA: u32 = 8192; // the video gateway's client in SLOT_CAMERA, lent once the user agreed (issue 158)
pub const REQUEST_BLOCKSTORE: u32 = 16384; // the shell's block store client in SLOT_BLOCKSTORE (300-KRN-0001)
pub const REQUEST_BLOCKSTORE_READ: u32 = 32768; // a block store client that may only get, in SLOT_BLOCKSTORE (300-KRN-0024)
pub const REQUEST_FIRMWARE: u32 = 65536; // the firmware variable privilege in SLOT_FIRMWARE, lent once the user agreed (351-KRN-0027)
/// The badge of init's lifecycle client that may ask `init.wit` `reboot` (the updater's, 351-KRN-0022).
pub const BADGE_REBOOT: u16 = 1;
/// The badge of the shell's lifecycle client: set, so no copy of it can be badged for `reboot` (a badge is set once).
pub const BADGE_LIFECYCLE: u16 = 2;
/// The badge of init's client that may turn either mode on or off (`init.wit` 1.5 `set-mode`): the shell's, in SLOT_MODE.
pub const BADGE_MODE: u16 = 3;
/// The badge of init's client that may only turn the maintenance mode on, with a reason: the Mind's, once it exists.
pub const BADGE_MIND: u16 = 4;
/// The badge of init's lifecycle client for link, at its every start (801-KRN-0247): `reboot`, and `replace` a service with
/// an image from data/link/ (init.wit 1.6, 800-KRN-0144).
pub const BADGE_DEVELOPER: u16 = 5;
/// The badge of init's lifecycle client for the Effector gateway (init.wit 1.7, 750-KRN-0121): `run`, `stop` and `restart`
/// of what the owner's policy (`mind::effector::POLICY_FILE`) allows alone; never `stop-task`, `reboot` or `replace`.
pub const BADGE_NAMED: u16 = 6;
/// The badge of init's client for the Effector agent (init.wit 1.12, 750-KRN-0194): `stop-notice`, `agent-step` (1.13,
/// 801-KRN-0242) and what any client may ask; never a lifecycle change.
pub const BADGE_NOTICE: u16 = 7;
pub const BADGE_LOW_CHARGE: u16 = 8;
/// The badge of the shell's command client init mints for link at its every start (800-KRN-0148, 801-KRN-0247): the shell takes
/// that client's lines on the link's rule.
pub const BADGE_SHELL_LINK: u16 = 1;
/// The badge of the copy of its command client the shell lends for REQUEST_SECRET_LINE (000-KRN-0224, for 000-APP-0126):
/// through it the shell answers `shell.wit` 1.12 `secret-line` alone.
pub const BADGE_SHELL_SECRET: u16 = 2;
/// The badge of the shell's command client init is to mint for the SSH server, `sshd` (112-NET-0072), once the shell
/// takes that client's lines on a remote session's rule (requests-APP.md): nothing that asks on the machine's screen.
pub const BADGE_SHELL_REMOTE: u16 = 3;
pub const REQUEST_TLS: u32 = 131072; // the launcher's TLS client in SLOT_TLS, for a program that also gets a flow grant (351-KRN-0034)
pub const REQUEST_PARSE: u32 = 262144; // the shell's client of the parser service in SLOT_PARSE (109-KRN-0042)
pub const REQUEST_CLIPBOARD: u32 = 524288; // the clipboard service's client in SLOT_CLIPBOARD (211-KRN-0058, for 000-APP-0032)
pub const REQUEST_SHELL: u32 = 1048576; // a client of the shell's commands (idl/shell.wit) in SLOT_SHELL: a window manager (211-APP-0044)
pub const REQUEST_BATTERY: u32 = 2097152; // the battery service's client in SLOT_BATTERY (211-KRN-0090, for 211-PRT-0008)
pub const REQUEST_WIFI: u32 = 4194304; // the Wi-Fi station's configuration client in SLOT_WIFI (550-KRN-0097, for 550-APP-0033)
pub const REQUEST_NET_COUNTERS: u32 = 8388608; // a network card's read-only client (BADGE_COUNTERS) in SLOT_NET (000-NET-0015, for 000-APP-0049)
pub const REQUEST_SSH: u32 = 16777216; // the SSH service's client in SLOT_SSH, with a flow grant (351-KRN-0115, for 351-NET-0027)
pub const REQUEST_OWN: u32 = 33554432; // its own directory, system/own/<name>/, in SLOT_OWN: from the loader itself, by its name (000-KRN-0170)
pub const REQUEST_SECRETS: u32 = 67108864; // its own secrets' client of keystore in SLOT_SECRETS: from the loader itself, by its name (000-KRN-0182)
pub const REQUEST_NN: u32 = 134217728; // the model service's client in SLOT_NN, badged for this start by the shell (262-KRN-0178, for 262-APP-0112)
pub const REQUEST_WIFI_READ: u32 = 268435456; // the Wi-Fi station's reading client (BADGE_WIFI, which wlan mints) in SLOT_WIFI (550-KRN-0213, for 550-NET-0058)
pub const REQUEST_SECRET_LINE: u32 = 536870912; // a console program's client of the shell badged BADGE_SHELL_SECRET in SLOT_SHELL: one secret line typed at its console (000-KRN-0224, for 000-APP-0126)
pub const REQUEST_RECOVER: u32 = 1073741824; // the block store's client badged BADGE_RECOVER in SLOT_RECOVER, a copy of the shell's, the user asked each time (308-KRN-0204, for 308-APP-0122)
pub const REQUEST_UPDATE_READ: u32 = 2147483648; // the updater's client badged BADGE_UPDATE_READ in SLOT_UPDATE_READ, a copy of the shell's: status, metadata and kept alone (100003-KRN-0291, for 100003-APP-0151); the last bit of the note's word
/// The badge of the updater's client init gives the Effector gateway (update.wit 1.2, 751-KRN-0185): `fetch`, `apply`
/// and `rollback` only while init's `remote-update` counts, which the updater asks at each.
pub const BADGE_UPDATE_GATEWAY: u16 = 1;
/// The badge of the updater's client that may only read (update.wit 2.1, 100003-UPD-0052): `status`, `metadata` and
/// `kept`; every other call is `denied`. init mints it for the shell, in SLOT_UPDATE_READ, which lends copies.
pub const BADGE_UPDATE_READ: u16 = 2;
// The badge of a loader client that may only list, inspect and start helpers (loader.wit 1.10, 109-KRN-0117): the updater's.
pub const BADGE_HELPERS_ONLY: u16 = 1;

/// Whether a program with these requests, started with `args`, runs as a console program (no screen): the loader and
/// the launchers decide alike (issue u016).
pub fn console_run(requests: u32, args: &str) -> bool {
    requests & REQUEST_CONSOLE != 0 || (requests & REQUEST_LINE != 0 && args.split_whitespace().any(|word| word == "--line"))
}
#[path = "elf_note.rs"]
mod elf_note;
pub use elf_note::*;
pub use crate::request_note::{more, read_request_note, request_note, More, REQUEST_MAGIC, REQUEST_MAGIC_OLD, REQUEST_NOTE};

/// Contents of the `.mind_about` section (`about!`): the text, UTF-8.
pub const fn about_note<const N: usize>(text: &str) -> [u8; N] {
    let bytes = text.as_bytes();
    let mut out = [0u8; N];
    let mut i = 0;
    while i < N && i < bytes.len() { out[i] = bytes[i]; i += 1; }
    out
}

/// The arguments every program takes as a request for its help (000-KRN-0066): the same keys everywhere.
pub const HELP_KEYS: [&str; 7] = ["--help", "-help", "-h", "/help", "/h", "/?", "-?"];

/// Whether `args` (a program's whole argument text) asks for its help.
pub fn asks_help(args: &str) -> bool { HELP_KEYS.iter().any(|key| args.trim().eq_ignore_ascii_case(key)) }

/// What the program does: the first line `name — what it does` (`list -l` shows it), then how to run it and its keys.
/// The first statement of `main`: with a help key alone (`HELP_KEYS`: --help, -h, /?, …) the program prints the text and
/// exits. The text is also
/// kept in the program file (`.mind_about`; the linker script keeps it), where the shell's `help <program>` reads it
/// without starting the program (`section`).
#[macro_export]
macro_rules! about {
    ($text:expr) => {{
        const MIND_ABOUT_TEXT: &str = $text;
        $crate::windowed::name(MIND_ABOUT_TEXT);
        #[used]
        #[link_section = ".mind_about"]
        static MIND_ABOUT: [u8; MIND_ABOUT_TEXT.len()] = $crate::process::about_note::<{ MIND_ABOUT_TEXT.len() }>(MIND_ABOUT_TEXT);
        if $crate::process::asks_help($crate::process::args_str()) { $crate::println!("{}", MIND_ABOUT_TEXT); $crate::process::exit(); }
    }};
}

/// Declares what the program asks its launcher for, e.g. `mind::request!(REQUEST_CONSOLE | REQUEST_SYSINFO);`, and
/// optionally a memory quota beyond the default 16 MiB: `mind::request!(REQUEST_CONSOLE, memory: 160);` (MiB), and
/// flags of the second word: `mind::request!(REQUEST_WINDOW, more: more::BENCH);` (100005-KRN-0416). Emits a 40-byte
/// ELF64 `PT_NOTE` `MINDREQ2` record in `.mind_request` (`262-KRN-0356`, ABI 53+).
#[macro_export]
macro_rules! request {
    ($flags:expr) => { $crate::request!($flags, memory: 0, more: $crate::process::More::NONE); };
    ($flags:expr, memory: $mib:expr) => { $crate::request!($flags, memory: $mib, more: $crate::process::More::NONE); };
    ($flags:expr, more: $more:expr) => { $crate::request!($flags, memory: 0, more: $more); };
    ($flags:expr, memory: $mib:expr, more: $more:expr) => {
        #[used]
        #[link_section = ".mind_request"]
        static MIND_REQUEST: $crate::process::ElfRequestNote = { use $crate::process::*; $crate::process::elf_request_note($flags, $mib, $more) };
    };
}
