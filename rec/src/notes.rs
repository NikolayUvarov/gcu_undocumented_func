//! What is kept beside a recording (269-APP-0270), until the store's assertions hold it: its marks, and where the
//! microphone's sound was lost, both in milliseconds from the file's start, as JSON. No system calls: tests/rec_host.rs.
use alloc::string::String;
use alloc::vec::Vec;
use core::fmt::Write;
use mind::json::{Malformed, Reader};

/// The most of either that is kept: past it a recording has them no more.
pub const MOST: usize = 1000;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Notes { pub marks: Vec<u64>, pub lost: Vec<u64> }

impl Notes {
    pub fn is_empty(&self) -> bool { self.marks.is_empty() && self.lost.is_empty() }

    /// The file's text, for the recording `name`, which is there for a reader: no program reads it back.
    pub fn text(&self, name: &str) -> String {
        let mut text = String::new();
        let _ = write!(text, "{{\"recording\":\"{}\",\"marks_ms\":{:?},\"lost_ms\":{:?}}}\n", name.replace(['"', '\\'], "'"), self.marks, self.lost);
        text
    }

    /// A file's text read back; members it does not know are passed over. What is past the end of the recording's `ms`
    /// is left out: a mark is written at once, the sound it stands in up to a second later.
    pub fn read(text: &[u8], ms: u64) -> Result<Notes, Malformed> {
        let (mut reader, mut notes, mut key) = (Reader::new(text)?, Notes::default(), [0; 32]);
        reader.object()?;
        while let Some(key) = reader.key(&mut key)? {
            let list = match key { b"marks_ms" => &mut notes.marks, b"lost_ms" => &mut notes.lost, _ => { reader.skip()?; continue; } };
            reader.array()?;
            while reader.item()? {
                let at = reader.integer()?;
                if at <= ms && list.len() < MOST { list.push(at); }
            }
        }
        reader.end()?;
        Ok(notes)
    }
}
