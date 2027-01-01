//! Office Open XML texts, `.docx` (258-APP-0342): read, and written so that what nobody changed stays as the file has it. No
//! system calls: tested on the host by tests/write_docx_host.rs.
mod blank;
pub mod boxes;
pub mod captions;
mod cells;
mod contents;
pub mod ends;
mod fields;
mod charts;
mod figures;
mod inner;
mod looks;
pub mod numbering;
mod outline;
mod package;
pub mod parts;
pub mod ranks;
pub mod reading;
pub mod refers;
pub mod remarks;
pub mod section;
mod spread;
mod styles;
mod writing;

use crate::comments::gathered;
use crate::doc::Document;
use crate::office::looks::named;
use crate::office::own::single;
use crate::office::LARGEST;
use alloc::collections::{BTreeMap, BTreeSet};
use alloc::string::String;
use alloc::vec::Vec;
use mind::numbers::Numbers;
use mind::package::Files;
use styles::Styles;
use crate::styles::Styles as Looks;

pub use writing::write;

/// What a part leads to: the last word of the relation's kind, and a part's name or an address outside of the file.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Relation { pub kind: String, /** The whole of it. */ pub of: String, pub to: String, pub outside: bool }
/// By their names.
pub type Relations = BTreeMap<String, Relation>;

/// What the other parts of a file say of its text: the styles, the lists, where the text, its notes, its heads and its feet lead
/// to, the names of the comments, which heads and feet are there with nothing in them, which of those of other sections are feet, and how
/// many more there are.
#[derive(Default)]
pub struct Around { pub styles: Styles, pub numbers: Numbers, pub relations: Vec<Relations>, pub comments: BTreeSet<String>, pub blank: [bool; 6], pub others: Vec<bool>, pub left: usize, /** The series of captions whose numbers are counted; none: the file says which can be. */ pub series: Option<crate::office::captions::Series>, /** The places that references lead to; none: all can be some. */ pub refers: Option<crate::office::refers::Known>, /** The words of tables begin where the text does. */ pub out: bool, /** It is only shown: what would have to be kept as it is for a file is read as what it shows. */ pub seen: bool }

/// The document in a file's bytes, without the file itself.
pub fn read(bytes: &[u8]) -> Result<Document, &'static str> {
    let files = Files::open(bytes, LARGEST, "this is no whole .docx file")?;
    let (mut content, texts) = package::Texts::read(&files)?;
    let mut refers = None;
    loop {
        let mut document = made(&files, content, &texts, refers)?;
        // With some fields that are no references here it is read once more.
        refers = crate::office::refers::resolved(&mut document);
        if refers.is_none() { document.source.heads = crate::contents::read(&document); return Ok(document); }
        content = core::mem::take(&mut document.source.text);
    }
}
fn made(files: &Files, content: String, texts: &package::Texts, refers: Option<crate::office::refers::Known>) -> Result<Document, &'static str> {
    let mut around = Around { refers, ..texts.around() };
    let mut document = reading::parsed(content, &texts.parts, &around)?;
    gathered(&mut document, remarks::told(&texts.remarks), |_, kept| remarks::sign(kept));
    let leads = texts.leads();
    document.source.headed = texts.ends.headed.clone();
    parts::read(&mut document, texts.parts[0].clone(), &|id| texts.end(&leads, id));
    document.source.paper = document.paper;
    crate::sheets::held(&mut document);
    document.widened(files, &|raw, paper, _| reading::shown(raw, paper));
    crate::boxes::dressed(&mut document, |raw, paper| boxes::look(raw, paper, &texts.theme));
    let styles = Styles::with(&texts.styles, blank::STYLES, &document.source.text, &Default::default(), &texts.letters);
    document.source.named = named(&document, |raw| styles.of(raw), styles.standard());
    let numbers = numbering::read(&texts.numbering);
    let (book, names) = (styles.book(&numbers), document.source.named.clone());
    document.styles = Looks { step: texts.step(), ..book.table(&names) };
    document.source.places = ranks::read(&mut document, &styles, &numbers, &names, [true; crate::headings::LEVELS]);
    document.source.styles = document.styles;
    let inks = boxes::inks(&document, &texts.theme);
    single(&mut document, &[], (&book, &names), &inks, |raw| styles.stood(raw, &numbers), |_, raw| styles.words(raw));
    document.recording = texts.recording();
    document.source.recording = document.recording;
    // Words in shapes are as the file has them: their numbers and references are not reckoned anew.
    (around.refers, around.series, around.seen) = (Some(Default::default()), Some(Default::default()), true);
    let text = core::mem::take(&mut document.source.text);
    let mut ways = inner::Ways { files, theme: &texts.theme, kinds: figures::Kinds::of(&text), around, styles: &styles, numbers: &numbers, book: &book, names, looks: document.styles, paper: document.source.paper };
    figures::drawn(&mut document, &mut ways, 0);
    document.source.text = text;
    Ok(document)
}
