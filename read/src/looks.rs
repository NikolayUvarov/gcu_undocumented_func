//! How pages look (266-APP-0325): set in fonts or in the screen's cells, in the book's own or in ours, how large, on what paper; one file for all texts,
//! as JSON in the program's own directory. No system calls: tested on the host by tests/read_page_host.rs.
use crate::page::{Colours, PAPERS, SIZES};
use alloc::format;
use alloc::string::String;
use mind::json::{Malformed, Reader};

/// The file's name; a text's record has one of another kind.
pub const FILE: &str = "looks";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Looks { /** Set in fonts, not in cells. */ pub page: bool, /** In the fonts the book brings, if it does (266-APP-0326). */ pub own: bool, pub size: u16, /** Of `PAPERS`. */ pub paper: usize, /** The same for PDF files, whose pages have colours of their own (266-APP-0331). */ pub sheet: usize }

impl Default for Looks { fn default() -> Self { Self { page: true, own: true, size: 20, paper: 0, sheet: 1 } } }

impl Looks {
    pub fn colours(&self) -> &'static Colours { &PAPERS[self.paper % PAPERS.len()] }
    pub fn sheet(&self) -> &'static Colours { &PAPERS[self.sheet % PAPERS.len()] }
    /// The next size up or down; whether there is one.
    pub fn step(&mut self, larger: bool) -> bool {
        let next = if larger { SIZES.iter().find(|&&size| size > self.size) } else { SIZES.iter().rev().find(|&&size| size < self.size) };
        if let Some(&size) = next { self.size = size; }
        next.is_some()
    }
    pub fn text(&self) -> String { format!("{{\"page\":{},\"own\":{},\"size\":{},\"paper\":\"{}\",\"sheet\":\"{}\"}}\n", self.page as u8, self.own as u8, self.size, self.colours().name, self.sheet().name) }
    /// Members it does not know are passed over, and so are a size and a paper there are not.
    pub fn read(text: &[u8]) -> Result<Self, Malformed> {
        let (mut reader, mut looks, mut key, mut string) = (Reader::new(text)?, Self::default(), [0u8; 32], [0u8; 32]);
        reader.object()?;
        while let Some(member) = reader.key(&mut key)? {
            match member {
                b"page" => looks.page = reader.integer()? != 0,
                b"own" => looks.own = reader.integer()? != 0,
                b"size" => { let size = reader.integer()?; if let Some(&size) = SIZES.iter().find(|&&one| one as u64 == size) { looks.size = size; } }
                b"paper" | b"sheet" => { let of = if member == b"paper" { &mut looks.paper } else { &mut looks.sheet }; let name = reader.string(&mut string)?; if let Some(paper) = PAPERS.iter().position(|one| one.name.as_bytes() == name) { *of = paper; } }
                _ => reader.skip()?,
            }
        }
        reader.end()?;
        Ok(looks)
    }
}
