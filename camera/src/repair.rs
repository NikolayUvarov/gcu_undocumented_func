//! What was recorded, read again: a recording cut before its end made whole, a picture found by its time, whole segments
//! exported under a list of their own (205-APP-0196).
use crate::{segments, write_still};
use alloc::format;
use alloc::string::String;
use mind::avi::{self, Index};
use mind::fs::{File, MODE_WRITE};

// A recording's file after `-f`: what it holds, its length, and where its whole chunks ended before the repair.
pub struct Repaired { pub frames: u32, pictures: usize, blocks: usize, samples: u32, rate: Option<u32>, len: usize, chunks: usize, was: usize, changed: bool }

impl Repaired {
    pub fn line(&self, path: &str) -> String {
        let sound = self.rate.map_or(String::new(), |rate| format!(", {} SOUND BLOCKS ({} SAMPLES AT {} HZ)", self.blocks, self.samples, rate));
        if !self.changed { return format!("WHOLE {}: {} FRAMES ({} PICTURES){}, {} BYTES; NOTHING TO REPAIR", path, self.frames, self.pictures, sound, self.len); }
        format!("REPAIRED {}: {} FRAMES ({} PICTURES){}, THE CHUNKS WHOLE IN {} OF {} BYTES; {} BYTES WITH THE INDEX", path, self.frames, self.pictures, sound, self.chunks, self.was, self.len)
    }
}

// An AVI this camera or `record` wrote: its shape and its chunks' index, read again chunk by chunk.
fn read_index(path: &str, file: &File) -> Result<(avi::Shape, Index), String> {
    let failed = |e: mind::fs::Error| format!("{}: {:?}", path, e);
    let mut head = alloc::vec![0u8; avi::header_len(Some(avi::Sound { rate: 1, channels: 1 })).min(file.size())];
    let got = file.read_at(0, &mut head).map_err(failed)?;
    let shape = avi::shape(&head[..got]).ok_or_else(|| format!("{}: not an AVI file that camera or record wrote", path))?;
    let mut error = None;
    let index = avi::scan(&shape, file.size(), &mut |at, buffer| file.read_at(at, buffer).unwrap_or_else(|e| { error = Some(e); 0 }));
    match error { Some(e) => Err(failed(e)), None => Ok((shape, index)) }
}

/// Whether a file is a recording whose index was never written: its header alone is read.
pub fn cut(path: &str) -> bool {
    let mut head = [0u8; avi::header_len(Some(avi::Sound { rate: 1, channels: 1 }))];
    let got = File::open(path).and_then(|file| file.read_at(0, &mut head)).unwrap_or(0);
    avi::shape(&head[..got]).is_some_and(|shape| !shape.indexed)
}

pub fn repair(path: &str) -> Result<Repaired, String> {
    let failed = |e: mind::fs::Error| format!("{}: {:?}", path, e);
    let mut file = File::open_mode(path, MODE_WRITE).map_err(failed)?;
    let len = file.size();
    let (shape, index) = read_index(path, &file)?;
    let table = index.index();
    let mut repaired = Repaired { frames: index.frames.len() as u32, pictures: index.frames.iter().filter(|f| f.1 > 0).count(), blocks: index.blocks.len(), samples: index.samples(),
                                  rate: index.sound.map(|s| s.rate), len, chunks: index.end(), was: len, changed: false };
    let mut tail = alloc::vec![0u8; table.len()];
    if len == index.end() + table.len() && file.read_at(index.end(), &mut tail).map_err(failed)? == tail.len() && tail == table { return Ok(repaired); }
    file.write_at(index.end(), &table).map_err(failed)?;
    file.write_at(0, &avi::header(shape.width, shape.height, shape.fps, &index, true)).map_err(failed)?;
    if len > index.end() + table.len() { file.truncate(index.end() + table.len()).map_err(failed)?; }
    file.flush().map_err(failed)?;
    (repaired.len, repaired.changed) = (index.end() + table.len(), true);
    Ok(repaired)
}

// A list of at most 1 MiB, read whole.
fn read_list(path: &str) -> Result<(String, segments::List), String> {
    let failed = |e: mind::fs::Error| format!("{}: {:?}", path, e);
    let file = File::open(path).map_err(failed)?;
    if file.size() > 1 << 20 { return Err(format!("{}: larger than a recording list (1 MiB)", path)); }
    let mut bytes = alloc::vec![0u8; file.size()];
    let got = file.read_at(0, &mut bytes).map_err(failed)?;
    bytes.truncate(got);
    let text = String::from_utf8(bytes).map_err(|_| format!("{}: not a recording list ({} {})", path, segments::MAGIC, segments::VERSION))?;
    let list = segments::parse(&text).map_err(|e| format!("{}: {}", path, e))?;
    Ok((text, list))
}

// -f: an AVI given its index again, or a list whose recording was cut (the power gone, the program killed): a last line
// cut short is dropped, and the segments after its last line are repaired and listed in order, up to the first that is
// missing or holds no frame.
pub fn repair_any(path: &str) -> Result<String, String> {
    let mut magic = [0u8; 4];
    let _ = File::open(path).map_err(|e| format!("{}: {:?}", path, e))?.read_at(0, &mut magic);
    if &magic != b"MIND" { return repair(path).map(|r| r.line(path)); }
    let failed = |e: mind::fs::Error| format!("{}: {:?}", path, e);
    let (text, mut list) = read_list(path)?;
    let mut file = File::open_mode(path, MODE_WRITE).map_err(failed)?;
    let cut = text.len() - list.whole;
    if cut > 0 { file.truncate(list.whole).map_err(failed)?; }
    let (listed, mut len, mut repaired, mut stop) = (list.segments.len(), list.whole, 0, String::new());
    loop {
        let segment = segments::segment_path(path, list.segments.len());
        if File::open(&segment).is_err() { break; }
        let r = match repair(&segment) { Ok(r) => r, Err(e) => { stop = format!("; {}", e); break; } };
        if r.frames == 0 { stop = format!("; {} HOLDS NO FRAME, NOT LISTED", segment); break; }
        repaired += r.changed as usize;
        let (first_frame, head) = (list.frames(), list.head);
        let first_sample = if head.rate > 0 { segments::sample_of(first_frame, head.rate, head.fps) } else { 0 };
        let line = segments::Segment { name: String::from(segments::file_name(&segment)), first_frame, frames: r.frames, first_sample, samples: r.samples as u64, bytes: r.len as u64 };
        len += file.write_at(len, line.line().as_bytes()).map_err(failed)?;
        list.segments.push(line);
    }
    file.flush().map_err(failed)?;
    let added = list.segments.len() - listed;
    if added == 0 && cut == 0 { return Ok(format!("WHOLE {}: {} SEGMENTS, {} FRAMES; NOTHING TO REPAIR{}", path, listed, list.frames(), stop)); }
    let dropped = if cut > 0 { format!(", A LINE CUT SHORT DROPPED ({} BYTES)", cut) } else { String::new() };
    Ok(format!("REPAIRED {}: {} SEGMENTS LISTED, {} ADDED ({} OF THEM REPAIRED){}, {} FRAMES{}", path, listed, added, repaired, dropped, list.frames(), stop))
}

// -p: the picture shown `ms` after the recording's start, found by the list and the segment's index, written as a BMP.
// An empty frame repeats the one before it, so the picture is the last one at or before that frame.
pub fn picture(path: &str, ms: u64, out: &str) -> Result<String, String> {
    let (_, list) = read_list(path)?;
    let (mut n, frame) = segments::at(&list, ms).ok_or_else(|| format!("{}: {} MS IS PAST ITS END ({} FRAMES AT {}/S)", path, ms, list.frames(), list.head.fps))?;
    let (asked, mut up_to) = (list.segments[n].first_frame + frame as u64, frame);
    loop {
        let segment = segments::beside(path, &list.segments[n].name);
        let file = File::open(&segment).map_err(|e| format!("{}: {:?}", segment, e))?;
        let (shape, index) = read_index(&segment, &file)?;
        if let Some(shown) = segments::picture_at(&index.frames, up_to) {
            let (offset, len) = index.frames[shown as usize];
            let mut jpeg = alloc::vec![0u8; len as usize];
            file.read_at(index.start() + offset as usize - 4 + 8, &mut jpeg).map_err(|e| format!("{}: {:?}", segment, e))?;
            let (width, height) = (shape.width as usize, shape.height as usize);
            let mut pixels = alloc::vec![0u32; width * height];
            let got = mind::jpegdec::decode(&jpeg, width.max(height), &mut |y, row| {
                let fit = width.min(row.len());
                if y < height { pixels[y * width..y * width + fit].copy_from_slice(&row[..fit]); }
            }).map_err(|e| format!("{} FRAME {}: {}", segment, shown, e))?;
            if got != (width, height) { return Err(format!("{} FRAME {}: {}X{}, NOT THE RECORDING'S {}X{}", segment, shown, got.0, got.1, width, height)); }
            let size = write_still(out, &pixels, width, height)?;
            let whole = list.segments[n].first_frame + shown as u64;
            return Ok(format!("PICTURE {} AT {} MS, FRAME {}: THE PICTURE OF FRAME {} ({} FRAME {}), {}X{}, {} JPEG BYTES; {} {} BYTES", path, ms, asked,
                              whole, list.segments[n].name, shown, width, height, len, out, size));
        }
        if n == 0 { return Err(format!("{}: no picture up to {} MS", path, ms)); }
        (n, up_to) = (n - 1, u32::MAX);
    }
}

// A file copied whole in pieces of 64 KiB; its length.
fn copy(from: &str, to: &str) -> Result<usize, String> {
    let source = File::open(from).map_err(|e| format!("{}: {:?}", from, e))?;
    let mut target = File::create(to).map_err(|e| format!("{}: {:?}", to, e))?;
    let mut piece = alloc::vec![0u8; 64 * 1024];
    let mut done = 0;
    while done < source.size() {
        let got = source.read_at(done, &mut piece).map_err(|e| format!("{}: {:?}", from, e))?;
        if got == 0 { break; }
        target.write_at(done, &piece[..got]).map_err(|e| format!("{}: {:?}", to, e))?;
        done += got;
    }
    target.flush().map_err(|e| format!("{}: {:?}", to, e))?;
    Ok(done)
}

// -x: the whole segments from `from` to `to` milliseconds copied beside `out` under its name, then their list written
// last, so that an export cut short lists nothing it did not copy.
pub fn export(path: &str, from: u64, to: u64, out: &str) -> Result<String, String> {
    let (_, list) = read_list(path)?;
    let range = segments::covering(&list, from, to);
    if range.is_empty() { return Err(format!("{}: no segment from {} MS to {} MS ({} FRAMES AT {}/S)", path, from, to, list.frames(), list.head.fps)); }
    let part = segments::export(&list, range.clone(), out);
    let mut bytes = 0;
    for (old, new) in list.segments[range.clone()].iter().zip(&part.segments) { bytes += copy(&segments::beside(path, &old.name), &segments::beside(out, &new.name))?; }
    let mut file = File::create(out).map_err(|e| format!("{}: {:?}", out, e))?;
    file.write_at(0, part.text().as_bytes()).map_err(|e| format!("{}: {:?}", out, e))?;
    file.flush().map_err(|e| format!("{}: {:?}", out, e))?;
    let (first, last) = (&list.segments[range.start], &list.segments[range.end - 1]);
    let ms = |frame: u64| frame * 1000 / list.head.fps as u64;
    Ok(format!("EXPORTED {} FROM {} MS TO {} MS: {} SEGMENTS ({} TO {}), FRAMES {} TO {} ({} MS TO {} MS, WHOLE SEGMENTS), {} BYTES; LISTED IN {}", path, from, to,
               part.segments.len(), first.name, last.name, first.first_frame, last.first_frame + last.frames as u64 - 1, ms(first.first_frame),
               ms(last.first_frame + last.frames as u64), bytes, out))
}
