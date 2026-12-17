//! The requests above the frames, little-endian: hello; files put and got by offset and checked by SHA-256 at the end,
//! an interrupted put resumed; directories made, listed, moved and removed; the log from a cursor; console bytes;
//! programs started, their output read from a cursor, stopped; input events posted on the slave's machine. `Client`
//! is the master's side, `Files` and `FileService` the slave's. docs/link/protocol.md describes each payload.
use crate::endpoint::{channel, code, first_try_ms, kind, tries_for, v1_first_try_ms, Error, Line, Master, Service, DEFAULT_TRIES};
use crate::frame::{MAX_PAYLOAD, V1_MAX_PAYLOAD};
use crate::sha256::Sha256;

pub const NAME_MAX: usize = 255;
/// The longest line COMMAND carries: what the MIND Core shell's `run` takes (`idl/shell.wit`).
pub const COMMAND_MAX: usize = 240;
/// REPLACE's unit and path at most: MIND Core's `init.wit` `replace`.
pub const UNIT_MAX: usize = 16;
pub const REPLACE_PATH_MAX: usize = 64;
/// The most input events one INPUT carries (800-LNK-0032), 8 bytes each.
pub const INPUT_MAX: usize = 64;
/// The smallest payload an end agrees to: a stat's answer and a listing's line fit.
pub const MIN_PAYLOAD: usize = 64;
/// The bytes a data request or answer carries besides the data: an offset.
const DATA_HEAD: usize = 8;

/// A run's state in an OUTPUT answer, and its exit code when the slave cannot learn it.
pub const RUN_RUNNING: u8 = 0;
pub const RUN_ENDED: u8 = 1;
pub const RUN_STOPPED: u8 = 2;
/// Ended by a fault: `exit` holds the vector.
pub const RUN_FAULTED: u8 = 3;
pub const EXIT_UNKNOWN: u32 = u32::MAX;
/// The bytes an OUTPUT answer carries before the output: state, exit code, the output's offset.
const OUTPUT_HEAD: usize = 13;

/// A run's output from a cursor: its state, its exit code (EXIT_UNKNOWN until known), the offset of the first byte
/// given (above the cursor when older bytes were dropped) and how many bytes were given.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RunOutput { pub state: u8, pub exit: u32, pub from: u64, pub len: usize }

/// What an end says of itself in its hello.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hello { pub version: u8, pub role: u8, pub max_payload: u16 }
pub const ROLE_MASTER: u8 = 0;
pub const ROLE_SLAVE: u8 = 1;

/// The protocol this end speaks (800-LNK-0061): 3 negotiates its frames after the hello. An end of protocol 1 answers
/// a hello with 1 and is spoken to as before.
pub const PROTOCOL: u8 = 3;
/// NEGOTIATE's flags: the preamble byte before each frame (A).
pub const FLAG_PREAMBLE: u8 = 1;
/// The frames one end may send before an answer (0060's proposal D): 1, stop and wait, in this version.
pub const WINDOW: u8 = 1;

/// What both ends use: the least of what each supports.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Agreed { pub version: u8, pub max_payload: usize, pub preamble: bool, pub window: u8 }

impl Agreed {
    /// FALLBACK (800-LNK-0061): an end of protocol 1, frames up to `max_payload` (at most 1 KiB) and no preamble; it
    /// goes once every machine runs a link of protocol 3.
    pub const fn v1(max_payload: usize) -> Self { Agreed { version: crate::frame::VERSION, max_payload, preamble: false, window: 1 } }
}

/// NEGOTIATE's payload, each end's own: version, flags, the largest payload it takes, its window. A later version may
/// add bytes, which this one leaves.
fn offer(flags: u8, max_payload: usize) -> [u8; 5] { [PROTOCOL, flags, max_payload as u8, (max_payload >> 8) as u8, WINDOW] }

/// The least of `ours` and the other end's NEGOTIATE payload `p`; None when `p` is short or below protocol 3.
fn agree(flags: u8, ours: usize, p: &[u8]) -> Option<Agreed> {
    let theirs = u16_at(p, 2)? as usize;
    if p[0] < PROTOCOL { return None; }
    Some(Agreed { version: p[0].min(PROTOCOL), max_payload: ours.min(theirs).clamp(MIN_PAYLOAD, MAX_PAYLOAD),
                  preamble: flags & p[1] & FLAG_PREAMBLE != 0, window: (*p.get(4)?).clamp(1, WINDOW) })
}
/// What comes between the slave's name in its hello and a note for the master to show (the additions of 2026-12-11, 205-LNK-0058).
pub const NOTE: &str = "; ";
/// The note of a slave whose files are in memory: MIND Core's link on a live boot (205-KRN-0346).
pub const NOTE_VOLATILE: &str = "files in memory, gone at the next boot";

/// A hello's name and the note after it, where the slave gives one.
pub fn hello_note(theirs: &str) -> (&str, Option<&str>) {
    match theirs.split_once(NOTE) { Some((name, note)) => (name, Some(note)), None => (theirs, None) }
}

fn u64_at(p: &[u8], at: usize) -> Option<u64> { Some(u64::from_le_bytes(p.get(at..at + 8)?.try_into().ok()?)) }
fn u32_at(p: &[u8], at: usize) -> Option<u32> { Some(u32::from_le_bytes(p.get(at..at + 4)?.try_into().ok()?)) }
fn u16_at(p: &[u8], at: usize) -> Option<u16> { Some(u16::from_le_bytes(p.get(at..at + 2)?.try_into().ok()?)) }

/// How a put or get sizes its chunks (C, 800-LNK-0061): the largest agreed at first, halved after an exchange that was
/// sent again, doubled back after STEADY clean ones; never below 1 KiB's, or the largest agreed when that is smaller.
struct Pace { chunk: usize, top: usize, floor: usize, clean: u32 }
const STEADY: u32 = 16;

impl Pace {
    fn new(top: usize) -> Self { Pace { chunk: top, top, floor: top.min(V1_MAX_PAYLOAD - DATA_HEAD), clean: 0 } }

    /// After an exchange, `again` when it was sent again: whether the chunk changed.
    fn after(&mut self, again: bool) -> bool {
        let was = self.chunk;
        if again { (self.chunk, self.clean) = ((self.chunk / 2).max(self.floor), 0); return self.chunk != was; }
        self.clean += 1;
        if self.clean >= STEADY { (self.chunk, self.clean) = ((self.chunk * 2).min(self.top), 0); }
        self.chunk != was
    }
}

/// The master's requests. `max_payload` (MIN_PAYLOAD to MAX_PAYLOAD, set before `hello`) bounds the frames both ends
/// send: smaller frames suit a line that loses bytes or a converter with a small buffer. With `rate` (a serial line's
/// bit/s, its waits not given by hand) the first try's wait follows the frames agreed (B), and with `auto_tries` the
/// tries ride out PATIENCE_MS.
pub struct Client<L: Line> {
    pub master: Master<L>,
    buf: [u8; MAX_PAYLOAD],
    pub chunk: usize,
    pub max_payload: usize,
    /// This master offers the preamble, and sends it on its hello (an end of protocol 1 drops it as a damaged run).
    pub preamble: bool,
    pub rate: Option<u32>,
    pub auto_tries: bool,
    /// What the hello and its negotiation agreed.
    pub agreed: Agreed,
}

impl<L: Line> Client<L> {
    pub fn new(line: L) -> Self {
        Self { master: Master::new(line), buf: [0; MAX_PAYLOAD], chunk: V1_MAX_PAYLOAD - DATA_HEAD, max_payload: MAX_PAYLOAD, preamble: true, rate: None,
               auto_tries: false, agreed: Agreed::v1(V1_MAX_PAYLOAD) }
    }

    /// Hello: the other end's, its name in `theirs` (the length returned), and the chunk both can carry. An end of
    /// protocol 3 is then negotiated with (`agreed`); the waits follow what was agreed.
    pub fn hello(&mut self, name: &str, theirs: &mut [u8]) -> Result<(Hello, usize), Error> {
        let mut p = [0u8; 4 + NAME_MAX];
        let ours = self.max_payload.clamp(MIN_PAYLOAD, MAX_PAYLOAD);
        // The hello's payload field keeps protocol 1's meaning, at most 1 KiB: NEGOTIATE carries more.
        let said = ours.min(V1_MAX_PAYLOAD);
        p[..4].copy_from_slice(&[PROTOCOL, ROLE_MASTER, said as u8, (said >> 8) as u8]);
        let n = name.len().min(NAME_MAX);
        p[4..4 + n].copy_from_slice(&name.as_bytes()[..n]);
        // The other end is not known yet: the hello goes with the preamble, which also brings it across a converter
        // that damages a frame's first byte. Until it answers, protocol 1's frames.
        self.master.preamble = self.preamble;
        (self.agreed, self.chunk) = (Agreed::v1(V1_MAX_PAYLOAD), V1_MAX_PAYLOAD - DATA_HEAD);
        let mut r = [0u8; V1_MAX_PAYLOAD];
        let len = self.master.call(channel::CONTROL, kind::HELLO, &p[..4 + n], &mut r)?;
        if len < 4 { return Err(Error::Protocol); }
        let hello = Hello { version: r[0], role: r[1], max_payload: u16::from_le_bytes([r[2], r[3]]) };
        let max = (hello.max_payload as usize).min(said);
        if max <= DATA_HEAD { return Err(Error::Protocol); }
        self.agreed = Agreed::v1(max);
        if hello.version >= PROTOCOL {
            let flags = if self.preamble { FLAG_PREAMBLE } else { 0 };
            let mut a = [0u8; 16];
            let got = self.master.call(channel::CONTROL, kind::NEGOTIATE, &offer(flags, ours), &mut a)?;
            self.agreed = agree(flags, ours, &a[..got]).ok_or(Error::Protocol)?;
        }
        // FALLBACK (800-LNK-0061): an end of protocol 1 gets no preamble after the hello; it goes once every machine runs a link of protocol 3.
        self.master.preamble = self.agreed.preamble;
        self.chunk = self.agreed.max_payload - DATA_HEAD;
        self.pace();
        let n = (len - 4).min(theirs.len());
        theirs[..n].copy_from_slice(&r[4..4 + n]);
        Ok((hello, n))
    }

    /// The waits for frames of the largest size agreed (B).
    pub fn pace(&mut self) { self.waits(self.agreed.max_payload); }

    /// The first try's wait for frames of up to `payload` bytes, from the rate where it is set, and the tries.
    fn waits(&mut self, payload: usize) {
        let negotiated = self.agreed.version >= PROTOCOL;
        if let Some(baud) = self.rate {
            // FALLBACK (800-LNK-0061): protocol 1's wait for an end that did not negotiate; it goes once every machine runs a link of protocol 3.
            self.master.timeout_ms = if negotiated { first_try_ms(baud, payload) } else { v1_first_try_ms(baud) };
        }
        if self.auto_tries { self.master.tries = if negotiated { tries_for(self.master.timeout_ms) } else { DEFAULT_TRIES }; }
    }

    /// A POLL: the slave's uptime in ms when it gives one (the additions of 2026-11-29), None from a slave from before,
    /// whose answer is empty. More bytes after the first 8 are a later addition's, and are left (100004-LNK-0052).
    pub fn poll(&mut self) -> Result<Option<u64>, Error> {
        let mut r = [0u8; MAX_PAYLOAD];
        let n = self.master.call(channel::CONTROL, kind::POLL, &[], &mut r)?;
        Ok(u64_at(&r[..n], 0))
    }

    /// Puts `size` bytes under `name`, read by `read(offset, out) -> n`: the SHA-256 the slave confirmed, and the offset
    /// it resumed from (what it held of an interrupted put of the same name and size).
    pub fn put(&mut self, name: &str, size: u64, mut read: impl FnMut(u64, &mut [u8]) -> usize) -> Result<([u8; 32], u64), Error> {
        if name.is_empty() || name.len() > NAME_MAX { return Err(Error::TooBig); }
        let mut p = [0u8; 8 + NAME_MAX];
        p[..8].copy_from_slice(&size.to_le_bytes());
        p[8..8 + name.len()].copy_from_slice(name.as_bytes());
        let mut r = [0u8; 64];
        let n = self.master.call(channel::FILES, kind::PUT_OPEN, &p[..8 + name.len()], &mut r)?;
        let resume = u64_at(&r[..n], 0).ok_or(Error::Protocol)?;
        if resume > size { return Err(Error::Protocol); }
        let mut sha = Sha256::new();
        let mut offset = 0u64;
        // What the slave holds already is only hashed here.
        while offset < resume {
            let want = ((resume - offset) as usize).min(self.chunk);
            let n = read(offset, &mut self.buf[..want]).min(want);
            if n == 0 { return Err(Error::Line); }
            sha.update(&self.buf[..n]);
            offset += n as u64;
        }
        let mut pace = Pace::new(self.chunk);
        let mut sent = Ok(());
        while offset < size {
            let want = ((size - offset) as usize).min(pace.chunk);
            self.buf[..DATA_HEAD].copy_from_slice(&offset.to_le_bytes());
            let n = read(offset, &mut self.buf[DATA_HEAD..DATA_HEAD + want]).min(want);
            if n == 0 { sent = Err(Error::Line); break; }
            sha.update(&self.buf[DATA_HEAD..DATA_HEAD + n]);
            let before = self.master.stats.retries;
            if let Err(e) = self.master.call(channel::FILES, kind::PUT_DATA, &self.buf[..DATA_HEAD + n], &mut r) { sent = Err(e); break; }
            offset += n as u64;
            if pace.after(self.master.stats.retries != before) { self.waits(pace.chunk + DATA_HEAD); }
        }
        self.pace();
        sent?;
        let digest = sha.finish();
        self.master.call(channel::FILES, kind::PUT_CLOSE, &digest, &mut r)?;
        Ok((digest, resume))
    }

    /// A stored file's size and SHA-256, so a put of the same bytes can be skipped.
    pub fn stat(&mut self, name: &str) -> Result<(u64, [u8; 32]), Error> {
        let mut r = [0u8; 64];
        let n = self.master.call(channel::FILES, kind::STAT, name.as_bytes(), &mut r)?;
        if n != 40 { return Err(Error::Protocol); }
        Ok((u64_at(&r, 0).ok_or(Error::Protocol)?, r[8..40].try_into().map_err(|_| Error::Protocol)?))
    }

    pub fn delete(&mut self, name: &str) -> Result<(), Error> {
        self.master.call(channel::FILES, kind::DELETE, name.as_bytes(), &mut [0u8; 8]).map(|_| ())
    }

    /// Gets `name`, each chunk given to `write(offset, data)`; its size and SHA-256, checked against the slave's.
    pub fn get(&mut self, name: &str, mut write: impl FnMut(u64, &[u8]) -> bool) -> Result<(u64, [u8; 32]), Error> {
        let mut r = [0u8; MAX_PAYLOAD];
        let n = self.master.call(channel::FILES, kind::GET_OPEN, name.as_bytes(), &mut r)?;
        let size = u64_at(&r[..n], 0).ok_or(Error::Protocol)?;
        let mut sha = Sha256::new();
        let mut offset = 0u64;
        let mut pace = Pace::new(self.chunk);
        let mut got = Ok(());
        while offset < size {
            let want = ((size - offset) as usize).min(pace.chunk) as u16;
            let mut q = [0u8; 10];
            q[..8].copy_from_slice(&offset.to_le_bytes());
            q[8..].copy_from_slice(&want.to_le_bytes());
            let before = self.master.stats.retries;
            let n = match self.master.call(channel::FILES, kind::GET_DATA, &q, &mut r) { Ok(n) => n, Err(e) => { got = Err(e); break; } };
            if n == 0 || n > want as usize { got = Err(Error::Protocol); break; }
            sha.update(&r[..n]);
            if !write(offset, &r[..n]) { got = Err(Error::Line); break; }
            offset += n as u64;
            if pace.after(self.master.stats.retries != before) { self.waits(pace.chunk + DATA_HEAD); }
        }
        self.pace();
        got?;
        let n = self.master.call(channel::FILES, kind::GET_CLOSE, &[], &mut r)?;
        let digest = sha.finish();
        if n != 32 || r[..32] != digest { return Err(Error::Refused(code::MISMATCH)); }
        Ok((size, digest))
    }

    /// One page of the listing from `cursor`: "name\tsize\n" lines into `out`; the next cursor, None at the end.
    pub fn list(&mut self, cursor: u32, out: &mut [u8]) -> Result<(usize, Option<u32>), Error> {
        let mut r = [0u8; MAX_PAYLOAD];
        let n = self.master.call(channel::FILES, kind::LIST, &cursor.to_le_bytes(), &mut r)?;
        let next = u32_at(&r[..n], 0).ok_or(Error::Protocol)?;
        let text = &r[4..n];
        out.get_mut(..text.len()).ok_or(Error::TooBig)?.copy_from_slice(text);
        Ok((text.len(), (next != u32::MAX).then_some(next)))
    }

    /// The log from `cursor` into `out`: its length and the next cursor.
    pub fn log(&mut self, cursor: u64, out: &mut [u8]) -> Result<(usize, u64), Error> {
        let mut r = [0u8; MAX_PAYLOAD];
        let n = self.master.call(channel::LOG, kind::LOG, &cursor.to_le_bytes(), &mut r)?;
        let next = u64_at(&r[..n], 0).ok_or(Error::Protocol)?;
        let text = &r[8..n];
        out.get_mut(..text.len()).ok_or(Error::TooBig)?.copy_from_slice(text);
        Ok((text.len(), next))
    }

    /// Makes directory `path` and its missing parents; one that exists is no error.
    pub fn mkdir(&mut self, path: &str) -> Result<(), Error> {
        self.master.call(channel::FILES, kind::MKDIR, path.as_bytes(), &mut [0u8; 8]).map(|_| ())
    }

    /// Moves or renames `from` to `to`; an existing `to` (a file) is replaced only with `replace`.
    pub fn rename(&mut self, from: &str, to: &str, replace: bool) -> Result<(), Error> {
        if from.is_empty() || from.len() > NAME_MAX || to.len() > NAME_MAX { return Err(Error::TooBig); }
        let mut p = [0u8; 2 + 2 * NAME_MAX];
        p[0] = replace as u8;
        p[1] = from.len() as u8;
        p[2..2 + from.len()].copy_from_slice(from.as_bytes());
        p[2 + from.len()..2 + from.len() + to.len()].copy_from_slice(to.as_bytes());
        self.master.call(channel::FILES, kind::MOVE, &p[..2 + from.len() + to.len()], &mut [0u8; 8]).map(|_| ())
    }

    /// Removes directory `path`: an empty one, or with `recursive` everything in it.
    pub fn rmdir(&mut self, path: &str, recursive: bool) -> Result<(), Error> {
        let mut p = [0u8; 1 + NAME_MAX];
        let n = path.len().min(NAME_MAX);
        p[0] = recursive as u8;
        p[1..1 + n].copy_from_slice(&path.as_bytes()[..n]);
        self.master.call(channel::FILES, kind::RMDIR, &p[..1 + n], &mut [0u8; 8]).map(|_| ())
    }

    /// One page of directory `path`'s listing ("" the root) from `cursor`: "name\tsize\n" lines, a directory's
    /// name ending in `/`; the next cursor, None at the end.
    pub fn list_dir(&mut self, path: &str, cursor: u32, out: &mut [u8]) -> Result<(usize, Option<u32>), Error> {
        let mut p = [0u8; 4 + NAME_MAX];
        let n = path.len().min(NAME_MAX);
        p[..4].copy_from_slice(&cursor.to_le_bytes());
        p[4..4 + n].copy_from_slice(&path.as_bytes()[..n]);
        let mut r = [0u8; MAX_PAYLOAD];
        let len = self.master.call(channel::FILES, kind::LIST_DIR, &p[..4 + n], &mut r)?;
        let next = u32_at(&r[..len], 0).ok_or(Error::Protocol)?;
        let text = &r[4..len];
        out.get_mut(..text.len()).ok_or(Error::TooBig)?.copy_from_slice(text);
        Ok((text.len(), (next != u32::MAX).then_some(next)))
    }

    /// Starts program `path` with `args` on the other end: the run's number and the program's PID.
    pub fn run(&mut self, path: &str, args: &str) -> Result<(u32, u64), Error> {
        if path.is_empty() || path.len() > NAME_MAX || 1 + path.len() + args.len() > self.chunk + DATA_HEAD { return Err(Error::TooBig); }
        let mut p = [0u8; MAX_PAYLOAD];
        p[0] = path.len() as u8;
        p[1..1 + path.len()].copy_from_slice(path.as_bytes());
        p[1 + path.len()..1 + path.len() + args.len()].copy_from_slice(args.as_bytes());
        let mut r = [0u8; 64];
        let n = self.master.call(channel::PROGRAMS, kind::RUN, &p[..1 + path.len() + args.len()], &mut r)?;
        Ok((u32_at(&r[..n], 0).ok_or(Error::Protocol)?, u64_at(&r[..n], 4).ok_or(Error::Protocol)?))
    }

    /// Run `run`'s output from `cursor` into `out`, and its state.
    pub fn output(&mut self, run: u32, cursor: u64, out: &mut [u8]) -> Result<RunOutput, Error> {
        let mut p = [0u8; 12];
        p[..4].copy_from_slice(&run.to_le_bytes());
        p[4..].copy_from_slice(&cursor.to_le_bytes());
        let mut r = [0u8; MAX_PAYLOAD];
        let n = self.master.call(channel::PROGRAMS, kind::OUTPUT, &p, &mut r)?;
        if n < OUTPUT_HEAD { return Err(Error::Protocol); }
        let from = u64_at(&r, 5).ok_or(Error::Protocol)?;
        if from < cursor { return Err(Error::Protocol); }
        let text = &r[OUTPUT_HEAD..n];
        out.get_mut(..text.len()).ok_or(Error::TooBig)?.copy_from_slice(text);
        Ok(RunOutput { state: r[0], exit: u32_at(&r, 1).ok_or(Error::Protocol)?, from, len: text.len() })
    }

    /// Stops run `run`'s program.
    pub fn stop(&mut self, run: u32) -> Result<(), Error> {
        self.master.call(channel::PROGRAMS, kind::STOP, &run.to_le_bytes(), &mut [0u8; 8]).map(|_| ())
    }

    /// One page of the runs the other end knows from `cursor`: "run\tpid\tstate\tname\n" lines; the next cursor.
    pub fn runs(&mut self, cursor: u32, out: &mut [u8]) -> Result<(usize, Option<u32>), Error> {
        let mut r = [0u8; MAX_PAYLOAD];
        let n = self.master.call(channel::PROGRAMS, kind::RUNS, &cursor.to_le_bytes(), &mut r)?;
        let next = u32_at(&r[..n], 0).ok_or(Error::Protocol)?;
        let text = &r[4..n];
        out.get_mut(..text.len()).ok_or(Error::TooBig)?.copy_from_slice(text);
        Ok((text.len(), (next != u32::MAX).then_some(next)))
    }

    /// Runs `line` in the other end's shell: the run whose output and end OUTPUT reads.
    pub fn command(&mut self, line: &str) -> Result<u32, Error> {
        if line.trim().is_empty() || line.len() > COMMAND_MAX { return Err(Error::TooBig); }
        let mut r = [0u8; 16];
        let n = self.master.call(channel::PROGRAMS, kind::COMMAND, line.as_bytes(), &mut r)?;
        u32_at(&r[..n], 0).ok_or(Error::Protocol)
    }

    /// Starts service `unit` again from `path`, a file the other end holds, or from its boot image when `path` is empty.
    pub fn replace(&mut self, unit: &str, path: &str) -> Result<(), Error> {
        if unit.is_empty() || unit.len() > UNIT_MAX || path.len() > REPLACE_PATH_MAX { return Err(Error::TooBig); }
        let mut p = [0u8; 1 + UNIT_MAX + REPLACE_PATH_MAX];
        p[0] = unit.len() as u8;
        p[1..1 + unit.len()].copy_from_slice(unit.as_bytes());
        p[1 + unit.len()..1 + unit.len() + path.len()].copy_from_slice(path.as_bytes());
        self.master.call(channel::PROGRAMS, kind::REPLACE, &p[..1 + unit.len() + path.len()], &mut [0u8; 8]).map(|_| ())
    }

    /// Restarts the other end's machine; it answers first.
    pub fn reboot(&mut self) -> Result<(), Error> {
        self.master.call(channel::CONTROL, kind::REBOOT, &[], &mut [0u8; 8]).map(|_| ())
    }

    /// The most input events one INPUT can carry at the payload agreed in the hello.
    pub fn input_max(&self) -> usize { INPUT_MAX.min((self.chunk + DATA_HEAD) / 8) }

    /// Input events posted on the other end's machine, in order (800-LNK-0032): how many it posted.
    pub fn input(&mut self, words: &[u64]) -> Result<u32, Error> {
        if words.is_empty() || words.len() > self.input_max() { return Err(Error::TooBig); }
        let mut p = [0u8; INPUT_MAX * 8];
        for (i, w) in words.iter().enumerate() { p[8 * i..8 * i + 8].copy_from_slice(&w.to_le_bytes()); }
        let mut r = [0u8; 16];
        let n = self.master.call(channel::INPUT, kind::INPUT, &p[..8 * words.len()], &mut r)?;
        u32_at(&r[..n], 0).ok_or(Error::Protocol)
    }

    /// Console bytes to the other end, its console's output since the last call back into `out`.
    pub fn console(&mut self, input: &[u8], out: &mut [u8]) -> Result<usize, Error> {
        let mut r = [0u8; MAX_PAYLOAD];
        let n = self.master.call(channel::CONSOLE, kind::CONSOLE, input, &mut r)?;
        out.get_mut(..n).ok_or(Error::TooBig)?.copy_from_slice(&r[..n]);
        Ok(n)
    }
}

/// What the slave's end keeps: a directory of files, a log, a console. Each refuses with a `code`.
pub trait Files {
    /// Starts `name` afresh, dropping any put left unfinished.
    fn create(&mut self, name: &str, size: u64) -> Result<(), u8>;
    fn write_at(&mut self, offset: u64, data: &[u8]) -> Result<(), u8>;
    /// The file written whole and its SHA-256 matching `digest`: kept; otherwise removed.
    fn commit(&mut self, digest: &[u8; 32], matches: bool) -> Result<(), u8>;
    fn open(&mut self, name: &str) -> Result<u64, u8>;
    fn read_at(&mut self, offset: u64, out: &mut [u8]) -> Result<usize, u8>;
    /// "name\tsize\n" lines from entry `cursor` into `out`; the next cursor, None at the end.
    fn list(&mut self, cursor: u32, out: &mut [u8]) -> Result<(usize, Option<u32>), u8>;
    fn stat(&mut self, _name: &str) -> Result<(u64, [u8; 32]), u8> { Err(code::UNSUPPORTED) }
    fn delete(&mut self, _name: &str) -> Result<(), u8> { Err(code::UNSUPPORTED) }
    fn log(&mut self, _cursor: u64, _out: &mut [u8]) -> Result<(usize, u64), u8> { Err(code::UNSUPPORTED) }
    fn console(&mut self, _input: &[u8], _out: &mut [u8]) -> Result<usize, u8> { Err(code::UNSUPPORTED) }
    /// Makes `path` and its missing parents; an existing directory is no error.
    fn mkdir(&mut self, _path: &str) -> Result<(), u8> { Err(code::UNSUPPORTED) }
    /// Moves `from` to `to`; an existing file `to` is replaced only with `replace` (EXISTS otherwise).
    fn rename(&mut self, _from: &str, _to: &str, _replace: bool) -> Result<(), u8> { Err(code::UNSUPPORTED) }
    /// Removes directory `path`, empty (NOT_EMPTY otherwise) or with `recursive` whole.
    fn rmdir(&mut self, _path: &str, _recursive: bool) -> Result<(), u8> { Err(code::UNSUPPORTED) }
    /// As `list` for directory `path` ("" the root), a directory's name ending in `/`.
    fn list_dir(&mut self, _path: &str, _cursor: u32, _out: &mut [u8]) -> Result<(usize, Option<u32>), u8> { Err(code::UNSUPPORTED) }
    /// Starts program `path` with `args`: the run's number and the program's PID.
    fn run(&mut self, _path: &str, _args: &str) -> Result<(u32, u64), u8> { Err(code::UNSUPPORTED) }
    /// Run `run`'s output from `cursor` into `out`, and its state.
    fn output(&mut self, _run: u32, _cursor: u64, _out: &mut [u8]) -> Result<RunOutput, u8> { Err(code::UNSUPPORTED) }
    fn stop(&mut self, _run: u32) -> Result<(), u8> { Err(code::UNSUPPORTED) }
    /// "run\tpid\tstate\tname\n" lines from entry `cursor`; the next cursor, None at the end.
    fn runs(&mut self, _cursor: u32, _out: &mut [u8]) -> Result<(usize, Option<u32>), u8> { Err(code::UNSUPPORTED) }
    /// Runs `line` in the shell (at most COMMAND_MAX bytes, not empty): a run whose output and end `output` gives.
    fn command(&mut self, _line: &str) -> Result<u32, u8> { Err(code::UNSUPPORTED) }
    /// Starts service `unit` again from `path` (a name under the store), or from its boot image when `path` is "".
    fn replace(&mut self, _unit: &str, _path: &str) -> Result<(), u8> { Err(code::UNSUPPORTED) }
    /// Restarts the machine once this request is answered.
    fn reboot(&mut self) -> Result<(), u8> { Err(code::UNSUPPORTED) }
    /// Posts input events (1 to INPUT_MAX words; 0 is the attention key) in order: how many it posted.
    fn input(&mut self, _words: &[u64]) -> Result<u32, u8> { Err(code::UNSUPPORTED) }
    /// Milliseconds since the slave's machine started, for POLL's answer (100004-LNK-0052); None gives an empty one.
    fn uptime_ms(&mut self) -> Option<u64> { None }
}

/// A store kept elsewhere (a static, so a large buffer is off the stack).
impl<F: Files + ?Sized> Files for &mut F {
    fn create(&mut self, name: &str, size: u64) -> Result<(), u8> { (**self).create(name, size) }
    fn write_at(&mut self, offset: u64, data: &[u8]) -> Result<(), u8> { (**self).write_at(offset, data) }
    fn commit(&mut self, digest: &[u8; 32], matches: bool) -> Result<(), u8> { (**self).commit(digest, matches) }
    fn open(&mut self, name: &str) -> Result<u64, u8> { (**self).open(name) }
    fn read_at(&mut self, offset: u64, out: &mut [u8]) -> Result<usize, u8> { (**self).read_at(offset, out) }
    fn list(&mut self, cursor: u32, out: &mut [u8]) -> Result<(usize, Option<u32>), u8> { (**self).list(cursor, out) }
    fn stat(&mut self, name: &str) -> Result<(u64, [u8; 32]), u8> { (**self).stat(name) }
    fn delete(&mut self, name: &str) -> Result<(), u8> { (**self).delete(name) }
    fn log(&mut self, cursor: u64, out: &mut [u8]) -> Result<(usize, u64), u8> { (**self).log(cursor, out) }
    fn console(&mut self, input: &[u8], out: &mut [u8]) -> Result<usize, u8> { (**self).console(input, out) }
    fn mkdir(&mut self, path: &str) -> Result<(), u8> { (**self).mkdir(path) }
    fn rename(&mut self, from: &str, to: &str, replace: bool) -> Result<(), u8> { (**self).rename(from, to, replace) }
    fn rmdir(&mut self, path: &str, recursive: bool) -> Result<(), u8> { (**self).rmdir(path, recursive) }
    fn list_dir(&mut self, path: &str, cursor: u32, out: &mut [u8]) -> Result<(usize, Option<u32>), u8> { (**self).list_dir(path, cursor, out) }
    fn run(&mut self, path: &str, args: &str) -> Result<(u32, u64), u8> { (**self).run(path, args) }
    fn output(&mut self, run: u32, cursor: u64, out: &mut [u8]) -> Result<RunOutput, u8> { (**self).output(run, cursor, out) }
    fn stop(&mut self, run: u32) -> Result<(), u8> { (**self).stop(run) }
    fn runs(&mut self, cursor: u32, out: &mut [u8]) -> Result<(usize, Option<u32>), u8> { (**self).runs(cursor, out) }
    fn command(&mut self, line: &str) -> Result<u32, u8> { (**self).command(line) }
    fn replace(&mut self, unit: &str, path: &str) -> Result<(), u8> { (**self).replace(unit, path) }
    fn reboot(&mut self) -> Result<(), u8> { (**self).reboot() }
    fn input(&mut self, words: &[u64]) -> Result<u32, u8> { (**self).input(words) }
    fn uptime_ms(&mut self) -> Option<u64> { (**self).uptime_ms() }
}

/// A file's name as the slave takes it: one component, printable, none of `/ \ :` and not `.` or `..`.
pub fn plain_name(raw: &[u8]) -> Option<&str> {
    let name = core::str::from_utf8(raw).ok()?;
    let bad = |c: char| c.is_control() || matches!(c, '/' | '\\' | ':' | '\0');
    (!name.is_empty() && name.len() <= NAME_MAX && name != "." && name != ".." && !name.chars().any(bad)).then_some(name)
}

/// A path as the slave takes it (800-LNK-0010): plain names joined by single `/`, at most NAME_MAX bytes; no empty,
/// `.` or `..` component, so it stays below the slave's directory.
pub fn path_name(raw: &[u8]) -> Option<&str> {
    let path = core::str::from_utf8(raw).ok()?;
    (!path.is_empty() && path.len() <= NAME_MAX && path.split('/').all(|c| plain_name(c.as_bytes()).is_some())).then_some(path)
}

/// A put in progress: its name, size, the bytes written and their hash.
struct Put { name: [u8; NAME_MAX], name_len: usize, size: u64, done: u64, sha: Sha256 }

/// The slave's side of the requests over `Files`: SHA-256 of what is written, in order, and of what is read. A put
/// left unfinished is resumed by the next put of the same name and size.
pub struct FileService<F: Files> {
    pub files: F,
    writing: Option<Put>,
    reading: Option<(u64, u64, Sha256)>,
    /// What the master's hello and negotiation agreed: the largest answer, the preamble.
    pub agreed: Agreed,
    /// What this end offers in a negotiation: the largest payload it takes, and the preamble.
    pub max_payload: usize,
    pub preamble: bool,
    /// The name this end gives in its hello.
    name: [u8; 64],
    name_len: usize,
}

impl<F: Files> FileService<F> {
    pub fn new(files: F) -> Self {
        Self { files, writing: None, reading: None, agreed: Agreed::v1(V1_MAX_PAYLOAD), max_payload: MAX_PAYLOAD, preamble: true, name: [0; 64], name_len: 0 }
    }

    pub fn set_name(&mut self, name: &str) {
        self.name_len = name.len().min(self.name.len());
        self.name[..self.name_len].copy_from_slice(&name.as_bytes()[..self.name_len]);
    }

    /// Adds a note after the name for the master to show, whole or not at all: false when it does not fit.
    pub fn set_note(&mut self, note: &str) -> bool {
        let at = self.name_len;
        let end = at + NOTE.len() + note.len();
        if end > self.name.len() { return false; }
        self.name[at..at + NOTE.len()].copy_from_slice(NOTE.as_bytes());
        self.name[at + NOTE.len()..end].copy_from_slice(note.as_bytes());
        self.name_len = end;
        true
    }
}

impl<F: Files> Service for FileService<F> {
    fn preamble(&self) -> bool { self.agreed.preamble }

    fn handle(&mut self, ch: u8, k: u8, p: &[u8], reply: &mut [u8]) -> Result<usize, u8> {
        let limit = self.agreed.max_payload.min(reply.len());
        let reply = &mut reply[..limit];
        match (ch, k) {
            // The slave's uptime, where it knows it; an empty answer as before where it does not (100004-LNK-0052).
            (channel::CONTROL, kind::POLL) => match self.files.uptime_ms() {
                Some(t) => { reply[..8].copy_from_slice(&t.to_le_bytes()); Ok(8) }
                None => Ok(0),
            },
            (channel::CONTROL, kind::REBOOT) => self.files.reboot().map(|_| 0),
            (channel::CONTROL, kind::HELLO) => {
                let theirs = (u16_at(p, 2).ok_or(code::BAD_REQUEST)? as usize).clamp(MIN_PAYLOAD, V1_MAX_PAYLOAD);
                // A master of protocol 3 gets the preamble from this answer on, and NEGOTIATE for larger frames.
                // FALLBACK (800-LNK-0061): one of protocol 1 is answered as before; it goes once every machine runs a link of protocol 3.
                let version = if p[0] >= PROTOCOL { PROTOCOL } else { crate::frame::VERSION };
                self.agreed = Agreed { preamble: version >= PROTOCOL && self.preamble, version, ..Agreed::v1(theirs) };
                reply[..4].copy_from_slice(&[version, ROLE_SLAVE, V1_MAX_PAYLOAD as u8, (V1_MAX_PAYLOAD >> 8) as u8]);
                reply[4..4 + self.name_len].copy_from_slice(&self.name[..self.name_len]);
                Ok(4 + self.name_len)
            }
            (channel::CONTROL, kind::NEGOTIATE) => {
                let flags = if self.preamble { FLAG_PREAMBLE } else { 0 };
                let ours = self.max_payload.clamp(MIN_PAYLOAD, MAX_PAYLOAD);
                self.agreed = agree(flags, ours, p).ok_or(code::BAD_REQUEST)?;
                reply[..5].copy_from_slice(&offer(flags, ours));
                Ok(5)
            }
            (channel::FILES, kind::PUT_OPEN) => {
                let size = u64_at(p, 0).ok_or(code::BAD_REQUEST)?;
                let name = path_name(&p[8..]).ok_or(code::DENIED)?;
                let same = |w: &Put| w.size == size && &w.name[..w.name_len] == name.as_bytes();
                let resume = match &self.writing {
                    Some(w) if same(w) => w.done,
                    _ => {
                        self.writing = None;
                        self.files.create(name, size)?;
                        let mut put = Put { name: [0; NAME_MAX], name_len: name.len(), size, done: 0, sha: Sha256::new() };
                        put.name[..name.len()].copy_from_slice(name.as_bytes());
                        self.writing = Some(put);
                        0
                    }
                };
                reply[..8].copy_from_slice(&resume.to_le_bytes());
                Ok(8)
            }
            (channel::FILES, kind::PUT_DATA) => {
                let offset = u64_at(p, 0).ok_or(code::BAD_REQUEST)?;
                let data = &p[DATA_HEAD..];
                let w = self.writing.as_mut().ok_or(code::BAD_REQUEST)?;
                if offset != w.done || offset + data.len() as u64 > w.size { return Err(code::BAD_REQUEST); }
                self.files.write_at(offset, data)?;
                w.sha.update(data);
                w.done += data.len() as u64;
                Ok(0)
            }
            (channel::FILES, kind::PUT_CLOSE) => {
                let digest: [u8; 32] = p.try_into().map_err(|_| code::BAD_REQUEST)?;
                let w = self.writing.take().ok_or(code::BAD_REQUEST)?;
                let matches = w.done == w.size && w.sha.finish() == digest;
                self.files.commit(&digest, matches)?;
                if matches { Ok(0) } else { Err(code::MISMATCH) }
            }
            (channel::FILES, kind::GET_OPEN) => {
                let name = path_name(p).ok_or(code::DENIED)?;
                let size = self.files.open(name)?;
                self.reading = Some((size, 0, Sha256::new()));
                reply[..8].copy_from_slice(&size.to_le_bytes());
                Ok(8)
            }
            (channel::FILES, kind::GET_DATA) => {
                let (offset, want) = (u64_at(p, 0).ok_or(code::BAD_REQUEST)?, u16_at(p, 8).ok_or(code::BAD_REQUEST)? as usize);
                let (size, done, sha) = self.reading.as_mut().ok_or(code::BAD_REQUEST)?;
                if offset != *done || offset >= *size { return Err(code::BAD_REQUEST); }
                let want = want.min(reply.len()).min((*size - offset) as usize);
                let n = self.files.read_at(offset, &mut reply[..want])?;
                sha.update(&reply[..n]);
                *done += n as u64;
                Ok(n)
            }
            (channel::FILES, kind::GET_CLOSE) => {
                let (_, _, sha) = self.reading.take().ok_or(code::BAD_REQUEST)?;
                reply[..32].copy_from_slice(&sha.finish());
                Ok(32)
            }
            (channel::FILES, kind::STAT) => {
                let (size, digest) = self.files.stat(path_name(p).ok_or(code::DENIED)?)?;
                reply[..8].copy_from_slice(&size.to_le_bytes());
                reply[8..40].copy_from_slice(&digest);
                Ok(40)
            }
            (channel::FILES, kind::DELETE) => self.files.delete(path_name(p).ok_or(code::DENIED)?).map(|_| 0),
            (channel::FILES, kind::MKDIR) => self.files.mkdir(path_name(p).ok_or(code::DENIED)?).map(|_| 0),
            (channel::FILES, kind::MOVE) => {
                let (flags, len) = (*p.first().ok_or(code::BAD_REQUEST)?, *p.get(1).ok_or(code::BAD_REQUEST)? as usize);
                let from = path_name(p.get(2..2 + len).ok_or(code::BAD_REQUEST)?).ok_or(code::DENIED)?;
                let to = path_name(&p[2 + len..]).ok_or(code::DENIED)?;
                self.files.rename(from, to, flags & 1 != 0).map(|_| 0)
            }
            (channel::FILES, kind::RMDIR) => {
                let flags = *p.first().ok_or(code::BAD_REQUEST)?;
                self.files.rmdir(path_name(&p[1..]).ok_or(code::DENIED)?, flags & 1 != 0).map(|_| 0)
            }
            (channel::FILES, kind::LIST_DIR) => {
                let cursor = u32_at(p, 0).ok_or(code::BAD_REQUEST)?;
                let path = if p.len() == 4 { "" } else { path_name(&p[4..]).ok_or(code::DENIED)? };
                let (n, next) = self.files.list_dir(path, cursor, &mut reply[4..])?;
                reply[..4].copy_from_slice(&next.unwrap_or(u32::MAX).to_le_bytes());
                Ok(4 + n)
            }
            (channel::FILES, kind::LIST) => {
                let cursor = u32_at(p, 0).ok_or(code::BAD_REQUEST)?;
                let (n, next) = self.files.list(cursor, &mut reply[4..])?;
                reply[..4].copy_from_slice(&next.unwrap_or(u32::MAX).to_le_bytes());
                Ok(4 + n)
            }
            (channel::LOG, kind::LOG) => {
                let cursor = u64_at(p, 0).ok_or(code::BAD_REQUEST)?;
                let (n, next) = self.files.log(cursor, &mut reply[8..])?;
                reply[..8].copy_from_slice(&next.to_le_bytes());
                Ok(8 + n)
            }
            (channel::CONSOLE, kind::CONSOLE) => self.files.console(p, reply),
            (channel::INPUT, kind::INPUT) => {
                if p.is_empty() || p.len() % 8 != 0 || p.len() > INPUT_MAX * 8 { return Err(code::BAD_REQUEST); }
                let mut words = [0u64; INPUT_MAX];
                let n = p.len() / 8;
                for (i, w) in words[..n].iter_mut().enumerate() { *w = u64_at(p, 8 * i).ok_or(code::BAD_REQUEST)?; }
                let posted = self.files.input(&words[..n])?;
                reply[..4].copy_from_slice(&posted.to_le_bytes());
                Ok(4)
            }
            (channel::PROGRAMS, kind::RUN) => {
                let len = *p.first().ok_or(code::BAD_REQUEST)? as usize;
                let path = path_name(p.get(1..1 + len).ok_or(code::BAD_REQUEST)?).ok_or(code::DENIED)?;
                let args = core::str::from_utf8(&p[1 + len..]).map_err(|_| code::BAD_REQUEST)?;
                let (run, pid) = self.files.run(path, args)?;
                reply[..4].copy_from_slice(&run.to_le_bytes());
                reply[4..12].copy_from_slice(&pid.to_le_bytes());
                Ok(12)
            }
            (channel::PROGRAMS, kind::OUTPUT) => {
                let (run, cursor) = (u32_at(p, 0).ok_or(code::BAD_REQUEST)?, u64_at(p, 4).ok_or(code::BAD_REQUEST)?);
                let o = self.files.output(run, cursor, &mut reply[OUTPUT_HEAD..])?;
                if o.from < cursor { return Err(code::IO); }
                reply[0] = o.state;
                reply[1..5].copy_from_slice(&o.exit.to_le_bytes());
                reply[5..13].copy_from_slice(&o.from.to_le_bytes());
                Ok(OUTPUT_HEAD + o.len)
            }
            (channel::PROGRAMS, kind::STOP) => self.files.stop(u32_at(p, 0).ok_or(code::BAD_REQUEST)?).map(|_| 0),
            (channel::PROGRAMS, kind::RUNS) => {
                let cursor = u32_at(p, 0).ok_or(code::BAD_REQUEST)?;
                let (n, next) = self.files.runs(cursor, &mut reply[4..])?;
                reply[..4].copy_from_slice(&next.unwrap_or(u32::MAX).to_le_bytes());
                Ok(4 + n)
            }
            (channel::PROGRAMS, kind::COMMAND) => {
                let line = core::str::from_utf8(p).map_err(|_| code::BAD_REQUEST)?;
                if line.trim().is_empty() || line.len() > COMMAND_MAX || line.chars().any(|c| c.is_control()) { return Err(code::BAD_REQUEST); }
                let run = self.files.command(line)?;
                reply[..4].copy_from_slice(&run.to_le_bytes());
                Ok(4)
            }
            (channel::PROGRAMS, kind::REPLACE) => {
                let len = *p.first().ok_or(code::BAD_REQUEST)? as usize;
                let unit = core::str::from_utf8(p.get(1..1 + len).ok_or(code::BAD_REQUEST)?).map_err(|_| code::BAD_REQUEST)?;
                if unit.is_empty() || unit.len() > UNIT_MAX || !unit.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') { return Err(code::BAD_REQUEST); }
                let rest = &p[1 + len..];
                let path = if rest.is_empty() { "" } else { path_name(rest).ok_or(code::DENIED)? };
                if path.len() > REPLACE_PATH_MAX { return Err(code::DENIED); }
                self.files.replace(unit, path).map(|_| 0)
            }
            _ => Err(code::UNSUPPORTED),
        }
    }
}
