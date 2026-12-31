//! WebP pictures (000-APP-0391): what `mind::webp` reads is what libwebp, Pillow's decoder, makes of the same files, dot by dot
//! (tests/data/images, made by the script `make.py` there), and damaged ones are refused.
#![allow(dead_code)]
extern crate alloc;
#[path = "../libmind/src/gif.rs"] mod gif;
#[path = "../libmind/src/moving.rs"] mod moving;
#[path = "../libmind/src/webp.rs"] mod webp;
#[path = "../libmind/src/vp8.rs"] mod vp8;
#[path = "../libmind/src/vp8_tables.rs"] mod vp8_tables;
#[path = "../libmind/src/vp8l.rs"] mod vp8l;

/// What lies under the pictures that move, as in make.py.
const GROUND: u32 = 0x33_6699;
const ALL: [(&str, (usize, usize)); 10] = [("usual.webp", (203, 90)), ("sharp.webp", (40, 24)), ("rough.webp", (160, 96)), ("veiled.webp", (40, 24)), ("thin.webp", (40, 24)), ("exact.webp", (40, 24)), ("smooth.webp", (203, 90)), ("few.webp", (13, 7)), ("two.webp", (13, 7)), ("clear.webp", (40, 24))];

fn file(name: &str) -> Vec<u8> { std::fs::read(format!("tests/data/images/{name}")).unwrap() }

/// Its first picture as it is stored, 0xAARRGGBB.
fn stored(data: &[u8]) -> Result<(usize, usize, Vec<u32>), &'static str> {
    let frame = webp::Pictures::open(data, 4096)?.next()?.ok_or("none")?;
    let mut dots = Vec::new();
    frame.rows(&mut |y, row| { assert_eq!((y * frame.wide, row.len()), (dots.len(), frame.wide), "rows in order"); dots.extend_from_slice(row); })?;
    Ok((frame.wide, frame.high, dots))
}

/// Every byte changed in turn, one of `step`: refused or not, never a panic; what is read has all its rows.
fn hurt(data: &[u8], step: usize, read: &dyn Fn(&[u8])) {
    for at in (0..data.len()).step_by(step) { for value in [0, 1, 0x7F, 0xFF, data[at] ^ 0x10, data[at] ^ 0x80] {
        let mut changed = data.to_vec();
        changed[at] = value;
        read(&changed);
    } }
}

#[test]
fn pictures_are_those_that_libwebp_reads() {
    // Side by side: each is read some thousands of times.
    std::thread::scope(|all| for (name, size) in ALL { all.spawn(move || {
        let data = file(name);
        let want: Vec<u32> = file(&format!("{name}.argb")).chunks(4).map(|dot| u32::from_be_bytes(dot.try_into().unwrap())).collect();
        assert_eq!((webp::size(&data), webp::size(&data[..30])), (Some(size), Some(size)), "{name}");
        let (wide, high, dots) = stored(&data).unwrap();
        assert!((wide, high) == size && dots == want, "{name}: {:?}", dots.iter().zip(&want).position(|(a, b)| a != b));
        // On a ground, what is clear shows it.
        let mut on = Vec::new();
        assert_eq!(webp::decode(&data, GROUND, 4096, &mut |_, row| on.extend_from_slice(row)), Ok(size));
        let mixed = |dot: u32| [16, 8, 0].iter().fold(0, |all, &shift| { let (clear, over, under) = (dot >> 24, dot >> shift & 255, GROUND >> shift & 255); all << 8 | (over * clear + under * (255 - clear)) / 255 });
        assert!(on.iter().zip(&want).all(|(&on, &dot)| on == mixed(dot)), "{name}");
        assert_eq!(webp::decode(&data, 0, 12, &mut |_, _| panic!()), Err("too large a WebP, or an empty one"));
        // One cut short is refused, but for the bytes that nothing is in.
        let whole = (0..=data.len()).find(|&cut| stored(&data[..cut]).is_ok()).unwrap();
        assert!(whole + 4 > data.len(), "{name}: {whole} of {}", data.len());
        for cut in 0..data.len() { assert_eq!(stored(&data[..cut]).is_ok(), cut >= whole, "{name}: {cut}"); }
        hurt(&data, 1 + data.len() / 700, &|data| if let Ok((wide, high, dots)) = stored(data) { assert_eq!(dots.len(), wide * high); });
    }); });
    assert!(stored(b"RIFF\x04\0\0\0WEBP").is_err() && webp::size(b"RIFF\x04\0\0\0WAVEVP8X").is_none());
}

/// A picture of more dots than are held at a time, whose rows are copied from more than a million dots before them.
#[test]
fn a_large_picture_is_read_a_row_at_a_time() {
    let noise = |x: u64, y: u64| { let n = (x * 7919 + y * 104_729 + x * y * 31) % 65_521; n * n % 65_521 & 255 };
    let mut rows = 0;
    let read = webp::decode(&file("far.webp"), 0, 4096, &mut |y, row| {
        assert_eq!((y, row.len()), (rows, 1500));
        rows += 1;
        for (x, &dot) in row.iter().enumerate() {
            let within = y as u64 % 690;
            let red = if within < 3 { 60 + 100 * (noise(x as u64, within) & 1) } else { 200 };
            assert_eq!(dot, (red as u32) << 16 | (x as u32 >> 6) << 8 | 90, "{x} {y}");
        }
    });
    assert_eq!((read, rows), (Ok((1500, 1500)), 1500));
}

/// The pictures of one that moves lie one over another as make.py lays them, in whatever order they are asked for.
#[test]
fn the_pictures_of_a_moving_one_follow_one_another() {
    let data = file("moves.webp");
    let all: Vec<u32> = file("moves.webp.rgb").chunks(3).map(|c| u32::from_be_bytes([0, c[0], c[1], c[2]])).collect();
    let want: Vec<&[u32]> = all.chunks(24 * 16).collect();
    let stage = |data: &[u8]| moving::Stage::new(data, GROUND, 24 * 16);
    assert_eq!((moving::count(&data), moving::count(&file("usual.webp")), moving::pause(&data)), ((5, Some(3)), (1, None), 200));
    let pauses = [200, 50, 100, 700, 33];
    for first in 0..5 { for then in 0..5 {
        let mut stage = stage(&data).unwrap();
        for number in [first, then, then, 4, 0] { assert_eq!((stage.show(&data, number), &stage.dots[..] == want[number]), (Ok(pauses[number]), true), "{number} of {first} and {then}"); }
    } }
    let mut whole = stage(&data).unwrap();
    assert_eq!((whole.show(&data, 5), whole.dots.iter().all(|&dot| dot == GROUND)), (Err("there are fewer pictures in it"), true));
    assert_eq!((whole.show(&data, 3), &whole.dots[..] == want[3], whole.show(&file("exact.webp"), 4)), (Ok(700), true, Err("another picture")));
    assert_eq!(moving::Stage::new(&data, 0, 383).err(), Some("too large a moving picture"));
    // One that does not move has one picture.
    let still = file("exact.webp");
    let mut one = moving::Stage::new(&still, 0, 1 << 20).unwrap();
    assert_eq!([0, 0, 1].map(|number| one.show(&still, number)), [Ok(100), Ok(100), Err("there are fewer pictures in it")]);
    // Cut anywhere it has those that are whole.
    for cut in 0..data.len() {
        let (count, _) = moving::count(&data[..cut]);
        let Ok(mut stage) = stage(&data[..cut]) else { assert_eq!(count, 0); continue };
        for number in 0..=count { if stage.show(&data[..cut], number).is_ok() { assert!(number < count && stage.dots == want[number], "{number} of {cut} bytes"); } else { assert!(number + 1 >= count, "{number} of {count} in {cut} bytes"); } }
    }
    hurt(&data, 1, &|data| {
        let Ok(mut stage) = moving::Stage::new(data, GROUND, 1 << 20) else { return };
        for number in (0..moving::count(data).0.min(9)).rev().chain(0..3) { let _ = stage.show(data, number); }
    });
}

/// Every picture of the files of the list MIND_FILES, as it is stored, to MIND_TO: `N.M.argb`, four bytes a dot; of those that
/// move also what is seen, `N.rgb0`.
#[test]
#[ignore]
fn pictures_are_read() {
    let (list, to) = (std::env::var("MIND_FILES").unwrap(), std::env::var("MIND_TO").unwrap());
    for (number, path) in std::fs::read_to_string(list).unwrap().lines().enumerate() {
        let data = std::fs::read(path).unwrap();
        let start = std::time::Instant::now();
        let mut pictures = match webp::Pictures::open(&data, 16384) { Ok(pictures) => pictures, Err(why) => { println!("{number} REFUSED {why} {path}"); continue; } };
        if let ((of @ 2.., _), Ok(mut stage)) = (moving::count(&data), moving::Stage::new(&data, GROUND, 1 << 26)) {
            let mut out = Vec::new();
            for number in 0..of { if stage.show(&data, number).is_err() { break; } out.extend(stage.dots.iter().flat_map(|dot| dot.to_be_bytes())); }
            std::fs::write(format!("{to}/{number}.rgb0"), out).unwrap();
        }
        let mut count = 0;
        loop {
            match pictures.next() {
                Ok(Some(frame)) => {
                    let mut dots = Vec::new();
                    let told = frame.rows(&mut |y, row| { assert_eq!(y * frame.wide, dots.len()); dots.extend_from_slice(row); });
                    println!("{number} {count} {}x{} AT {},{} OVER={} CLEARS={} PAUSE={} {told:?} {} ms {path}", frame.wide, frame.high, frame.left, frame.top, frame.over, frame.clears, frame.pause(), start.elapsed().as_millis());
                    std::fs::write(format!("{to}/{number}.{count}.argb"), dots.iter().flat_map(|dot| dot.to_be_bytes()).collect::<Vec<u8>>()).unwrap();
                    count += 1;
                }
                Ok(None) => break,
                Err(why) => { println!("{number} {count} WRONG {why} {path}"); break; }
            }
        }
    }
}
