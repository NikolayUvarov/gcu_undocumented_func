//! The cable's one master, with a worker for each machine on it (800-LNK-0026): each carries out its machine's queued
//! operations one at a time, and between them follows the programs they started: their output read, their end seen,
//! a cancel or a time limit turned into STOP. While a lease is held, only its holder's operations and reads start; the
//! programs started before it are still followed. The workers take the line in turn, one exchange each (bus.rs).
use crate::bus::{Bus, BusLine};
use crate::console::{HUSH, QUIET};
use crate::json::{s, Value};
use crate::ops::{now, State, RUN_TIMEOUT, STAGE_TIMEOUT};
use crate::stage::{self, End, Place, Verdict};
use linkproto::app::{hello_note, Client, EXIT_UNKNOWN, RUN_FAULTED, RUN_RUNNING, RUN_STOPPED};
use linkproto::endpoint::code;
use linkproto::frame::{MAX_PAYLOAD, MAX_WIRE};
use linkproto::Error;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub type Shared = Arc<Mutex<State>>;

/// The state, even when a thread panicked holding it: one failed request must not stop the daemon (800-LNK-0022).
pub fn lock(state: &Shared) -> std::sync::MutexGuard<'_, State> { state.lock().unwrap_or_else(|e| e.into_inner()) }

#[derive(Clone, Copy)]
pub struct Options { pub baud: u32, pub timeout: Option<u32>, pub tries: u32, pub payload: usize }

pub fn explain(e: Error) -> String {
    match e {
        Error::Timeout => "no answer from the other end (its port, rate or wiring, or it is down)".into(),
        Error::Line => "the line failed (closed, or the converter was pulled out)".into(),
        Error::TooBig => "too big for one frame".into(),
        Error::Protocol => "the other end answered out of protocol".into(),
        Error::Refused(c) => format!("refused: {} (code {c})", match c {
            code::NOT_FOUND => "no such file, directory or run",
            code::DENIED => "not allowed (a bad name, a volume the other end cannot write, or on MIND Core no client from init for it: the shell's, the lifecycle client, the input capability; its log says which)",
            code::IO => "the other end's storage failed",
            code::MISMATCH => "SHA-256 does not match",
            code::BAD_REQUEST => "the other end did not take the request",
            code::BUSY => "the other end is busy",
            code::UNSUPPORTED => "the other end does not serve this",
            code::NOT_EMPTY => "the directory is not empty",
            code::EXISTS => "something of that name is there already",
            code::READ_ONLY => "the other end's volume is read-only",
            _ => "refused",
        }),
    }
}

/// How long the line may stay quiet between operations: then a POLL keeps the other end's mark lit (800-LNK-0020) and
/// finds a lost line before the next request does. The other end does not log it, as it logs a hello.
const KEEP_WARM: Duration = Duration::from_secs(2);

/// How often an idle machine's console is read while it offers one, and the most input one read carries (800-LNK-0039).
const CONSOLE_POLL: Duration = Duration::from_millis(250);
const CONSOLE_INPUT: usize = 512;

/// How often a `stage` that waits for the updater reads the machine's log (351-LNK-0013), and the most it takes at once.
const LOG_POLL: Duration = Duration::from_secs(1);
const LOG_TURN: usize = 64 * 1024;

/// Channel 1 once: the input waiting, as much as a frame carries, and what the console printed since. A machine that
/// refuses is not asked again until it says hello again.
fn read_console(c: &mut Client<BusLine>, state: &Shared, index: usize) -> Result<(), Error> {
    let input: Vec<u8> = lock(state).consoles[index].pending.iter().take(CONSOLE_INPUT).copied().collect();
    let mut out = [0u8; MAX_PAYLOAD];
    match c.console(&input, &mut out) {
        Ok(n) => {
            let mut st = lock(state);
            let console = &mut st.consoles[index];
            console.pending.drain(..input.len());
            console.push(&out[..n], crate::console::now_ms());
            if n > 0 { st.changed(); }
            Ok(())
        }
        Err(Error::Refused(_)) => { lock(state).consoles[index].offered = false; Ok(()) }
        Err(e) => Err(e),
    }
}

/// The line is gone or silent: the daemon says hello again before the next request.
fn line_lost(e: Error) -> bool { matches!(e, Error::Timeout | Error::Line) }

/// Why the machine is taken as gone when its line prints between exchanges (100004-LNK-0052).
const PRINTS: &str = "the line prints outside frames: the other end restarted, or its firmware holds the line";
/// After a reboot's answer the machine is taken as gone, and no hello goes out for this long: the old `link` still
/// answers until its machine restarts (MIND Core: 500 ms after the answer).
const REBOOT_WAIT: Duration = Duration::from_secs(2);
/// MIND Core's `link` gives its shell 60 s for a line (its COMMAND_WAIT_MS) and answers the cable meanwhile. One from
/// before 000-LNK-0069 answers nothing then, and the cable is the way to its update: silence is no lost machine for that
/// long and an exchange more (000-LNK-0066). It is asked with
/// one frame at a time, SHELL_ASK_MS for its answer and SHELL_PAUSE between them: what is sent meanwhile it answers all
/// at once later, and the other machines of a shared line get their turns.
const SHELL_WAIT: Duration = Duration::from_secs(65);
const SHELL_ASK_MS: u32 = 2000;
const SHELL_PAUSE: Duration = Duration::from_millis(500);
const REBOOTING: &str = "the other end restarts, as asked: hello again once it is back";
/// A restart told by POLL's uptime, the additions of 2026-11-29: the other end's clock went back.
const RESTARTED: &str = "the other end restarted: its uptime went back";

/// What an exchange's failure says: a frame held back as the line printed, the port that would not open, or the error.
fn why(c: &mut Client<BusLine>, bus: &Bus, e: Error) -> String {
    if let Some(held) = c.master.line.stopped() { return held.into(); }
    if c.master.line.failed() && !bus.error().is_empty() { return bus.error(); }
    explain(e)
}

/// A client for the machine at `address`, its wait for an answer from the line's rate.
fn client(bus: &Arc<Bus>, address: u8, o: &Options) -> Client<BusLine> {
    let wait = o.timeout.unwrap_or(if bus.serial() { 200 + (4 * MAX_WIRE as u64 * 10 * 1000 / o.baud as u64) as u32 } else { 2000 });
    let mut c = Client::new(bus.line());
    c.master.timeout_ms = wait;
    c.master.tries = o.tries;
    c.master.address = address;
    c.max_payload = o.payload;
    c
}

/// A hello to the machine, one try: its name and protocol, or why it did not answer.
fn connect(c: &mut Client<BusLine>, bus: &Bus) -> Result<String, String> {
    let all = std::mem::replace(&mut c.master.tries, 1);
    let mut theirs = [0u8; 64];
    let r = c.hello("effector485", &mut theirs);
    c.master.tries = all;
    match r {
        Ok((hello, n)) => Ok(said(&theirs[..n], &format!("protocol {}", hello.version))),
        Err(e) => Err(why(c, bus, e)),
    }
}

/// A hello's name, what follows it, and the note the other end gives after its name (205-LNK-0058): files gone at its next boot.
fn said(theirs: &[u8], then: &str) -> String {
    let theirs = String::from_utf8_lossy(theirs);
    match hello_note(&theirs) {
        (name, Some(note)) => format!("{name}, {then}; {note}"),
        (name, None) => format!("{name}, {then}"),
    }
}

/// Runs `f` on operation `id`, if it is still kept.
fn with<T>(state: &Shared, id: &str, f: impl FnOnce(&mut crate::ops::Op) -> T) -> Option<T> {
    let mut st = lock(&state);
    let i = st.find(id)?;
    let r = f(&mut st.ops[i]);
    st.touch();
    Some(r)
}

/// What `f` reads of operation `id`: no change, so the state file is not written for it.
fn look<T>(state: &Shared, id: &str, f: impl FnOnce(&crate::ops::Op) -> T) -> Option<T> {
    let st = lock(state);
    st.find(id).map(|i| f(&st.ops[i]))
}

/// The worker of machine `index` in the state's links: on a cable of one, the only one.
pub fn work(state: Shared, index: usize, bus: Arc<Bus>, o: Options) {
    let (agent, address, shared) = { let st = lock(&state); (st.links[index].agent.clone(), st.links[index].address, st.links.len() > 1) };
    // The log names the machine when the cable has several.
    let spec = if shared { format!("{} {agent}", bus.spec()) } else { bus.spec().to_string() };
    let mut c = client(&bus, address, &o);
    let mut online = false;
    let mut spoke = Instant::now();
    let mut console_at = Instant::now();
    let mut log_at = Instant::now();
    // When the machine last said hello, until when it gets none after a reboot's answer, and the uptime its last POLL
    // gave since that hello, where it gives one.
    let mut since = Instant::now();
    let mut rebooting: Option<Instant> = None;
    let mut uptime: Option<u64> = None;
    // Until when the machine may be silent, waiting for its shell.
    let mut shell: Option<Instant> = None;
    loop {
        if !online {
            // No hello on a line typed on as a console, nor on one that printed within QUIET: U-Boot's countdown and the
            // loader's safe-start window take a frame's bytes as keys (800-LNK-0043). Said once a hold, for the line.
            let hushed = { let mut st = lock(&state); st.expire(now()); st.hushed() };
            let hold = if hushed { Some("typed") } else if bus.printed().is_some_and(|t| t.elapsed() < QUIET) { Some("printing") } else { None };
            let held = {
                let mut st = lock(&state);
                if hold != st.hello_held {
                    eprintln!("effector485: {}: {}", bus.spec(), match hold {
                        Some("typed") => format!("the line is typed on: no hello until {} s after its last input", HUSH.as_secs()),
                        Some(_) => format!("the line prints: no hello until it has been quiet for {} ms", QUIET.as_millis()),
                        None => "the line is quiet: hello again".to_string(),
                    });
                    st.hello_held = hold;
                    st.changed();
                }
                hold.is_some()
            };
            if held || rebooting.is_some_and(|t| Instant::now() < t) { std::thread::sleep(Duration::from_millis(200)); continue; }
            // A machine that is not there is asked once each time, so the line stays free for the others and its console.
            match connect(&mut c, &bus) {
                Ok(name) => {
                    eprintln!("effector485: {spec}: {name}");
                    let mut st = lock(&state);
                    let l = &mut st.links[index];
                    (l.online, l.name, l.last_seen, l.error) = (true, name, now(), String::new());
                    st.consoles[index].offered = true;
                    st.changed();
                    online = true;
                    (spoke, since, uptime) = (Instant::now(), Instant::now(), None);
                }
                Err(e) => {
                    let mut st = lock(&state);
                    let l = &mut st.links[index];
                    let news = l.error != e || l.online;
                    if l.error != e { eprintln!("effector485: {spec}: {e}"); }
                    (l.online, l.error) = (false, e);
                    if news { st.changed(); }
                    st.expire(now());
                    drop(st);
                    std::thread::sleep(Duration::from_secs(3));
                    continue;
                }
            }
        }
        let c = &mut c;
        let mut lost: Option<String> = None;
        // On a cable of one the line is the machine's: text on it while the machine answers is its restart or its firmware,
        // whose countdown must see no frame (100004-LNK-0052). On a cable of several the text is the line's, no machine's.
        let printed = bus.printed();
        if !shared && printed.is_some_and(|t| t > since) { lost = Some(PRINTS.into()); }
        let runs: Vec<String> = if lost.is_some() { Vec::new() } else {
            lock(&state).ops.iter().filter(|o| o.agent == agent && o.status == "running" && o.run.is_some()).map(|o| o.id.clone()).collect()
        };
        shell = shell.filter(|&t| Instant::now() < t && lock(&state).ops.iter().any(|o| runs.contains(&o.id) && o.kind == "shell"));
        let asked = (c.master.tries, c.master.timeout_ms);
        if shell.is_some() { (c.master.tries, c.master.timeout_ms) = (1, asked.1.max(SHELL_ASK_MS)); }
        let mut silent = false;
        for id in &runs {
            spoke = Instant::now();
            match follow(c, &state, id) {
                // A line that failed, or that printed, is no machine that waits for its shell.
                Err(Error::Timeout) if shell.is_some() && !c.master.line.held_back() && !c.master.line.failed() => { silent = true; break; }
                Err(e) if line_lost(e) => { lost = Some(why(c, &bus, e)); break; }
                _ => {}
            }
        }
        (c.master.tries, c.master.timeout_ms) = asked;
        // The updater's verdict on a release put here is looked for in the log, between the other operations.
        if lost.is_none() && shell.is_none() && log_at.elapsed() >= LOG_POLL {
            let waiting: Vec<String> = lock(&state).ops.iter().filter(|o| o.agent == agent && o.status == "running" && o.place.is_some()).map(|o| o.id.clone()).collect();
            for id in &waiting {
                spoke = Instant::now();
                match watch(c, &state, id) {
                    Err(e) if line_lost(e) => { lost = Some(why(c, &bus, e)); break; }
                    // A log refused once, as while the machine starts, may be read later: noted, and asked until the limit.
                    Err(e) => { let note = explain(e); if look(&state, id, |op| op.result.str("log_error") != Some(&note)) == Some(true) { with(&state, id, |op| op.result.set("log_error", s(&note))); } }
                    Ok(()) => {}
                }
            }
            log_at = Instant::now();
        }
        // While its shell runs a line only reads are asked of it: what changes it waits for the line's end, in its order.
        let line_runs = {
            let mut st = lock(&state);
            let runs = lost.is_none() && st.ops.iter().any(|o| o.agent == agent && o.status == "running" && o.kind == "shell");
            if st.links[index].busy != runs { st.links[index].busy = runs; st.changed(); }
            runs
        };
        if silent { std::thread::sleep(SHELL_PAUSE); }
        else if lost.is_none() {
            let next = {
                let mut st = lock(&state);
                // The first queued that a lease lets through: its holder's and reads overtake the others', which wait.
                let at = now();
                let first = (0..st.ops.len()).find(|&i| st.ops[i].status == "queued" && st.ops[i].agent == agent && st.may_run(&st.ops[i], at)
                    && (!line_runs || crate::ops::READS.contains(&st.ops[i].kind.as_str())));
                let next = first.map(|i| {
                    let op = &mut st.ops[i];
                    (op.status, op.started) = ("running".into(), Some(now()));
                    (op.id.clone(), op.kind.clone(), op.params.clone())
                });
                if next.is_some() { st.touch(); }
                st.save();
                next
            };
            match next {
                Some((id, kind, params)) => {
                    eprintln!("effector485: {id}: {}", crate::ops::command(&kind, &params));
                    match execute(c, &state, &id, &kind, &params) {
                        Err(e) => {
                            let text = why(c, &bus, e);
                            with(&state, &id, |op| if !op.ended() { op.fail(&text) });
                            if line_lost(e) || c.master.line.failed() { lost = Some(text); }
                        }
                        // The machine restarts: it is taken as gone at once, and said hello to once it is back (100004-LNK-0052).
                        Ok(()) if kind == "reboot" => { lost = Some(REBOOTING.into()); rebooting = Some(Instant::now() + REBOOT_WAIT); }
                        Ok(()) if kind == "shell" => shell = Some(Instant::now() + SHELL_WAIT),
                        Ok(()) => {}
                    }
                    spoke = Instant::now();
                }
                None if runs.is_empty() && { let st = lock(&state); let k = &st.consoles[index]; k.offered && (!k.pending.is_empty() || console_at.elapsed() >= CONSOLE_POLL) } => {
                    if let Err(e) = read_console(c, &state, index) {
                        if line_lost(e) || c.master.line.failed() { lost = Some(why(c, &bus, e)); }
                    }
                    (console_at, spoke) = (Instant::now(), Instant::now());
                }
                // No POLL while the line prints, as no hello (100004-LNK-0052). An uptime lower than the last is a restart that
                // printed nothing, as on RS-485; an empty answer, a slave's from before, tells nothing.
                None if runs.is_empty() && spoke.elapsed() >= KEEP_WARM && !printed.is_some_and(|t| t.elapsed() < QUIET) => {
                    match c.poll() {
                        Ok(Some(now)) => {
                            if let Some(last) = uptime.filter(|&last| now < last) { lost = Some(format!("{RESTARTED} from {last} ms to {now} ms")); }
                            uptime = Some(now);
                        }
                        Ok(None) => {}
                        Err(e) => if line_lost(e) || c.master.line.failed() { lost = Some(why(c, &bus, e)); },
                    }
                    spoke = Instant::now();
                }
                None => std::thread::sleep(Duration::from_millis(if runs.is_empty() { 200 } else { 100 })),
            }
        }
        let mut st = lock(&state);
        if let Some(why) = lost {
            eprintln!("effector485: {spec}: {why}");
            (st.links[index].online, st.links[index].error) = (false, why);
            shell = None;
            st.changed();
            online = false;
        } else {
            st.links[index].last_seen = now();
        }
        st.expire(now());
        st.prune();
        st.save();
    }
}

/// Ends a run the other end does not know: what became of its program is not known.
fn forgotten(state: &Shared, id: &str) {
    with(state, id, |op| { op.fail("the other end no longer knows this run (it restarted, or forgot the run)"); op.status = "lost".into(); });
}

/// A started program's new output, and its end; a cancel or the time limit stops it.
fn follow(c: &mut Client<BusLine>, state: &Shared, id: &str) -> Result<(), Error> {
    let Some((run, cursor, cancel, late)) = look(state, id, |op| (op.run.unwrap(), op.cursor, op.cancel.is_some(), op.deadline.is_some_and(|d| now() >= d))) else { return Ok(()) };
    if cancel || late {
        let why = if cancel { "cancel" } else { "timeout" };
        match c.stop(run) {
            Ok(()) => { with(state, id, |op| { op.result.set("stopped_by", s(why)); op.cancel = None; op.deadline = None; }); }
            // The run is of a boot that is over: asking to stop it again never ends it (000-LNK-0065).
            Err(Error::Refused(code::NOT_FOUND)) => { forgotten(state, id); return Ok(()); }
            // Any other refusal is an answer too: noted once, not asked again at each turn.
            Err(e @ Error::Refused(refusal)) => {
                let note = match refusal {
                    code::UNSUPPORTED => "the other end cannot stop programs yet (MIND Core: 800-KRN-0132, point 3): it may still run".to_string(),
                    _ => format!("stopping it was {}: it may still run", explain(e)),
                };
                with(state, id, |op| {
                    if late { op.result.set("error", s(&note)); op.finish("timeout"); } else { op.result.set("cancel_error", s(&note)); op.cancel = None; }
                });
                if late { return Ok(()); }
            }
            Err(e) => return Err(e),
        }
    }
    let mut cursor = cursor;
    let mut buf = [0u8; MAX_PAYLOAD];
    for _ in 0..16 {
        let o = match c.output(run, cursor, &mut buf) {
            Ok(o) => o,
            Err(Error::Refused(code::NOT_FOUND)) => { forgotten(state, id); return Ok(()); }
            Err(e) => return Err(e),
        };
        // Nothing new: nothing to keep.
        if o.len == 0 && o.from == cursor && o.state == RUN_RUNNING { break; }
        with(state, id, |op| {
            if o.from > cursor { op.print(format!("\n[{} bytes of output were no longer held]\n", o.from - cursor).as_bytes()); }
            op.print(&buf[..o.len]);
            op.cursor = o.from + o.len as u64;
            if o.len == 0 && o.state == RUN_FAULTED {
                op.result.set("exit_code", Value::Null);
                op.fail(&format!("the program ended by a fault, vector {}", o.exit));
            } else if o.len == 0 && o.state != RUN_RUNNING {
                op.result.set("exit_code", if o.exit == EXIT_UNKNOWN { Value::Null } else { Value::Num(o.exit as i32 as f64) });
                let stopped_by = op.result.str("stopped_by").map(str::to_string);
                op.finish(match (o.state, stopped_by.as_deref()) { (RUN_STOPPED, Some("timeout")) => "timeout", (RUN_STOPPED, _) => "cancelled", _ => "completed" });
            }
        });
        cursor = o.from + o.len as u64;
        if o.len == 0 { break; }
    }
    Ok(())
}

fn cancelled(state: &Shared, id: &str) -> bool { look(state, id, |op| op.cancel.is_some()).unwrap_or(true) }

/// The other end's log from `place` to its end, given to `each` line by line; answers the place reached. A log that no
/// longer holds the place is another boot's, or its lines there are gone: it is read from its start (351-LNK-0013).
fn read_log(c: &mut Client<BusLine>, mut place: Place, most: usize, mut each: impl FnMut(&str)) -> Result<Place, Error> {
    let mut buf = [0u8; MAX_PAYLOAD];
    let (mut at, mut read, mut part) = (place.cursor, 0, Vec::new());
    let mut known = Some(place.clone());
    loop {
        let (n, next) = c.log(at, &mut buf)?;
        let fresh = match known.take() { Some(p) => p.fresh(&buf[..n]), None => Some(&buf[..n]) };
        let Some(fresh) = fresh else { (place, at) = (Place::default(), 0); part.clear(); continue };
        if n == 0 { break; }
        part.extend_from_slice(fresh);
        while let Some(end) = part.iter().position(|&b| b == b'\n') {
            let line: Vec<u8> = part.drain(..=end).collect();
            each(String::from_utf8_lossy(&line).trim_end());
        }
        // A line not at its end yet is read again, whole.
        if part.len() < n { place = Place::at(at, &buf[..n - part.len()]); }
        read += n;
        if next <= at || read >= most { break; }
        at = next;
    }
    Ok(place)
}

/// A `stage` that waits: the lines the log holds since, and its end when one of them gives the updater's verdict.
fn watch(c: &mut Client<BusLine>, state: &Shared, id: &str) -> Result<(), Error> {
    let Some((Some(place), mut verdict)) = look(state, id, |op| (op.place.clone(), Verdict::load(&op.result))) else { return Ok(()) };
    let (mut end, mut said) = (None, String::new());
    let reached = read_log(c, place.clone(), LOG_TURN, |line| {
        if end.is_some() { return; }
        if line.contains("[UPDATER]") || line.contains("TRIAL") { said.push_str(line); said.push('\n'); }
        end = verdict.line(line).map(|e| (e, line.to_string()));
    })?;
    if reached == place && end.is_none() { return Ok(()); }
    with(state, id, |op| {
        op.place = Some(reached);
        op.print(said.as_bytes());
        verdict.store(&mut op.result);
        match end {
            Some((End::Confirmed, line)) => { op.result.set("confirmed", s(&line)); op.finish("completed"); }
            Some((End::Refused, line)) => op.fail(&line),
            None => {}
        }
    });
    Ok(())
}

/// A release's tree put, its timestamps/ last, and the operation left waiting for the updater (351-LNK-0013). Inside,
/// this machine's own failure, or the other end's updater without a source.
fn stage(c: &mut Client<BusLine>, state: &Shared, id: &str, dir: &Path, name: &str, limit: u64) -> Result<Result<(), String>, Error> {
    let ends = now() + limit;
    let tree = match mindlink::tree::walk(dir, name) { Ok(t) => t, Err(e) => return Ok(Err(e)) };
    let Some(last) = tree.files.iter().position(|f| f.1.starts_with(&format!("{name}/timestamps/"))).or(tree.files.len().checked_sub(1)) else { return Ok(Err(format!("{}: no files", dir.display()))) };
    let (mut sourceless, mut named) = (false, false);
    let mut place = read_log(c, Place::default(), usize::MAX, |line| {
        sourceless |= line.contains(stage::NO_SOURCE);
        named |= line.contains(&format!("data/link/{name}"));
    })?;
    if sourceless && !named { return Ok(Err(format!("the other end's updater has no source and names no data/link/{name} in its log: put update.txt there with \"source data/link/{name}\" (801-LNK-0044)"))); }
    for d in std::iter::once(name).chain(tree.dirs.iter().map(String::as_str)) { c.mkdir(d)?; }
    let (count, mut sent, mut bytes) = (tree.files.len(), 0u64, 0u64);
    for (i, (file, there, size)) in tree.files.iter().enumerate() {
        // The updater's lines from here on are this release's: until its timestamp is there it keeps the channel it had.
        if i == last { place = read_log(c, place, usize::MAX, |_| {})?; }
        if now() >= ends { with(state, id, |op| { op.result.set("error", s(&format!("{i} of {count} files put in the time given"))); op.finish("timeout"); }); return Ok(Ok(())); }
        with(state, id, |op| { op.result.set("put", s(&format!("{i} of {count}"))); op.result.set("sent", Value::Bool(false)); });
        if let Err(e) = put(c, state, id, file, there, false)? { return Ok(Err(e)); }
        let (ended, moved) = look(state, id, |op| (op.ended(), op.result.bool("sent") == Some(true))).unwrap_or((true, false));
        if ended { return Ok(Ok(())); }
        if moved { sent += 1; bytes += size; }
    }
    with(state, id, |op| {
        op.print(format!("put {name}: {} directories, {count} files, {sent} of them sent, {bytes} bytes; now the updater\n", tree.dirs.len() + 1).as_bytes());
        for (key, value) in [("put", s(&format!("{count} of {count}"))), ("name", s(name)), ("files", Value::Num(count as f64)), ("files_sent", Value::Num(sent as f64)), ("bytes_sent", Value::Num(bytes as f64))] { op.result.set(key, value); }
        Verdict { version: stage::version(&tree, name), ..Verdict::default() }.store(&mut op.result);
        // All of it was there already: the updater may have given its verdict before, so its log is read from the start.
        op.place = Some(if sent == 0 { Place::default() } else { place });
        op.deadline = Some(ends);
    });
    Ok(Ok(()))
}

/// A put; skipped when the other end holds the same bytes, unless forced. Inside, this machine's own failure.
fn put(c: &mut Client<BusLine>, state: &Shared, id: &str, file: &Path, name: &str, force: bool) -> Result<Result<(), String>, Error> {
    let mut f = match File::open(file) { Ok(f) => f, Err(e) => return Ok(Err(format!("{}: {e}", file.display()))) };
    let size = f.metadata().map(|m| m.len()).unwrap_or(0);
    let mut sha = linkproto::sha256::Sha256::new();
    let mut buf = vec![0u8; 1 << 16];
    loop { let n = f.read(&mut buf).unwrap_or(0); if n == 0 { break; } sha.update(&buf[..n]); }
    let digest = sha.finish();
    if !force {
        let wait = c.master.timeout_ms;
        c.master.timeout_ms = wait.max(15_000);
        let theirs = c.stat(name);
        c.master.timeout_ms = wait;
        if theirs == Ok((size, digest)) {
            with(state, id, |op| { op.result.set("sent", Value::Bool(false)); op.print(format!("{name}: the other end holds these {size} bytes already\n").as_bytes()); });
            return Ok(Ok(()));
        }
    }
    let mut aborted = false;
    let r = c.put(name, size, |offset, out| {
        if cancelled(state, id) { aborted = true; return 0; }
        f.seek(SeekFrom::Start(offset)).ok();
        f.read(out).unwrap_or(0)
    });
    if aborted { with(state, id, |op| op.finish("cancelled")); return Ok(Ok(())); }
    let (sent, resumed) = r?;
    with(state, id, |op| {
        op.result.set("sent", Value::Bool(true));
        op.result.set("resumed_from", Value::Num(resumed as f64));
        if sent != digest { op.print(b"the file changed while it was sent\n"); }
    });
    Ok(Ok(()))
}

fn execute(c: &mut Client<BusLine>, state: &Shared, id: &str, kind: &str, p: &Value) -> Result<(), Error> {
    let name = p.str("name").unwrap_or("");
    let file = p.str("file").map(PathBuf::from);
    let note = |text: String| with(state, id, |op| op.print(text.as_bytes()));
    let set = |key: &str, v: Value| with(state, id, |op| op.result.set(key, v));
    match kind {
        "hello" => { let mut theirs = [0u8; 64]; let (h, n) = c.hello("effector485", &mut theirs)?; note(said(&theirs[..n], &format!("protocol {}, payload up to {}", h.version, h.max_payload)) + "\n"); }
        "put" | "install" => {
            let file = file.unwrap();
            let base = file.file_name().and_then(|n| n.to_str()).unwrap_or("file").to_string();
            let target = if kind == "install" { format!("apps/{}", if name.is_empty() { &base } else { name }) } else if name.is_empty() { base } else { name.to_string() };
            // A put into a directory makes it first; an end without directories (before 800-LNK-0010) has none to make.
            if let Some((parent, _)) = target.rsplit_once('/') {
                match c.mkdir(parent) { Ok(()) | Err(Error::Refused(code::UNSUPPORTED)) => {}, Err(e) => return Err(e) }
            }
            if let Err(e) = put(c, state, id, &file, &target, kind == "install" || p.bool("force") == Some(true))? { with(state, id, |op| op.fail(&e)); return Ok(()); }
            set("name", s(&target));
            if kind == "install" { note(format!("installed as {target}: run it with {{\"kind\":\"run\",\"name\":\"{target}\"}}\n")); }
        }
        // A service started again from a file put first (as replace/<its name> unless "name"), or from one the other end
        // holds ("name"), unverified; or from its boot image with "back" (800-LNK-0016).
        "replace" => {
            let unit = p.str("unit").unwrap_or("");
            // Back to its boot image: no file, and the operation ends below as every other does.
            if p.bool("back") == Some(true) {
                c.replace(unit, "")?;
                note(format!("{unit}: started again from its boot image\n"));
            } else {
                let target = match (&file, name.is_empty()) {
                    (_, false) => name.to_string(),
                    (Some(f), true) => format!("replace/{}", f.file_name().and_then(|n| n.to_str()).unwrap_or("service.elf")),
                    (None, true) => { with(state, id, |op| op.fail("a replace needs \"file\", \"name\" or \"back\"")); return Ok(()); }
                };
                if let Some(f) = &file {
                    if let Some((parent, _)) = target.rsplit_once('/') {
                        match c.mkdir(parent) { Ok(()) | Err(Error::Refused(code::UNSUPPORTED)) => {}, Err(e) => return Err(e) }
                    }
                    if let Err(e) = put(c, state, id, f, &target, false)? { with(state, id, |op| op.fail(&e)); return Ok(()); }
                }
                c.replace(unit, &target)?;
                set("name", s(&target));
                note(format!("{unit}: started again from {target}, unverified\n"));
            }
        }
        "get" => {
            let file = file.unwrap();
            let part = PathBuf::from(format!("{}.part", file.display()));
            let mut out = match File::create(&part) { Ok(f) => f, Err(e) => { with(state, id, |op| op.fail(&format!("{}: {e}", part.display()))); return Ok(()); } };
            let mut aborted = false;
            let r = c.get(name, |_, data| { if cancelled(state, id) { aborted = true; return false; } out.write_all(data).is_ok() });
            if aborted { std::fs::remove_file(&part).ok(); with(state, id, |op| op.finish("cancelled")); return Ok(()); }
            let (size, digest) = match r { Ok(v) => v, Err(e) => { std::fs::remove_file(&part).ok(); return Err(e); } };
            out.sync_all().ok();
            if let Err(e) = std::fs::rename(&part, &file) { with(state, id, |op| op.fail(&format!("{}: {e}", file.display()))); return Ok(()); }
            set("size", Value::Num(size as f64));
            set("sha256", s(&digest.iter().map(|b| format!("{b:02x}")).collect::<String>()));
        }
        "list" => {
            let mut buf = [0u8; MAX_PAYLOAD];
            let (mut cursor, mut old) = (0, false);
            loop {
                let (n, next) = match if old { c.list(cursor, &mut buf) } else { c.list_dir(name, cursor, &mut buf) } {
                    Err(Error::Refused(code::UNSUPPORTED)) if !old && name.is_empty() => { old = true; continue; }
                    r => r?,
                };
                note(String::from_utf8_lossy(&buf[..n]).into_owned());
                match next { Some(n) => cursor = n, None => break }
            }
        }
        "stat" => {
            let wait = c.master.timeout_ms;
            c.master.timeout_ms = wait.max(15_000);
            let r = c.stat(name);
            c.master.timeout_ms = wait;
            let (size, digest) = r?;
            set("size", Value::Num(size as f64));
            set("sha256", s(&digest.iter().map(|b| format!("{b:02x}")).collect::<String>()));
        }
        "mkdir" => c.mkdir(name)?,
        "move" => c.rename(p.str("from").unwrap(), p.str("to").unwrap(), p.bool("replace") == Some(true))?,
        "delete" => c.delete(name)?,
        "uninstall" => c.delete(&format!("apps/{name}"))?,
        // The other end answers, then restarts: the daemon says hello again once it is back.
        "reboot" => c.reboot()?,
        "rmdir" => c.rmdir(name, p.bool("recursive") == Some(true))?,
        "run" => {
            let (run, pid) = c.run(name, p.str("args").unwrap_or(""))?;
            let limit = p.num("timeout_seconds").map_or(RUN_TIMEOUT, |t| t as u64);
            with(state, id, |op| {
                (op.run, op.cursor, op.deadline) = (Some(run), 0, Some(now() + limit));
                op.result.set("run", Value::Num(run as f64));
                op.result.set("pid", Value::Num(pid as f64));
            });
            // It stays running: `work` follows it between the other operations.
            return Ok(());
        }
        // A line for the other end's shell (800-LNK-0015): followed as a program is.
        "shell" => {
            let run = c.command(p.str("line").unwrap_or(""))?;
            let limit = p.num("timeout_seconds").map_or(RUN_TIMEOUT, |t| t as u64);
            with(state, id, |op| {
                (op.run, op.cursor, op.deadline) = (Some(run), 0, Some(now() + limit));
                op.result.set("run", Value::Num(run as f64));
            });
            return Ok(());
        }
        // A release, followed by `work` until the updater confirmed or refused it.
        "stage" => {
            let limit = p.num("timeout_seconds").map_or(STAGE_TIMEOUT, |t| t as u64);
            if let Err(e) = stage(c, state, id, Path::new(p.str("dir").unwrap()), if name.is_empty() { "rel" } else { name }, limit)? { with(state, id, |op| op.fail(&e)); }
            return Ok(());
        }
        // Keys (800-LNK-0032) and the pointer (800-LNK-0035) on the other end's machine: each chord, character or event of
        // the pointer in one INPUT, pace_ms apart.
        "key" | "type" | "pointer" => {
            let mut keyboard = mindlink::keys::Keyboard::new();
            let groups = match kind {
                "type" => keyboard.text(p.str("text").unwrap_or("")),
                "key" => p.str("names").unwrap_or("").split_whitespace().map(|n| keyboard.chord(n)).collect(),
                _ => mindlink::pointer::steps(&[p.str("steps").unwrap_or("")]),
            };
            let groups = match groups { Ok(g) => g, Err(e) => { with(state, id, |op| op.fail(&e)); return Ok(()); } };
            let pace = p.num("pace_ms").map_or(20, |v| v.max(0.0) as u64);
            let (mut sent, max) = (0usize, c.input_max());
            for (i, group) in groups.iter().enumerate() {
                if cancelled(state, id) {
                    // Stopped halfway through a drag, the pointer lets its button go.
                    if let Some(release) = i.checked_sub(1).and_then(|i| groups[i].last()).and_then(|&w| mindlink::pointer::release(w)) { sent += c.input(&[release])? as usize; }
                    with(state, id, |op| { op.result.set("events", Value::Num(sent as f64)); op.finish("cancelled"); });
                    return Ok(());
                }
                if i > 0 && pace > 0 { std::thread::sleep(Duration::from_millis(pace)); }
                for frame in group.chunks(max) {
                    let posted = match c.input(frame) {
                        Err(Error::Refused(code::DENIED)) => {
                            with(state, id, |op| op.fail("the other end takes no input: MIND Core needs init's input capability for link (800-LNK-0032)"));
                            return Ok(());
                        }
                        r => r? as usize,
                    };
                    sent += posted;
                    if posted < frame.len() { with(state, id, |op| op.fail(&format!("the other end posted {posted} of {} events; {sent} in all", frame.len()))); return Ok(()); }
                }
            }
            set("events", Value::Num(sent as f64));
            note(format!("{sent} events posted, {} {}\n", groups.len(), match kind { "type" => "characters", "key" => "chords", _ => "of the pointer" }));
        }
        "log" => {
            let (from, max) = (p.num("from"), p.num("max_bytes").unwrap_or(65536.0) as usize);
            let (mut cursor, mut got, mut end, mut buf) = (from.unwrap_or(0.0) as u64, 0usize, Vec::new(), [0u8; MAX_PAYLOAD]);
            loop {
                let (n, next) = c.log(cursor, &mut buf)?;
                cursor = next;
                got += n;
                // Without `from` the log is read to its end and its last `max` bytes are given: a log grows, and what is asked for is what came last (800-LNK-0072).
                if from.is_some() { note(String::from_utf8_lossy(&buf[..n]).into_owned()); } else { end.extend_from_slice(&buf[..n]); if end.len() > 2 * max { keep_end(&mut end, max); } }
                if n == 0 || got >= if from.is_some() { max } else { LOG_MOST.max(max) } { break; }
            }
            keep_end(&mut end, max);
            if !end.is_empty() { note(String::from_utf8_lossy(&end).into_owned()); }
            set("next", Value::Num(cursor as f64));
        }
        _ => { with(state, id, |op| op.fail("no such kind")); return Ok(()); }
    }
    with(state, id, |op| if !op.ended() { op.finish("completed") });
    Ok(())
}

/// A log read to its end is not read further than this: one that grows as fast as it is read has no end.
const LOG_MOST: usize = 4 << 20;

/// Keeps the last `max` bytes of `text` at most, from a line's beginning; of a line longer than that, its last bytes.
fn keep_end(text: &mut Vec<u8>, max: usize) {
    if text.len() <= max { return; }
    let from = text.len() - max;
    let line = if text[from - 1] == b'\n' { from } else { text[from..].iter().position(|b| *b == b'\n').map_or(text.len(), |n| from + n + 1) };
    text.drain(..if line < text.len() { line } else { from });
}

#[cfg(test)]
mod tests {
    use super::keep_end;

    #[test]
    fn the_end_of_a_log_begins_with_a_whole_line() {
        let kept = |text: &str, max: usize| { let mut t = text.as_bytes().to_vec(); keep_end(&mut t, max); String::from_utf8(t).unwrap() };
        assert_eq!(kept("one\ntwo\nthree\n", 64), "one\ntwo\nthree\n");
        assert_eq!(kept("one\ntwo\nthree\n", 14), "one\ntwo\nthree\n");
        assert_eq!(kept("one\ntwo\nthree\n", 13), "two\nthree\n", "a line cut at its beginning is left out");
        assert_eq!(kept("one\ntwo\nthree\n", 10), "two\nthree\n", "a line that begins right there is kept");
        assert_eq!(kept("one\ntwo\nthree\n", 6), "three\n");
        assert_eq!(kept("one\ntwo\nthree\n", 5), "hree\n", "a line longer than what is asked for keeps its end");
        assert_eq!(kept("one\ntwo\nthr", 5), "thr");
        assert_eq!(kept("one\n", 0), "");
    }
}
