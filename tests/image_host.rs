//! Host tests of the picture decoders for `wm`'s background (000-APP-0050): DEFLATE and zlib (libmind/src/inflate.rs),
//! PNG (png.rs), BMP (bmp.rs, 267-APP-0281), GIF (gif.rs, 000-APP-0387), baseline JPEG and the eighth of a progressive one
//! (jpegdec.rs, 268-APP-0265), on files Pillow wrote
//! (tests/data/images/make.py) of known procedural pictures: lossless ones exactly, JPEG within an error bound, and
//! damaged or cut files refused without a panic.
#![allow(dead_code)]
extern crate alloc;
#[path = "../libmind/src/bmp.rs"]
mod bmp;
#[allow(dead_code)]
#[path = "../libmind/src/gif.rs"]
mod gif;
#[path = "../libmind/src/moving.rs"]
mod moving;
#[path = "../libmind/src/webp.rs"]
mod webp;
#[path = "../libmind/src/vp8.rs"]
mod vp8;
#[path = "../libmind/src/vp8_tables.rs"]
mod vp8_tables;
#[path = "../libmind/src/vp8l.rs"]
mod vp8l;
#[path = "../libmind/src/inflate.rs"]
mod inflate;
#[path = "../libmind/src/png.rs"]
mod png;
#[path = "../libmind/src/jpeg.rs"]
mod jpeg;
#[path = "../libmind/src/jpegdec.rs"]
mod jpegdec;

const W: usize = 40;
const H: usize = 24;

// From the repository's root, where scripts/host_tests.sh runs the tests.
fn file(name: &str) -> Vec<u8> { std::fs::read(format!("tests/data/images/{}", name)).unwrap() }

// The pictures the files hold (tests/data/images was written from these).
fn small(x: usize, y: usize) -> u32 { (((x * 6) & 255) << 16 | ((y * 10) & 255) << 8 | ((x + y) * 4) & 255) as u32 }
fn big(x: usize, y: usize) -> u32 {
    let n = (x * 7919 + y * 104_729 + x * y * 31) % 251;
    (((x * 3 + n / 8) & 255) << 16 | ((y * 5 + n / 4) & 255) << 8 | n & 255) as u32
}
fn grey(p: u32) -> u32 { let (r, g, b) = (p >> 16 & 255, p >> 8 & 255, p & 255); (r * 299 + g * 587 + b * 114 + 500) / 1000 }

fn png(name: &str, under: u32) -> Result<(usize, usize, Vec<u32>), &'static str> {
    let data = file(name);
    let mut pixels = Vec::new();
    let (w, h) = png::decode(&data, under, 4096, &mut |y, row| { assert_eq!(y * row.len(), pixels.len(), "rows in order"); pixels.extend_from_slice(row); })?;
    Ok((w, h, pixels))
}

fn jpeg(name: &str) -> Result<(usize, usize, Vec<u32>), &'static str> {
    let data = file(name);
    let mut pixels = Vec::new();
    let (w, h) = jpegdec::decode(&data, 4096, &mut |y, row| { assert_eq!(y * row.len(), pixels.len(), "rows in order"); pixels.extend_from_slice(row); })?;
    Ok((w, h, pixels))
}

// The mean and the largest difference of the channels.
fn error(got: &[u32], want: impl Fn(usize) -> u32) -> (f64, u32) {
    let (mut sum, mut max) = (0u64, 0u32);
    for (i, &p) in got.iter().enumerate() {
        let q = want(i);
        for s in [16, 8, 0] { let d = (p >> s & 255).abs_diff(q >> s & 255); sum += d as u64; max = max.max(d); }
    }
    (sum as f64 / (got.len() * 3) as f64, max)
}

#[test]
fn zlib_streams_of_every_block_kind_decompress() {
    // Fixed Huffman codes.
    let mut out = Vec::new();
    inflate::zlib(&file("fixed.zlib"), &mut |piece| { out.extend_from_slice(piece); true }).unwrap();
    let mut want = b"MIND Core ".repeat(50);
    want.extend(0..=255u8);
    assert_eq!(out, want);
    // A damaged checksum is found; a sink that stops ends it early without an error.
    let mut damaged = file("fixed.zlib");
    *damaged.last_mut().unwrap() ^= 1;
    assert_eq!(inflate::zlib(&damaged, &mut |_| true), Err("the checksum does not match"));
    let mut pieces = 0;
    inflate::zlib(&file("fixed.zlib"), &mut |_| { pieces += 1; false }).unwrap();
    assert_eq!(pieces, 1);
    assert!(inflate::zlib(b"not zlib", &mut |_| true).is_err());
}

#[test]
fn png_pictures_decode_exactly() {
    for name in ["rgb.png", "rgba.png"] {
        let (w, h, pixels) = png(name, 0).unwrap();
        assert_eq!((w, h), (W, H));
        assert_eq!(error(&pixels, |i| small(i % W, i / W)), (0.0, 0), "{}", name);
    }
    let (_, _, pixels) = png("grey.png", 0).unwrap();
    assert!(error(&pixels, |i| { let g = grey(small(i % W, i / W)); g << 16 | g << 8 | g }).1 <= 1);
    // 16 bits a sample: the high byte.
    let (_, _, pixels) = png("grey16.png", 0).unwrap();
    assert!(pixels.iter().enumerate().all(|(i, &p)| { let v = ((i % W * 1500 + i / W * 100) >> 8) as u32; p == v << 16 | v << 8 | v }));
    // A 4-bit palette of 16 colours, close to the picture.
    let (_, _, pixels) = png("palette.png", 0).unwrap();
    let mut colours: Vec<u32> = pixels.clone();
    colours.sort();
    colours.dedup();
    assert!(colours.len() <= 16 && error(&pixels, |i| small(i % W, i / W)).0 < 20.0);
    // Dynamic Huffman codes and stored blocks: the same larger picture.
    let (bw, bh, compressed) = png("big.png", 0).unwrap();
    let (_, _, stored) = png("stored.png", 0).unwrap();
    assert_eq!((bw, bh), (160, 96));
    assert_eq!(compressed, stored);
    assert_eq!(error(&compressed, |i| big(i % 160, i / 160)), (0.0, 0));
    assert_eq!(png::size(&file("big.png")), Some((160, 96)));
    // The compressed data split over many IDAT chunks, cut anywhere (the header and the checksum too): the same.
    for size in [1, 7, 500] {
        let data = rechunk(&file("big.png"), size);
        let mut pixels = Vec::new();
        png::decode(&data, 0, 4096, &mut |_, row| pixels.extend_from_slice(row)).unwrap();
        assert_eq!(pixels, compressed, "IDAT chunks of {} bytes", size);
    }
}

/// The one colour that a PNG without alpha calls clear shows what is under it.
#[test]
fn a_png_with_one_clear_colour() {
    for (name, samples, bytes) in [("grey.png", 1, 1), ("grey16.png", 1, 2), ("rgb.png", 3, 1)] {
        let data = file(name);
        let (_, _, plain) = png(name, 0).unwrap();
        // That of the dot at 7, 3.
        let own = plain[3 * W + 7];
        let key: Vec<u8> = if bytes == 2 { ((7 * 1500 + 3 * 100) as u16).to_be_bytes().to_vec() } else { [16, 8, 0][..samples].iter().flat_map(|n| [0, (own >> n) as u8]).collect() };
        let mut clear = data[..33].to_vec();
        clear.extend((key.len() as u32).to_be_bytes());
        clear.extend(b"tRNS");
        clear.extend(&key);
        clear.extend([0; 4]);
        clear.extend(&data[33..]);
        let mut pixels = Vec::new();
        png::decode(&clear, 0x12_3456, 4096, &mut |_, row| pixels.extend_from_slice(row)).unwrap();
        for (i, (&got, &was)) in pixels.iter().zip(&plain).enumerate() {
            let same = if bytes == 2 { i % W * 1500 + i / W * 100 == 7 * 1500 + 3 * 100 } else { was == own };
            assert_eq!(got, if same { 0x12_3456 } else { was }, "{name} at {}, {}", i % W, i / W);
        }
    }
}

// A PNG with its IDAT data in chunks of `size` bytes (their CRCs left zero: the decoder does not read them).
fn rechunk(data: &[u8], size: usize) -> Vec<u8> {
    let (mut out, mut idat, mut at) = (data[..8].to_vec(), Vec::new(), 8);
    let chunk = |out: &mut Vec<u8>, kind: &[u8], body: &[u8]| { out.extend((body.len() as u32).to_be_bytes()); out.extend(kind); out.extend(body); out.extend([0; 4]); };
    while at + 12 <= data.len() {
        let len = u32::from_be_bytes(data[at..at + 4].try_into().unwrap()) as usize;
        let (kind, body) = (&data[at + 4..at + 8], &data[at + 8..at + 8 + len]);
        if kind == b"IDAT" { idat.extend_from_slice(body); } else {
            if kind == b"IEND" { for piece in idat.chunks(size) { chunk(&mut out, b"IDAT", piece); } }
            chunk(&mut out, kind, body);
        }
        at += 12 + len;
    }
    out
}

#[test]
fn baseline_jpeg_pictures_decode_close_to_the_original() {
    for (name, mean) in [("plain.jpg", 4.0), ("444.jpg", 3.0), ("restart.jpg", 4.0)] {
        let (w, h, pixels) = jpeg(name).unwrap();
        assert_eq!((w, h), (W, H));
        let (e, max) = error(&pixels, |i| small(i % W, i / W));
        assert!(e < mean && max < 64, "{}: mean {:.2}, largest {}", name, e, max);
    }
    let (_, _, pixels) = jpeg("grey.jpg").unwrap();
    let (e, _) = error(&pixels, |i| { let g = grey(small(i % W, i / W)); g << 16 | g << 8 | g });
    assert!(e < 3.0, "{}", e);
    // Against libjpeg's own decoding of each file (Pillow's, written beside it as RGB bytes). Full-resolution colour
    // and grey match but for IDCT rounding; 4:2:0 differs by libjpeg's smoothed chroma where this decoder repeats
    // each chroma sample, most on the noise picture (big.jpg).
    for (name, mean, largest) in [("big444.jpg", 0.2, 4), ("444.jpg", 0.2, 4), ("grey.jpg", 0.2, 2), ("plain.jpg", 2.5, 12), ("restart.jpg", 2.5, 12), ("big.jpg", 9.0, 128)] {
        let (_, _, pixels) = jpeg(name).unwrap();
        let reference = file(&format!("{}.rgb", name));
        let (e, max) = error(&pixels, |i| (reference[i * 3] as u32) << 16 | (reference[i * 3 + 1] as u32) << 8 | reference[i * 3 + 2] as u32);
        assert!(e < mean && max <= largest, "{}: mean {:.2}, largest {}", name, e, max);
    }
    let (bw, bh, _) = jpeg("big.jpg").unwrap();
    assert_eq!((bw, bh), (160, 96));
    assert_eq!(jpegdec::size(&file("big.jpg")), Some((160, 96)));
    assert_eq!(jpeg("progressive.jpg").err(), Some("a progressive JPEG"));
    // Flat halves on block edges (the wm suite's pictures): the colours themselves.
    let halves = |i: usize| if i % 64 < 32 { 0xC08040 } else { 0x4080C0 };
    assert_eq!(error(&jpeg("halves.jpg").unwrap().2, halves).1, 0);
    assert_eq!(error(&png("halves.png", 0).unwrap().2, halves).1, 0);
}

fn preview(data: &[u8]) -> Result<(usize, usize, Vec<u32>), &'static str> {
    let mut pixels = Vec::new();
    let (w, h) = jpegdec::preview(data, 4096, &mut |y, row| { assert_eq!(y * row.len(), pixels.len(), "rows in order"); pixels.extend_from_slice(row); })?;
    Ok((w, h, pixels))
}

#[test]
fn a_progressive_jpeg_gives_an_eighth_of_its_size() {
    // 268-APP-0265, against libjpeg's own scaling of each file by 1/8. It reads all the bits of the means and this decoder
    // all but the last, so each sample is within half a step of the first coefficient; of 4:2:0 colour libjpeg takes
    // twice the detail, from more of the coefficients, and only the lightness is as near.
    for (name, mean, largest) in [("eighthgrey.jpg", 0.6, 1), ("eighth444.jpg", 1.5, 3), ("eighth420.jpg", 8.0, 20)] {
        let (w, h, pixels) = preview(&file(name)).unwrap();
        assert_eq!((w, h, jpegdec::size(&file(name))), (26, 12, Some((203, 90))), "{name}");
        let reference = file(&format!("{name}.eighth"));
        assert_eq!(reference.len(), pixels.len() * 3);
        let wanted = |i: usize| (reference[i * 3] as u32) << 16 | (reference[i * 3 + 1] as u32) << 8 | reference[i * 3 + 2] as u32;
        let (e, max) = error(&pixels, wanted);
        assert!(e <= mean && max <= largest, "{name}: mean {e:.2}, largest {max}");
        let light = pixels.iter().enumerate().map(|(i, &p)| grey(p).abs_diff(grey(wanted(i)))).max().unwrap();
        assert!(light <= 2, "{name}: {light} in lightness");
        assert_eq!(jpeg(name).err(), Some(jpegdec::PROGRESSIVE));
    }
    // The means alone, a scan for each component, against what make.py wrote in it: 4:2:0, steps of two from the middle
    // grey. libjpeg smooths such a file, whose other coefficients are not known, so it is no reference here.
    let (w, h, pixels) = preview(&file("eighthsplit.jpg")).unwrap();
    assert_eq!((w, h), (26, 12));
    for (i, &p) in pixels.iter().enumerate() {
        let (x, y) = ((i % 26) as i32, (i / 26) as i32);
        let sample = |mean: i32| (128 + 2 * mean).clamp(0, 255) as f64;
        let (l, cb, cr) = (sample((x * 5 - y * 9).rem_euclid(50) - 25), sample(x / 2 * 3 - 20) - 128.0, sample(25 - y / 2 * 7) - 128.0);
        for (shift, want) in [(16, l + 1.402 * cr), (8, l - 0.344_136 * cb - 0.714_136 * cr), (0, l + 1.772 * cb)] {
            assert!(((p >> shift & 255) as f64 - want.clamp(0.0, 255.0)).abs() <= 0.51, "{x} {y} {shift}: {p:06x}, {want}");
        }
    }
    assert_eq!(preview(&file("progressive.jpg")).map(|(w, h, _)| (w, h)), Ok((5, 3)));
    // What is no progressive JPEG, one too large, and one cut before its means are whole; what comes after them is not read.
    assert_eq!((preview(&file("plain.jpg")).err(), preview(&file("rgb.png")).err()), (Some("a JPEG that is not progressive"), Some("not a JPEG")));
    assert_eq!(jpegdec::preview(&file("eighth420.jpg"), 202, &mut |_, _| {}).err(), Some("too large a JPEG"));
    for name in ["eighth420.jpg", "eighth444.jpg", "eighthgrey.jpg", "eighthsplit.jpg"] {
        let (data, whole) = (file(name), preview(&file(name)).unwrap());
        let least = (0..=data.len()).find(|&cut| preview(&data[..cut]).is_ok()).unwrap();
        for cut in least..data.len() { assert!(preview(&data[..cut]).unwrap() == whole, "{name}: {cut}"); }
        assert!(name == "eighthsplit.jpg" || least < data.len() / 2, "{name}: {least} of {}", data.len());
        // Every byte changed in turn: refused or not, never a panic.
        for i in 0..data.len().min(least + 40) { for value in [0, 0xFF, data[i] ^ 0x11] {
            let mut changed = data.clone();
            changed[i] = value;
            let _ = preview(&changed);
            let _ = jpegdec::decode(&changed, 4096, &mut |_, _| {});
        } }
    }
}

// The ground that make.py lays under what is clear.
const GROUND: u32 = 0x33_6699;
fn gif(data: &[u8]) -> Result<(usize, usize, Vec<u32>), &'static str> {
    let mut pixels = Vec::new();
    let (w, h) = gif::decode(data, GROUND, 4096, &mut |y, row| { assert_eq!(y * row.len(), pixels.len(), "rows in order"); pixels.extend_from_slice(row); })?;
    Ok((w, h, pixels))
}
fn as_pillow(name: &str) -> Vec<u32> { file(&format!("{name}.rgb")).chunks(3).map(|c| u32::from_be_bytes([0, c[0], c[1], c[2]])).collect() }

/// GIF pictures (000-APP-0387) are those that Pillow reads: few colours, rows interlaced with a clear colour, codes that fill
/// their table, and the first of two.
#[test]
fn gif_pictures_decode_exactly() {
    for (name, size) in [("few.gif", (13, 7)), ("clear.gif", (W, H)), ("noise.gif", (160, 96)), ("moving.gif", (13, 7))] {
        let data = file(name);
        let (w, h, pixels) = gif(&data).unwrap();
        assert_eq!(((w, h), gif::size(&data)), (size, Some(size)), "{name}");
        assert!(pixels == as_pillow(name), "{name}");
        // What comes after its last row is not asked for; before that, a file cut anywhere is refused.
        let whole = (0..=data.len()).find(|&cut| gif(&data[..cut]).is_ok()).unwrap();
        for cut in 0..data.len() { assert_eq!(gif(&data[..cut]).is_ok(), cut >= whole, "{name}: {cut}"); }
        // Every byte changed in turn: refused or not, never a panic.
        for at in 0..data.len().min(1500) { for value in [0, 0xFF, data[at] ^ 0x11] {
            let mut changed = data.clone();
            changed[at] = value;
            let _ = gif(&changed);
        } }
    }
    assert!(as_pillow("clear.gif").contains(&GROUND));
    assert!(gif::decode(&file("noise.gif"), 0, 100, &mut |_, _| {}).is_err());
    assert_eq!((gif(b"GIF89a\x01\0\x01\0\0\0\0;").err(), gif(b"GIF87b").err()), (Some("a GIF without a picture"), Some("not a GIF")));
}

/// A picture smaller than its file's screen stands at its place there, and the rest is clear; what goes beyond is cut.
#[test]
fn a_gif_picture_has_a_place_on_its_screen() {
    let (data, own) = (file("few.gif"), as_pillow("few.gif"));
    let at = data.iter().rposition(|&byte| byte == b',').unwrap();
    assert_eq!(data[at + 5..at + 9], [13, 0, 7, 0]);
    for interlaced in [false, true] { for (left, top, w, h) in [(4, 2, 20, 10), (0, 0, 13, 9), (3, 1, 8, 5), (20, 1, 15, 8), (2, 9, 30, 9), (0, 0, 1, 1)] {
        let mut placed = data.clone();
        (placed[6], placed[8], placed[at + 1], placed[at + 3]) = (w as u8, h as u8, left as u8, top as u8);
        // The same rows in another order.
        let order: Vec<usize> = if interlaced { placed[at + 9] |= 0x40; vec![0, 4, 2, 6, 1, 3, 5] } else { (0..7).collect() };
        let want: Vec<u32> = (0..w * h).map(|n| (n % w, n / w)).map(|(x, y)| if (left..left + 13).contains(&x) && (top..top + 7).contains(&y) { own[order.iter().position(|&row| row == y - top).unwrap() * 13 + x - left] } else { GROUND }).collect();
        assert_eq!(gif(&placed), Ok((w, h, want)), "{left} {top} of {w} by {h}");
    } }
}

/// The pictures of a GIF that moves (267-APP-0389) lie one over another as ImageMagick and ffmpeg lay them, in whatever order
/// they are asked for.
#[test]
fn the_pictures_of_a_moving_gif_follow_one_another() {
    let (data, all) = (file("moves.gif"), as_pillow("moves.gif"));
    let want: Vec<&[u32]> = all.chunks(24 * 16).collect();
    let stage = |data: &[u8]| moving::Stage::new(data, GROUND, 24 * 16);
    assert_eq!((moving::count(&data), moving::count(&file("moving.gif")), moving::count(&file("few.gif")), moving::count(b"GIF8")), ((6, Some(3)), (2, Some(0)), (1, None), (0, None)));
    assert_eq!(gif(&data).unwrap(), (24, 16, want[0].to_vec()));
    let pauses = [200, 50, 100, 700, 120, 330];
    for first in 0..6 { for then in 0..6 {
        let mut stage = stage(&data).unwrap();
        for number in [first, then, then, 5, 0] { assert_eq!((stage.show(&data, number), &stage.dots[..] == want[number]), (Ok(pauses[number]), true), "{number} of {first} and {then}"); }
    } }
    // A picture there is not leaves it empty, and it begins anew.
    let mut whole = stage(&data).unwrap();
    assert_eq!((whole.show(&data, 6), whole.dots.iter().all(|&dot| dot == GROUND)), (Err("there are fewer pictures in it"), true));
    assert_eq!((whole.show(&data, 3), &whole.dots[..] == want[3]), (Ok(700), true));
    assert_eq!((whole.show(&file("moving.gif"), 4), whole.show(b"GIF", 0)), (Err("another picture"), Err("not a GIF")));
    assert_eq!((moving::Stage::new(&data, 0, 383).err(), stage(b"GIF89a\x01\0\x01\0").err()), (Some("too large a moving picture"), Some("a GIF cut short")));
    // Cut anywhere it has those that are whole; every byte changed in turn: never a panic.
    for cut in 0..data.len() {
        let (count, _) = moving::count(&data[..cut]);
        let Ok(mut stage) = stage(&data[..cut]) else { assert_eq!(count, 0); continue };
        for number in 0..=count { if stage.show(&data[..cut], number).is_ok() { assert!(number < count && stage.dots == want[number], "{number} of {cut} bytes"); } else { assert!(number + 1 >= count, "{number} of {count} in {cut} bytes"); } }
        for value in [0, 1, 0xFF, data[cut] ^ 0x11, data[cut] ^ 0x80] {
            let mut changed = data.clone();
            changed[cut] = value;
            let Ok(mut stage) = moving::Stage::new(&changed, GROUND, 1 << 22) else { continue };
            for number in (0..moving::count(&changed).0.min(9)).rev().chain(0..3) { let _ = stage.show(&changed, number); }
        }
    }
}

/// Real files: MIND_FILES names a list of GIF files, MIND_TO the directory their pictures go to, dot by dot (0xRRGGBB).
#[test]
#[ignore]
fn moving_gifs_are_drawn() {
    let (list, to) = (std::env::var("MIND_FILES").unwrap(), std::env::var("MIND_TO").unwrap());
    for (nth, name) in std::fs::read_to_string(list).unwrap().lines().enumerate() {
        let data = std::fs::read(name).unwrap();
        let (count, repeats) = moving::count(&data);
        let mut stage = match moving::Stage::new(&data, GROUND, 1 << 26) { Ok(stage) => stage, Err(why) => { println!("{nth} {name}: {why}"); continue; } };
        let (mut out, mut ms, mut drawn, since) = (Vec::new(), 0, 0, std::time::Instant::now());
        for number in 0..count { match stage.show(&data, number) { Ok(pause) => { ms += pause; drawn += 1; out.extend(stage.dots.iter().flat_map(|dot| dot.to_be_bytes())); } Err(why) => { println!("{nth} {name}: {number}: {why}"); break; } } }
        println!("{nth} {}x{} {drawn} of {count}, {ms} ms, {repeats:?}, in {} ms: {name}", stage.width, stage.height, since.elapsed().as_millis());
        std::fs::write(format!("{to}/{nth}.rgb0"), out).unwrap();
    }
}

// The rows of a picture as an interlaced PNG stores them, in one block that is not packed.
fn woven(depth: u8, colour: u8, w: usize, h: usize, sample: &dyn Fn(usize, usize, usize) -> u32) -> Vec<u8> {
    let channels = [1, 0, 3, 1, 2, 0, 4][colour as usize];
    let mut data = Vec::new();
    for (left, top, across, down) in [(0, 0, 8, 8), (4, 0, 8, 8), (0, 4, 4, 8), (2, 0, 4, 4), (0, 2, 2, 4), (1, 0, 2, 2), (0, 1, 1, 2)] {
        for y in (top..h).step_by(down) {
            let bits: Vec<u8> = (left..w).step_by(across).flat_map(|x| (0..channels).flat_map(move |k| (0..depth).rev().map(move |bit| (sample(x, y, k) >> bit & 1) as u8))).collect();
            if bits.is_empty() { continue; }
            data.push(0);
            data.extend(bits.chunks(8).map(|eight| eight.iter().enumerate().fold(0, |byte, (nth, bit)| byte | bit << (7 - nth))));
        }
    }
    let length = data.len() as u16;
    let packed = [&[0x78, 1, 1][..], &length.to_le_bytes(), &(!length).to_le_bytes(), &data].concat();
    let chunk = |kind: &[u8], body: &[u8]| [&(body.len() as u32).to_be_bytes()[..], kind, body, &[0; 4]].concat();
    let head = [&(w as u32).to_be_bytes()[..], &(h as u32).to_be_bytes(), &[depth, colour, 0, 0, 1]].concat();
    let palette: Vec<u8> = (0..=255u8).flat_map(|n| [n, 255 - n, n.wrapping_mul(7)]).collect();
    [b"\x89PNG\r\n\x1a\n".to_vec(), chunk(b"IHDR", &head), chunk(b"PLTE", &palette), chunk(b"IDAT", &packed), chunk(b"IEND", &[])].concat()
}

/// Interlaced PNG pictures (000-APP-0387): those that Pillow reads the same, and every small size of every kind of sample,
/// where some of the seven passes are empty.
#[test]
fn interlaced_png_pictures_decode_exactly() {
    for (name, most) in [("woven1.png", 0), ("woven4.png", 0), ("woven8.png", 0), ("woven16.png", 1)] {
        let (_, _, pixels) = png(name, GROUND).unwrap();
        let want = as_pillow(name);
        assert!(pixels.len() == want.len() && error(&pixels, |i| want[i]).1 <= most, "{name}");
        let data = file(name);
        for cut in 0..data.len() - 16 { assert!(png::decode(&data[..cut], 0, 4096, &mut |_, _| {}).is_err(), "{name}: {cut}"); }
        for at in 0..data.len() { for value in [0, 0xFF, data[at] ^ 0x11] {
            let mut changed = data.clone();
            changed[at] = value;
            let _ = png::decode(&changed, 0, 4096, &mut |_, _| {});
        } }
    }
    for (depth, colour) in [(1, 0), (2, 0), (4, 0), (8, 0), (16, 0), (1, 3), (2, 3), (4, 3), (8, 3), (8, 2), (16, 2), (8, 4), (16, 4), (8, 6), (16, 6)] {
        for (w, h) in (1..=10).flat_map(|w| (1..=10).map(move |h| (w, h))) {
            let sample = |x: usize, y: usize, k: usize| ((x * 40_503 + y * 7919 + k * 104_729 + x * y * 977) % 65_521) as u32 & ((1 << depth) - 1);
            let data = woven(depth, colour, w, h, &sample);
            let picture = png::Png::open(&data, 100).unwrap();
            let (mut next, channels) = (0, picture.channels());
            picture.rows(&mut |y, line| {
                assert_eq!((y, line.len()), (next, picture.stride()));
                next += 1;
                for x in 0..w { for k in 0..channels {
                    let got = (0..depth as usize).fold(0, |got, bit| { let at = (x * channels + k) * depth as usize + bit; got << 1 | u32::from(line[at / 8] >> (7 - at % 8) & 1) });
                    assert_eq!(got, sample(x, y, k), "{depth} {colour}, {w} by {h}: {x} {y} {k}");
                } }
            }).unwrap();
            assert_eq!(next, h);
        }
    }
}

#[test]
fn damaged_pictures_are_refused_without_a_panic() {
    for name in ["rgb.png", "big.png", "palette.png", "plain.jpg", "restart.jpg", "big.jpg"] {
        let data = file(name);
        for cut in (0..data.len()).step_by((data.len() / 37).max(1)) {
            let short = &data[..cut];
            let _ = png::decode(short, 0, 4096, &mut |_, _| {});
            let _ = jpegdec::decode(short, 4096, &mut |_, _| {});
        }
        // Bytes changed here and there.
        let mut changed = data.clone();
        for i in (20..changed.len()).step_by(13) { changed[i] = changed[i].wrapping_mul(7).wrapping_add(3); }
        let _ = png::decode(&changed, 0, 4096, &mut |_, _| {});
        let _ = jpegdec::decode(&changed, 4096, &mut |_, _| {});
    }
    // Too large for the limit.
    assert_eq!(png("big.png", 0).map(|p| p.0).ok(), Some(160));
    assert!(png::decode(&file("big.png"), 0, 100, &mut |_, _| {}).is_err());
    assert!(jpegdec::decode(&file("big.jpg"), 100, &mut |_, _| {}).is_err());
}

// ---- 158-DRV-0084: a camera's Motion JPEG frames. ----

// A JPEG without its Huffman tables (DHT segments), as a UVC camera may send its frames.
fn without_tables(data: &[u8]) -> Vec<u8> {
    let mut out = data[..2].to_vec();
    let mut at = 2;
    while at + 4 <= data.len() && data[at] == 0xFF {
        let (marker, len) = (data[at + 1], u16::from_be_bytes([data[at + 2], data[at + 3]]) as usize);
        if marker != 0xC4 { out.extend_from_slice(&data[at..at + 2 + len]); }
        at += 2 + len;
        if marker == 0xDA { out.extend_from_slice(&data[at..]); break; }
    }
    out
}

// The start of a JPEG's entropy-coded data: past its scan header.
fn scan_start(data: &[u8]) -> usize {
    let mut at = 2;
    loop {
        let (marker, len) = (data[at + 1], u16::from_be_bytes([data[at + 2], data[at + 3]]) as usize);
        at += 2 + len;
        if marker == 0xDA { return at; }
    }
}

fn encoded(w: usize, h: usize, quality: u8) -> Vec<u8> {
    let pixels: Vec<u32> = (0..w * h).map(|i| big(i % w, i / w)).collect();
    let mut out = Vec::new();
    jpeg::Encoder::new(quality).encode(&pixels, w, h, w, &mut out);
    out
}

fn decoded(data: &[u8]) -> Result<(usize, usize, Vec<u32>), &'static str> {
    let mut pixels = Vec::new();
    let (w, h) = jpegdec::decode(data, 4096, &mut |y, row| { assert_eq!(y * row.len(), pixels.len(), "rows in order"); pixels.extend_from_slice(row); })?;
    Ok((w, h, pixels))
}

// Canonical Huffman codes from a table's counts and symbols: symbol → (code, length).
fn codes(table: &([u8; 16], &[u8])) -> std::collections::HashMap<u8, (u32, u32)> {
    let (mut map, mut code, mut k) = (std::collections::HashMap::new(), 0u32, 0usize);
    for len in 1..=16u32 {
        for _ in 0..table.0[len as usize - 1] { map.insert(table.1[k], (code, len)); code += 1; k += 1; }
        code <<= 1;
    }
    map
}

// A writer of entropy-coded bits: 0xFF stuffed with 0x00, the last byte padded with ones.
struct Writer { out: Vec<u8>, acc: u32, count: u32 }
impl Writer {
    fn put(&mut self, value: u32, length: u32) {
        for i in (0..length).rev() {
            self.acc = self.acc << 1 | (value >> i & 1);
            self.count += 1;
            if self.count == 8 { let b = self.acc as u8; self.out.push(b); if b == 0xFF { self.out.push(0); } (self.acc, self.count) = (0, 0); }
        }
    }
    fn finish(mut self) -> Vec<u8> { while self.count != 0 { self.put(1, 1); } self.out }
}

// A 4:2:2 frame (Y two blocks wide, Cb and Cr one) of flat blocks, with no Huffman tables, as UVC cameras send theirs:
// each 8 × 8 luma block's level and each 16 × 8 area's chroma given, every AC coefficient zero, all quantizers 1.
fn frame_422(w: usize, h: usize, luma: impl Fn(usize, usize) -> u8, chroma: impl Fn(usize, usize) -> (u8, u8)) -> Vec<u8> {
    let (dc_l, ac_l, dc_c, ac_c) = (codes(&jpeg::DC_LUMA), codes(&jpeg::AC_LUMA), codes(&jpeg::DC_CHROMA), codes(&jpeg::AC_CHROMA));
    let mut wr = Writer { out: Vec::new(), acc: 0, count: 0 };
    let mut pred = [0i32; 3];
    let mut block = |wr: &mut Writer, c: usize, sample: u8, dc: &std::collections::HashMap<u8, (u32, u32)>, ac: &std::collections::HashMap<u8, (u32, u32)>| {
        let value = (sample as i32 - 128) * 8;
        let diff = value - pred[c];
        pred[c] = value;
        let size = 32 - diff.unsigned_abs().leading_zeros();
        let (code, len) = dc[&(size as u8)];
        wr.put(code, len);
        wr.put(if diff >= 0 { diff as u32 } else { (diff + (1 << size) - 1) as u32 }, size);
        let (eob, len) = ac[&0];
        wr.put(eob, len);
    };
    for my in 0..h / 8 {
        for mx in 0..w / 16 {
            block(&mut wr, 0, luma(mx * 2, my), &dc_l, &ac_l);
            block(&mut wr, 0, luma(mx * 2 + 1, my), &dc_l, &ac_l);
            let (cb, cr) = chroma(mx, my);
            block(&mut wr, 1, cb, &dc_c, &ac_c);
            block(&mut wr, 2, cr, &dc_c, &ac_c);
        }
    }
    let mut out = vec![0xFF, 0xD8, 0xFF, 0xDB, 0, 67, 0];
    out.extend([1u8; 64]);
    out.extend([0xFF, 0xC0, 0, 17, 8, (h >> 8) as u8, h as u8, (w >> 8) as u8, w as u8, 3, 1, 0x21, 0, 2, 0x11, 0, 3, 0x11, 0]);
    out.extend([0xFF, 0xDA, 0, 12, 3, 1, 0x00, 2, 0x11, 3, 0x11, 0, 63, 0]);
    out.extend(wr.finish());
    out.extend([0xFF, 0xD9]);
    out
}

#[test]
fn a_frame_without_huffman_tables_takes_the_standard_ones() {
    let data = encoded(96, 64, 80);
    let bare = without_tables(&data);
    assert!(bare.len() < data.len() && !bare.windows(2).any(|w| w == [0xFF, 0xC4]), "the tables are gone");
    assert_eq!(decoded(&bare).unwrap(), decoded(&data).unwrap(), "the same picture as with the tables written");
}

#[test]
fn a_4_2_2_frame_without_tables_decodes_to_its_blocks() {
    let (w, h) = (48, 24);
    let luma = |bx: usize, by: usize| (16 + bx * 37 + by * 61) as u8;
    let chroma = |cx: usize, cy: usize| ((64 + cx * 50) as u8, (200 - cy * 40) as u8);
    let (gw, gh, pixels) = decoded(&frame_422(w, h, luma, chroma)).unwrap();
    assert_eq!((gw, gh), (w, h));
    for y in 0..h {
        for x in 0..w {
            let (l, (cb, cr)) = (luma(x / 8, y / 8) as f64, chroma(x / 16, y / 8));
            let (cb, cr) = (cb as f64 - 128.0, cr as f64 - 128.0);
            // JFIF's full-range YCbCr, independent of the decoder's integers.
            let want = [l + 1.402 * cr, l - 0.344_136 * cb - 0.714_136 * cr, l + 1.772 * cb].map(|v| v.round().clamp(0.0, 255.0) as i32);
            let p = pixels[y * w + x];
            let got = [(p >> 16 & 255) as i32, (p >> 8 & 255) as i32, (p & 255) as i32];
            for c in 0..3 { assert!((got[c] - want[c]).abs() <= 1, "({x}, {y}): {got:?} for {want:?}"); }
        }
    }
}

#[test]
fn the_inverse_dct_rounds_as_libjpeg_does() {
    // Against Pillow's (libjpeg's) own decoding of full-resolution pictures: its integer IDCT is the one used here, so
    // only the colour conversion's rounding is left.
    for name in ["444.jpg", "big444.jpg", "halves.jpg"] {
        let Ok(reference) = std::fs::read(format!("tests/data/images/{}.rgb", name)) else { continue };
        let (_, _, pixels) = jpeg(name).unwrap();
        let (e, max) = error(&pixels, |i| (reference[i * 3] as u32) << 16 | (reference[i * 3 + 1] as u32) << 8 | reference[i * 3 + 2] as u32);
        assert!(e < 0.1 && max <= 1, "{}: mean {:.3}, largest {}", name, e, max);
    }
    let (_, _, pixels) = jpeg("grey.jpg").unwrap();
    let reference = file("grey.jpg.rgb");
    assert!(pixels.iter().enumerate().all(|(i, &p)| p & 255 == reference[i * 3] as u32), "greyscale exactly as libjpeg");
}

#[test]
fn a_frame_cut_short_is_refused() {
    for data in [encoded(64, 48, 75), without_tables(&encoded(40, 24, 90)), frame_422(48, 24, |x, y| (x * 20 + y * 30) as u8, |x, _| (100 + x as u8, 150))] {
        let start = scan_start(&data);
        assert!(decoded(&data).is_ok());
        assert!(decoded(&data[..data.len() - 2]).is_ok(), "the end marker alone missing: every block is there");
        for cut in start..data.len() - 2 {
            let got = decoded(&data[..cut]);
            assert!(got.is_err(), "cut at {cut} of {}: decoded", data.len());
        }
        // A frame from a camera that lost a payload: a piece from the middle missing.
        let mut lost = data[..start + (data.len() - start) / 3].to_vec();
        lost.extend_from_slice(&data[start + (data.len() - start) / 2..]);
        let _ = decoded(&lost);
    }
}

#[test]
fn hostile_values_are_refused_without_overflow() {
    // A DC difference of 15 bits: the standard DC table has no such symbol, so a table that has one is sent.
    // Its one code, a single 0 bit, is how the frame's first DC begins (a difference of 0 is coded 00).
    let mut data = frame_422(16, 8, |_, _| 128, |_, _| (128, 128));
    let mut table = vec![0xFF, 0xC4, 0, 20, 0x00, 1];
    table.extend([0u8; 15]);
    table.push(15);
    let sos = data.windows(2).rposition(|w| w == [0xFF, 0xDA]).unwrap();
    data.splice(sos..sos, table);
    assert_eq!(decoded(&data).err(), Some("a DC difference of more than 11 bits"));
    // 16-bit quantizers of 65535 and the largest values: clamped, no overflow.
    let mut big_q = vec![0xFF, 0xD8, 0xFF, 0xDB, 0, 131, 0x10];
    big_q.extend([0xFFu8; 128]);
    let frame = frame_422(16, 8, |_, _| 255, |_, _| (0, 255));
    let after_dqt = 4 + 2 + 65;
    big_q.extend_from_slice(&frame[after_dqt..]);
    let (_, _, pixels) = decoded(&big_q).unwrap();
    assert_eq!(pixels.len(), 16 * 8);
}

/// Seeded fuzzing of the decoder with the frames a camera may send (for ASR's list, 158-DRV-0084): mutated pictures,
/// with and without their tables, never panic, and what decodes keeps its size. A run is evidence of the inputs it
/// made, not a proof (MC-12.2). MIND_FUZZ_SEED and MIND_FUZZ_ITERATIONS override the fixed seed and count.
#[test]
fn mutated_frames_never_panic() {
    let seed: u64 = std::env::var("MIND_FUZZ_SEED").ok().and_then(|s| s.parse().ok()).unwrap_or(158_0084);
    let rounds: usize = std::env::var("MIND_FUZZ_ITERATIONS").ok().and_then(|s| s.parse().ok()).unwrap_or(3000);
    let mut state = seed | 1;
    let mut next = move || { state ^= state << 13; state ^= state >> 7; state ^= state << 17; state };
    let originals = [encoded(48, 32, 80), without_tables(&encoded(32, 16, 50)), frame_422(32, 16, |x, y| (x * 40 + y * 9) as u8, |x, y| ((x * 90) as u8, (y * 70) as u8)),
        file("restart.jpg"), file("444.jpg"), file("grey.jpg"), without_tables(&file("plain.jpg"))];
    let (mut decodes, mut refused) = (0, 0);
    for i in 0..rounds {
        let mut bytes = originals[i % originals.len()].clone();
        for _ in 0..(1 + next() % 6) {
            let at = (next() as usize) % bytes.len();
            match next() % 5 { 0 => bytes[at] ^= 1 << (next() % 8), 1 => bytes[at] = next() as u8, 2 => bytes.truncate(at.max(1)), 3 => bytes.insert(at, next() as u8), _ => { bytes.remove(at); if bytes.is_empty() { bytes.push(0xFF); } } }
        }
        let mut rows = 0usize;
        match jpegdec::decode(&bytes, 256, &mut |y, row| { assert_eq!(y, rows, "rows in order"); assert!(row.len() <= 256); rows += 1; }) {
            Ok((w, h)) => { decodes += 1; assert!(w <= 256 && h == rows); }
            Err(_) => refused += 1,
        }
    }
    assert!(decodes > 0 && refused > 0, "the fuzzer reached both outcomes ({decodes} decoded, {refused} refused)");
}

fn bitmap(data: &[u8], limit: usize) -> Result<(usize, usize, Vec<u32>), &'static str> {
    let mut pixels = Vec::new();
    let (w, h) = bmp::decode(data, limit, &mut |y, row| { assert_eq!(y * row.len(), pixels.len(), "rows in order"); pixels.extend_from_slice(row); })?;
    Ok((w, h, pixels))
}

/// Every kind of BMP read (267-APP-0281) gives the pixels Pillow reads from it.
#[test]
fn bmp_pictures_decode_exactly() {
    for name in ["bmp1", "bmp4", "bmp8", "bmp8grey", "bmp24", "bmp24down", "bmp32", "bmp555", "bmp565"] {
        let data = file(&format!("{name}.bmp"));
        let want: Vec<u32> = file(&format!("{name}.bmp.rgb")).chunks(3).map(|p| (p[0] as u32) << 16 | (p[1] as u32) << 8 | p[2] as u32).collect();
        assert_eq!(bmp::size(&data), Some((13, 7)), "{name}");
        assert_eq!(bitmap(&data, 4096).unwrap(), (13, 7, want), "{name}");
        assert_eq!(bitmap(&data, 12).err(), Some("too large a BMP, or an empty one"), "{name}");
        // Cut anywhere it is refused.
        for cut in 0..data.len() { assert!(bitmap(&data[..cut], 4096).is_err(), "{name} cut at {cut}"); }
    }
    // One of run lengths, one of a size of nothing, an OS/2 header.
    let plain = file("bmp8.bmp");
    let with = |at: usize, bytes: &[u8]| { let mut data = plain.clone(); data[at..at + bytes.len()].copy_from_slice(bytes); bitmap(&data, 4096).err() };
    assert_eq!(with(30, &[1]), Some("a compressed BMP"));
    assert_eq!(with(28, &[7]), Some("a BMP of an unknown kind"));
    assert_eq!(with(18, &[0; 4]), Some("too large a BMP, or an empty one"));
    assert_eq!(with(18, &[0xFF; 4]), Some("too large a BMP, or an empty one"));
    assert_eq!(with(14, &[12]), Some("not a BMP that can be read"));
    assert_eq!(with(10, &[0xFF; 4]), Some("a BMP cut short"));
    assert_eq!(with(14, &[0xFF; 4]), None, "a header so long leaves the colours out");
}

/// Damaged BMPs never panic, and what decodes keeps its size (seeded; evidence of the inputs made alone, MC-12.2).
#[test]
fn mutated_bmps_never_panic() {
    let mut state = 267_0281u64;
    let mut next = move || { state ^= state << 13; state ^= state >> 7; state ^= state << 17; state };
    let originals: Vec<Vec<u8>> = ["bmp1", "bmp4", "bmp8", "bmp24", "bmp24down", "bmp32", "bmp565"].iter().map(|name| file(&format!("{name}.bmp"))).collect();
    let (mut decodes, mut refused) = (0, 0);
    for i in 0..20_000 {
        let mut data = originals[i % originals.len()].clone();
        for _ in 0..1 + next() % 4 { let at = next() as usize % if next() % 4 == 0 { data.len() } else { 66 }; data[at] = if next() % 2 == 0 { next() as u8 } else { data[at] ^ 1 << (next() % 8) }; }
        match bitmap(&data, 256) { Ok((w, h, pixels)) => { assert_eq!(pixels.len(), w * h); decodes += 1; } Err(_) => refused += 1 }
    }
    assert!(decodes > 1000 && refused > 1000, "{decodes} decoded, {refused} refused");
}
