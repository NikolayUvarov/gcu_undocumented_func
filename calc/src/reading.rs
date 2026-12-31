//! Files read by a worker (259-APP-0335, MC-11.11): it has a file's bytes and nothing else of calc's. What it answers is
//! checked (calc::wire), and while it reads it can be stopped.
use alloc::string::String;
use calc::csv::Reading;
use calc::files::{self, Opened, Parsed};
use calc::text_form::SHOWN;
use calc::value::Locale;
use calc::wire::{self, Ask};
use mind::apart::{self, Bytes, Reader};
use mind::waited::{self, Seen};

const CALC: waited::Program = waited::Program { name: "calc", log: "CALC" };

/// At the start of `main`: a worker lives and ends here.
pub fn serve() {
    apart::serve(|asked| {
        let Ask { first, locale, reading } = Ask::of_word(asked.question);
        let answer = if first { files::first(asked.bytes, locale, reading, SHOWN as u32) } else { files::parse(asked.bytes, locale, reading) };
        asked.answer(wire::length(&answer), |out| wire::put(&answer, out))
    })
}

/// All of the book in a file's bytes.
pub fn book(bytes: &Bytes, path: &str, read_only: bool, locale: Locale, reading: Reading, seen: Seen) -> Result<Opened, String> {
    read(bytes, path, Ask { first: false, locale, reading }, seen).map(|parsed| parsed.of(path, read_only))
}
/// The first rows of a text.
pub fn first(bytes: &Bytes, path: &str, locale: Locale, reading: Reading, seen: Seen) -> Result<Parsed, String> { read(bytes, path, Ask { first: true, locale, reading }, seen) }

fn read(bytes: &Bytes, path: &str, ask: Ask, seen: Seen) -> Result<Parsed, String> {
    let reader = Reader::start(bytes, ask.word()).map_err(|lost| CALC.why(lost))?;
    let answer = CALC.answer(reader, path, seen)?;
    wire::take(answer.as_slice(), ask.locale)
}
