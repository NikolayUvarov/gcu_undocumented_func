//! The small files `play` keeps for itself (268-APP-0388): the last list, the place in it, whose gains are applied. Each
//! is written a call to the disk at a time, between the writes of the sound: on a busy machine the calls together take
//! longer than what is queued plays. No system calls: tests/play_host.rs runs it on the host.
use alloc::string::String;
use alloc::vec::Vec;

/// One call: a part of the text goes to its place in the file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Call<'a> { Remove, Create, Write(usize, &'a [u8]), Finish }

/// The most written at once.
pub const PART: usize = 16 << 10;

/// The texts to be written, each with its file's name; `step`: the calls made for the first.
#[derive(Default)]
pub struct Keep { texts: Vec<(String, String)>, step: usize }

impl Keep {
    /// `text` is to be file `name`, in place of one that still waits for it.
    pub fn ask(&mut self, name: &str, text: String) {
        let begun = usize::from(self.step > 0);
        match self.texts.iter_mut().skip(begun).find(|(other, _)| other == name) {
            Some((_, waiting)) => *waiting = text,
            None => self.texts.push((String::from(name), text)),
        }
    }

    /// Lets `call` make the next call for a file; None: there is none. A file whose call failed is given up: its name, and why.
    pub fn step(&mut self, call: impl FnOnce(&str, Call) -> Result<(), String>) -> Option<Result<(), (String, String)>> {
        let (name, text) = self.texts.first()?;
        let at = self.step.saturating_sub(2) * PART;
        let what = match self.step {
            0 => Call::Remove,
            1 => Call::Create,
            _ if at < text.len() => Call::Write(at, &text.as_bytes()[at..text.len().min(at + PART)]),
            _ => Call::Finish,
        };
        let done = call(name, what);
        if done.is_ok() && what != Call::Finish { self.step += 1; return Some(Ok(())); }
        self.step = 0;
        let (name, _) = self.texts.remove(0);
        Some(done.map_err(|why| (name, why)))
    }
}
