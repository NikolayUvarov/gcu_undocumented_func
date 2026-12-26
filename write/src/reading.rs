//! Files read by a worker (258-APP-0341, MC-11.11): it has a file's bytes and nothing else of write's. What it answers is looked
//! through (write::wire), and while it reads it can be stopped.
use alloc::string::String;
use mind::apart::{self, Bytes, Reader};
use mind::waited::{Program, Seen};
use write::doc::Format;
use write::{files, wire};

const WRITE: Program = Program { name: "write", log: "WRITE" };

/// At the start of `main`: a worker lives and ends here.
pub fn serve() {
    apart::serve(|asked| {
        let answer = wire::put(&files::read_named(asked.bytes, files::Named::from(asked.question)));
        asked.answer(answer.len(), |out| out.copy_from_slice(&answer))
    })
}

/// The document in a file's bytes.
pub fn document(bytes: Bytes, path: &str, seen: Seen) -> Result<wire::Read, String> {
    let reader = Reader::start(&bytes, files::Named::of(path) as u64).map_err(|lost| WRITE.why(lost))?;
    let answer = WRITE.answer(reader, path, seen)?;
    let (mut document, charset) = wire::take(answer.as_slice())?;
    drop(answer);
    // What is saved later carries the archive's other parts.
    if document.source.format != Format::Markdown { document.source.package = bytes.as_slice().into(); }
    Ok((document, charset))
}
