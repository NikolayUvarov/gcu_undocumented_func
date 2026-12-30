//! The archive around an OpenDocument text: its other parts carried over, and what they say of the text put right.
use super::{blank, DOCUMENT};
use crate::office::xml::{added, escaped, find};
use crate::office::GENERATOR;
use crate::pictures::Part;
use alloc::collections::BTreeSet;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use mind::deflate::Archive;
use mind::package::{owned, Files};
use mind::xml::{local, Event, Reader};

/// Parts that say of the text what is no longer so: the picture of its first page, and who signed it.
fn stale(name: &str) -> bool { name.starts_with("Thumbnails/") || name == "META-INF/documentsignatures.xml" || name == "META-INF/macrosignatures.xml" || name == "layout-cache" }

fn manifest(old: &str, more: &[Part]) -> String {
    let (mut out, mut from, mut reader) = (String::with_capacity(old.len()), 0, Reader::new(old.as_bytes()));
    while let Some(event) = reader.next() {
        let Event::Start(tag) = event else { continue };
        if local(tag.name) != b"file-entry" { continue; }
        let name = owned(&tag, "full-path");
        let range = reader.start..reader.at();
        if stale(&name) || name == "Thumbnails/" { out.push_str(&old[from..range.start]); from = range.end; if !tag.empty { reader.next(); from = reader.at(); } }
        // What was made of a template is a text.
        if name == "/" { out.push_str(&old[from..range.start]); out.push_str(&old[range.clone()].replace(&format!("{DOCUMENT}-template"), DOCUMENT)); from = range.end; }
    }
    out.push_str(&old[from..]);
    if more.is_empty() { return out; }
    // What stands before the names there.
    let before = |name: &str| out.find(name).map_or("manifest:", |at| &out[out[..at].rfind(['<', ' ', '\n', '\t']).map_or(at, |from| from + 1)..at]);
    let (space, own) = (before("file-entry"), before("full-path="));
    let more: String = more.iter().map(|part| format!("<{space}file-entry {own}full-path=\"{}\" {own}media-type=\"{}\"/>", escaped(&part.name), part.kind.media)).collect();
    let end = out.rfind("</").unwrap_or(out.len());
    out.insert_str(end, &more);
    out
}

/// Who wrote it and when; what was counted in the text is no longer so.
fn meta(old: &str, when: Option<((u32, u32, u32), u32)>) -> String {
    let mut out = String::from(old);
    if find(&out, "office:meta").is_none() { return out; }
    match find(&out, "meta:generator") {
        Some(found) if !found.empty => out.replace_range(found.inside, GENERATOR),
        Some(found) => out.replace_range(found.whole, &format!("<meta:generator>{GENERATOR}</meta:generator>")),
        None => out = added(&out, "office:meta", "", &format!("<meta:generator>{GENERATOR}</meta:generator>")),
    }
    if let Some(found) = find(&out, "meta:document-statistic") { out.replace_range(found.whole, ""); }
    if let Some(((year, month, day), second)) = when {
        let when = format!("{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}", second / 3600, second / 60 % 60, second % 60);
        match find(&out, "dc:date") { Some(found) if !found.empty => out.replace_range(found.inside, &when), Some(_) => {} None if out.contains("xmlns:dc=") => out = added(&out, "office:meta", "", &format!("<dc:date>{when}</dc:date>")), None => {} }
    }
    out
}

/// The archive: `old` with another text and other styles if there are, or a new one; `more`: the pictures it gets.
pub fn packed(old: Option<&Files>, content: Option<&str>, styles: Option<&str>, more: &[Part], when: Option<((u32, u32, u32), u32)>) -> Result<Vec<u8>, &'static str> {
    let part = |name: &str, blank: &str| -> Result<String, &'static str> { Ok(old.map(|old| old.read(name)).transpose()?.flatten().and_then(|bytes| String::from_utf8(bytes).ok()).unwrap_or_else(|| blank.into())) };
    let mut out = Archive::new(when);
    // First and not packed, so that the kind of the file is at a known place of it.
    out.file("mimetype", false);
    out.write(DOCUMENT.as_bytes());
    let (meta, manifest) = (meta(&part("meta.xml", blank::META)?, when), manifest(&part("META-INF/manifest.xml", blank::MANIFEST)?, more));
    let texts = [content.map(|text| ("content.xml", text)), styles.map(|text| ("styles.xml", text)), Some(("meta.xml", meta.as_str())), Some(("META-INF/manifest.xml", manifest.as_str()))].into_iter().flatten();
    let mut met: BTreeSet<&str> = BTreeSet::from(["mimetype"]);
    let settings = old.is_none().then_some(("settings.xml", blank::SETTINGS));
    for (name, text) in texts.chain(settings) { met.insert(name); out.file(name, true); out.write(text.as_bytes()); }
    for part in more { met.insert(&part.name); out.file(&part.name, part.packed()); out.write(&part.bytes); }
    if let Some(old) = old {
        for entry in old.archive.entries() {
            if stale(entry.name) || entry.is_dir() && entry.name == "Thumbnails/" || !met.insert(entry.name) { continue; }
            // What was not packed there is no smaller for it.
            out.file(entry.name, entry.method != 0);
            old.archive.read(&entry, &mut |piece| { out.write(piece); true }).map_err(|_| "a part of the file is damaged")?;
        }
    }
    Ok(out.finish())
}
