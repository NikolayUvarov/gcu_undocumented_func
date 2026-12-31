//! Host tests of `gallery` (267-APP-0281): the order and the grid of the pictures, the thumbnails kept, how a picture lies
//! and which part of it is shown, what EXIF says, the names and the trash, the clock of a video (267-APP-0283), and when the
//! pictures of a GIF follow one another (267-APP-0389).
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
#[path = "../libmind/src/jpeg.rs"]
mod jpeg;
#[path = "../libmind/src/jpegdec.rs"]
mod jpegdec;
#[path = "../libmind/src/movie.rs"]
mod movie;
#[path = "../libmind/src/picture.rs"]
mod picture;
#[path = "../libmind/src/png.rs"]
mod png;

#[path = "../gallery/src/album.rs"]
mod album;
#[path = "../gallery/src/cache.rs"]
mod cache;
#[path = "../gallery/src/clock.rs"]
mod clock;
#[path = "../libmind/src/exif.rs"]
mod exif;
#[path = "../gallery/src/look.rs"]
mod look;
#[path = "../gallery/src/marks.rs"]
mod marks;
#[path = "../gallery/src/moves.rs"]
mod moves;
#[path = "../gallery/src/names.rs"]
mod names;
#[path = "../rec/src/shelf.rs"]
mod shelf;
#[path = "../gallery/src/turns.rs"]
mod turns;
#[path = "../gallery/src/wire.rs"]
mod wire;

use album::{groups, File, Layout, Wish, Order, GAP, HEAD, TILES};
use look::{paint, Look};
use moves::Moves;
use picture::{shrunk, Picture};
use exif::Turn;
use wire::Ask;

fn data(name: &str) -> Vec<u8> { std::fs::read(format!("tests/data/images/{name}")).unwrap() }
fn stamp(year: u32, month: u32, day: u32, hour: u32) -> u32 { ((year - 1980) << 9 | month << 5 | day) << 16 | hour << 11 }
fn listed(path: &str, modified: u32) -> File { File { path: path.into(), size: 1, modified } }

#[test]
fn names_tell_pictures_and_videos() {
    for (name, parts) in [("a.jpg", Some(("a", ".jpg"))), ("IMG_1.JPG", Some(("IMG_1", ".JPG"))), ("вид.из окна.png", Some(("вид.из окна", ".png"))), ("x.Jpeg", Some(("x", ".Jpeg"))), ("s.bmp", Some(("s", ".bmp"))), ("v.1.AVI", Some(("v.1", ".AVI"))),
        ("few.GIF", Some(("few", ".GIF"))), (".jpg", None), ("a.webp", Some(("a", ".webp"))), ("a.tiff", None), ("jpg", None), ("", None), ("a.jpg.txt", None)] { assert_eq!(names::split(name), parts, "{name}"); }
    for (path, is) in [("data/videos/a.avi", true), ("A.Avi", true), ("a.avi.jpg", false), ("data.avi/a", false), ("avi", false), ("", false)] { assert_eq!(names::is_video(path), is, "{path}"); }
    for (path, dir, name) in [("data/photos/a.jpg", "data/photos", "a.jpg"), ("ram:a.jpg", "ram:", "a.jpg"), ("ram:b/a.jpg", "ram:b", "a.jpg"), ("a.jpg", "", "a.jpg")] {
        assert_eq!(names::part(path), (dir, name));
        assert_eq!(names::join(dir, name), path);
    }
}

#[test]
fn pictures_are_ordered_and_grouped() {
    let mut files = vec![listed("p/b/2.jpg", stamp(2026, 12, 23, 10)), listed("p/a/1.jpg", stamp(2026, 12, 24, 9)), listed("p/a/3.jpg", stamp(2026, 12, 23, 11)), listed("p/a/0.jpg", 0), listed("p/b/4.jpg", stamp(2026, 12, 24, 9))];
    let sorted = |files: &mut Vec<File>, order: Order| { files.sort_by(|a, b| order.compare(a, b)); files.iter().map(|file| names::part(&file.path).1[..1].to_string()).collect::<String>() };
    assert_eq!(sorted(&mut files, Order::Date), "14320");
    assert_eq!(groups(&files, Order::Date), [2, 2, 1]);
    assert_eq!([0, 2, 4].map(|at: usize| Order::Date.heading(&files[at])), ["24 December 2026", "23 December 2026", "no date"]);
    assert_eq!(sorted(&mut files, Order::Folder), "13042");
    assert_eq!(groups(&files, Order::Folder), [3, 2]);
    assert_eq!(Order::Folder.heading(&files[4]), "p/b");
    assert_eq!(groups(&[], Order::Date), []);
}

#[test]
fn the_grid_finds_its_tiles() {
    // Three across at each size: 5 under one heading, 1 under the next, 4 under the last. Smaller tiles take the room left over.
    for (size, tile) in [(0, (168, 128)), (1, (130, 99)), (2, (90, 69))] { grid_of_three(size, tile); }
    // One column where not even one fits, and no pictures at all.
    assert_eq!(Layout::new(50, &[2], 0).rows.len(), 3);
    let none = Layout::new(500, &[], 0);
    assert_eq!((none.height, none.step(0, 1), none.at(9, 9), none.reveal(0, 7, 100), none.shown(0, 100).len()), (0, 0, None, 0, 0));
}

fn grid_of_three(size: usize, tile: (usize, usize)) {
    let width = 3 * (TILES[size] + GAP) + GAP + 7;
    let grid = Layout::new(width, &[5, 1, 4], size);
    assert_eq!(grid.tile, tile);
    let tall = tile.1 + GAP;
    assert_eq!(grid.rows.iter().map(|row| (row.first, row.count)).collect::<Vec<_>>(), [(0, 0), (0, 3), (3, 2), (5, 0), (5, 1), (6, 0), (6, 3), (9, 1)]);
    assert_eq!(grid.height, 3 * HEAD + 5 * tall);
    // Each tile is found by its corners and nothing beside it.
    for index in 0..10 {
        let (x, y) = grid.place(index).unwrap();
        for (dx, dy) in [(0, 0), (tile.0 - 1, 0), (0, tile.1 - 1), (tile.0 - 1, tile.1 - 1)] { assert_eq!(grid.at(x + dx, y + dy), Some(index)); }
        assert_ne!(grid.at(x + tile.0, y), Some(index));
        assert_eq!((grid.at(x, y + tile.1), grid.at(x.saturating_sub(grid.left + 1), y).filter(|&at| at == index)), (None, None));
        assert!(x + tile.0 <= width);
    }
    assert_eq!((grid.place(10), grid.at(0, 0), grid.at(grid.left, 5), grid.at(grid.left, grid.height + 5)), (None, None, None, None));
    // Up and down keep the column, or take the row's last.
    assert_eq!([(2, 1), (4, 1), (4, 2), (2, 3), (9, -1), (8, -2), (0, -1), (8, 1), (9, 1), (0, 100), (9, -100)].map(|(from, by)| grid.step(from, by)), [4, 5, 7, 8, 6, 4, 0, 9, 9, 9, 0]);
    // A page shows the rows in it; a picture is brought into it whole, its group's heading with the first row.
    assert_eq!(grid.shown(0, HEAD + 1).len(), 2);
    assert_eq!(grid.shown(HEAD, 1), &grid.rows[1..2]);
    let page = 200;
    assert_eq!(grid.reveal(0, 500, page), 0);
    for index in 0..10 { for top in (0..grid.height).step_by(37) { let (top, y) = (grid.reveal(index, top, page), grid.place(index).unwrap().1); assert!(y >= top && y + tile.1 <= top + page, "{index}: {y} from {top}"); assert_eq!(grid.reveal(index, top, page), top); } }
}

#[test]
fn tiles_go_side_by_side_on_a_narrow_screen() {
    let (free, asked) = (Wish::default(), |tiles| Wish { tiles: Some(tiles), ..Wish::default() });
    // A phone's 720 dots at 200 %: three across, and nothing left over beside them; two when the middle size is asked for, one at the largest.
    let across = |width: usize, wish: Wish| { let grid = Layout::new(width, &[100], wish.size(width)); (grid.rows[1].count, grid.tile, grid.left) };
    assert_eq!((across(344, free), across(344, asked(1)), across(344, asked(0))), ((3, (104, 80), 8), (2, (160, 122), 8), (1, (168, 128), 88)));
    // Windows of an ordinary width have the largest, as many as fit, in the middle.
    assert_eq!((across(960, free), across(1280, free), across(540, free)), ((5, (168, 128), 44), (7, (168, 128), 28), (3, (168, 128), 10)));
    assert_eq!((across(1280, asked(1)), across(1280, asked(2))), ((9, (133, 101), 9), (13, (89, 68), 13)));
    // Nothing is wider than the grid but a tile that is wider alone, none is below its size or above the largest, and a thumbnail fits in it.
    for width in 60..2000 { for size in 0..TILES.len() {
        let grid = Layout::new(width, &[100], size);
        let count = grid.rows[1].count;
        assert!((TILES[size]..=TILES[0]).contains(&grid.tile.0) && (count == 1 || 2 * GAP + count * (grid.tile.0 + GAP) - GAP <= width), "{width}: {:?}", grid.tile);
        let most = grid.fitted((160, 120));
        assert!(most.0 <= 160 && most.0 + 8 <= grid.tile.0 && most.1 + 8 <= grid.tile.1 && most.0 + 10 >= grid.tile.0, "{width}: {most:?} in {:?}", grid.tile);
    } }
    assert_eq!((Layout::new(1280, &[1], 0).fitted((160, 90)), Layout::new(1280, &[1], 0).fitted((20, 10)), Layout::new(344, &[1], 2).fitted((160, 40))), ((160, 90), (20, 10), (96, 24)));
}

#[test]
fn the_grid_is_as_it_was_left() {
    for order in [Order::Date, Order::Folder] { for tiles in [None, Some(0), Some(1), Some(2)] { let wish = Wish { order, tiles }; assert_eq!(Wish::read(wish.write().as_bytes()), wish); } }
    // Of a file that is not ours, or damaged, what says something is taken.
    for data in [&b""[..], b"order folder\n", b"MIND GALLERY GRID 2\norder folder\n", b"MIND GALLERY GRID 1\norder up\ntiles 3\ntiles\n\n", b"\xFF"] { assert_eq!(Wish::read(data), Wish::default()); }
    assert_eq!(Wish::read(b"MIND GALLERY GRID 1\nnew thing\ntiles 2"), Wish { order: Order::Date, tiles: Some(2) });
}

#[test]
fn thumbnails_are_kept_and_made_again_after_a_change() {
    let source = cache::Source { path: "data/photos/Вид 1.jpg", size: 1234, modified: stamp(2026, 12, 24, 9) };
    let shown = cache::Shown { size: (4000, 3000), ms: 61_500 };
    let kept = cache::write(source, shown, b"JPEG");
    assert_eq!(cache::read(&kept, source), Some((shown, &b"JPEG"[..])));
    // Of a file written again, of another size, of another file under the same name: made anew.
    for other in [cache::Source { size: 1235, ..source }, cache::Source { modified: source.modified + 1, ..source }, cache::Source { path: "data/photos/Вид 2.jpg", ..source }] { assert_eq!(cache::read(&kept, other), None); }
    for cut in 0..kept.len() - 4 { assert_eq!(cache::read(&kept[..cut], source), None, "{cut}"); }
    let mut damaged = kept.clone();
    damaged[0] ^= 1;
    assert_eq!(cache::read(&damaged, source), None);
    assert_eq!((cache::name(""), cache::name("a")), ("cbf29ce484222325.thumb".into(), "af63dc4c8601ec8c.thumb".into()), "FNV-1a's own values");
    assert!(cache::ours(&cache::name("a")) && !cache::ours("a.json"));
    // Past the most files or bytes the oldest go, the oldest first.
    let files = |n: u32, size: u32| (0..n).map(|i| (format!("{i}"), size, i * 7 % n)).collect::<Vec<_>>();
    assert!(cache::over(files(cache::MOST as u32, 100)).is_empty());
    assert_eq!(cache::over(files(cache::MOST as u32 + 2, 100)).len(), 2);
    let over = cache::over(files(10, (cache::BYTES / 4) as u32));
    assert_eq!(over.len(), 6);
    assert_eq!(over.iter().map(|name| name.parse::<u32>().unwrap() * 7 % 10).collect::<Vec<_>>(), [0, 1, 2, 3, 4, 5]);
}

// What `turn` shows of a picture 5 by 3 whose pixels are numbered.
fn turned(turn: Turn) -> Vec<u32> {
    let dots: Vec<u32> = (0..15).collect();
    let size = turn.size((5, 3));
    let mut out = vec![99; size.0 * size.1];
    paint(&dots, (5, 3), turn, size, (0, 0), &mut out, size.0, size);
    out
}

#[test]
fn pictures_lie_as_exif_says() {
    // What Pillow's ImageOps.exif_transpose makes of the same picture.
    let want: [[u32; 15]; 8] = [
        [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14], [4, 3, 2, 1, 0, 9, 8, 7, 6, 5, 14, 13, 12, 11, 10], [14, 13, 12, 11, 10, 9, 8, 7, 6, 5, 4, 3, 2, 1, 0], [10, 11, 12, 13, 14, 5, 6, 7, 8, 9, 0, 1, 2, 3, 4],
        [0, 5, 10, 1, 6, 11, 2, 7, 12, 3, 8, 13, 4, 9, 14], [10, 5, 0, 11, 6, 1, 12, 7, 2, 13, 8, 3, 14, 9, 4], [14, 9, 4, 13, 8, 3, 12, 7, 2, 11, 6, 1, 10, 5, 0], [4, 9, 14, 3, 8, 13, 2, 7, 12, 1, 6, 11, 0, 5, 10]];
    for (i, want) in want.iter().enumerate() { assert_eq!(turned(Turn::of(i as u32 + 1)), want, "orientation {}", i + 1); }
    assert_eq!([0, 9, 77].map(Turn::of), [Turn::default(); 3]);
    // Turned on from upright: 6, 3, 8 and upright again.
    let mut turn = Turn::of(1);
    for next in [6, 3, 8, 1] { turn = turn.on(1); assert_eq!(turn, Turn::of(next)); }
    // Turned on, a mirrored picture turns the way it is seen: a quarter more of what was shown.
    for from in 1..=8 {
        let (was, size) = (turned(Turn::of(from)), Turn::of(from).size((5, 3)));
        let again: Vec<u32> = (0..size.0).flat_map(|x| (0..size.1).rev().map(move |y| (x, y))).map(|(x, y)| was[y * size.0 + x]).collect();
        assert_eq!(turned(Turn::of(from).on(1)), again, "{from}");
    }
}

// An EXIF segment of one directory and one in it, of numbers of either order of bytes.
fn segment(big: bool, orientation: u16, texts: &[(u16, &str)], taken: &str) -> Vec<u8> {
    let (two, four) = (|v: u16| if big { v.to_be_bytes() } else { v.to_le_bytes() }, |v: u32| if big { v.to_be_bytes() } else { v.to_le_bytes() });
    let mut tiff: Vec<u8> = if big { b"MM\0\x2A".to_vec() } else { b"II\x2A\0".to_vec() };
    tiff.extend(four(8));
    let entries = texts.len() + 2;
    let mut after = 8 + 2 + entries * 12 + 4;
    let mut tail = Vec::new();
    tiff.extend(two(entries as u16));
    let mut text = |tiff: &mut Vec<u8>, tail: &mut Vec<u8>, tag: u16, text: &str| {
        tiff.extend([two(tag), two(2)].concat());
        tiff.extend(four(text.len() as u32 + 1));
        if text.len() < 4 { let mut short = text.as_bytes().to_vec(); short.resize(4, 0); tiff.extend(short); } else { tiff.extend(four(after as u32)); tail.extend(text.bytes().chain([0])); after += text.len() + 1; }
    };
    for (tag, value) in texts { text(&mut tiff, &mut tail, *tag, value); }
    tiff.extend([two(0x112), two(3)].concat());
    tiff.extend(four(1));
    tiff.extend([two(orientation), two(0)].concat());
    let _ = &text;
    let inner = 8 + 2 + entries * 12 + 4 + tail.len();
    tiff.extend([two(0x8769), two(4)].concat());
    tiff.extend(four(1));
    tiff.extend(four(inner as u32));
    tiff.extend(four(0));
    tiff.extend(&tail);
    tiff.extend(two(1));
    tiff.extend([two(0x9003), two(2)].concat());
    tiff.extend(four(taken.len() as u32 + 1));
    tiff.extend(four(inner as u32 + 18));
    tiff.extend(four(0));
    tiff.extend(taken.bytes().chain([0]));
    let mut out = vec![0xFF, 0xD8, 0xFF, 0xE0, 0, 4, 1, 1, 0xFF, 0xE1];
    out.extend((tiff.len() as u16 + 8).to_be_bytes());
    out.extend(b"Exif\0\0");
    out.extend(tiff);
    out
}

#[test]
fn exif_says_how_and_when_a_picture_was_taken() {
    // One Pillow wrote.
    let read = exif::read(&data("exif.jpg"));
    assert_eq!(read, exif::Exif { turn: Turn::of(6), taken: Some(((2026, 11, 30), (9, 8, 7))), camera: "MIND Phone 1".into() });
    assert_eq!(exif::read(&data("plain.jpg")), exif::Exif::default());
    assert_eq!(exif::read(&data("rgb.png")), exif::Exif::default());
    // A WebP has it in a chunk after the picture (000-APP-0391), and says nothing if that is cut.
    let webp = data("exif.webp");
    assert_eq!((exif::read(&webp), webp.windows(4).position(|four| four == b"EXIF").unwrap() > 100), (read, true));
    for cut in 0..webp.len() - 1 { assert_eq!(exif::read(&webp[..cut]), exif::Exif::default(), "{cut}"); }
    for at in 0..webp.len() { for value in [0, 1, 0x7F, 0xFF] { let mut other = webp.clone(); other[at] = value; exif::read(&other); } }
    assert_eq!(exif::read(&data("exact.webp")), exif::Exif::default());
    for big in [false, true] {
        let whole = segment(big, 3, &[(0x10F, "Canon"), (0x110, "EOS 80D")], "2025:01:02 03:04:05");
        assert_eq!(exif::read(&whole), exif::Exif { turn: Turn::of(3), taken: Some(((2025, 1, 2), (3, 4, 5))), camera: "Canon EOS 80D".into() }, "{big}");
        assert_eq!(exif::read(&segment(big, 1, &[(0x10F, "LG")], "0000:00:00 00:00:00")), exif::Exif { camera: "LG".into(), ..Default::default() });
        // Damaged, it says less, and nothing breaks.
        for cut in 0..whole.len() { assert_eq!(exif::read(&whole[..cut]), exif::Exif::default()); }
        for at in 12..whole.len() { for value in [0, 1, 0x7F, 0x80, 0xFF] { let mut other = whole.clone(); other[at] = value; exif::read(&other); } }
    }
}

#[test]
fn a_picture_is_fitted_and_never_enlarged() {
    let look = |size, area| Look::new(size, area);
    assert_eq!((look((4000, 3000), (800, 800)).total(), look((4000, 3000), (800, 800)).part()), ((800, 600), (0, 100, 800, 600)));
    assert_eq!((look((100, 50), (800, 601)).total(), look((100, 50), (800, 601)).part()), ((100, 50), (350, 275, 100, 50)));
    assert_eq!((look((4000, 3000), (800, 600)).percent(), look((10, 10), (800, 600)).percent()), (20, 100));
    // What is decoded to fit has the very size shown, however it lies.
    for size in [(4000, 3001), (3999, 3001), (17, 4001), (5000, 7), (640, 480)] {
        for turn in [Turn::of(1), Turn::of(6)] { for area in [(800, 600), (799, 601), (123, 987)] {
            let look = look(turn.size(size), area);
            assert_eq!(turn.size(shrunk(size, turn.size(look.area()))), look.total());
        } }
    }
}

#[test]
fn a_video_fills_the_area() {
    let look = |size, area| Look::new(size, area).filling();
    assert_eq!((look((64, 48), (1280, 700)).total(), look((64, 48), (1280, 700)).part()), ((933, 700), (173, 0, 933, 700)));
    assert_eq!((look((640, 480), (320, 600)).total(), look((640, 480), (320, 600)).percent()), ((320, 240), 50));
    assert_eq!(look((9000, 1), (300, 200)).total(), (300, 1));
    // At its full size, then larger and smaller, it is as any picture; fitted again, turned or in another area it fills.
    let mut film = look((64, 48), (1280, 700));
    film.set(Some(100), None);
    assert_eq!(film.total(), (64, 48));
    film.set(None, None);
    film.turned((48, 64));
    assert_eq!(film.total(), (525, 700));
    film.resize((480, 700));
    assert_eq!((film.total(), film.part()), ((480, 640), (0, 30, 480, 640)));
    // It fills at 1000 %, more than there is a step for; from a step below, smaller is the next one, not that.
    film.larger(None);
    assert_eq!((film.fitted(), film.percent()), (true, 1000));
    film.set(Some(100), None);
    film.smaller(None);
    assert_eq!((film.fitted(), film.percent()), (false, 50));
    let mut film = look((640, 480), (320, 600));
    film.larger(None);
    film.smaller(None);
    assert_eq!((film.fitted(), film.percent()), (true, 50));
}

#[test]
fn the_clock_goes_with_the_sound() {
    use clock::Clock;
    let second = 1_000_000_000;
    let mut clock = Clock::new();
    clock.stand(2_000_000);
    assert_eq!((clock.place(5 * second), clock.goes()), (2_000_000, false));
    clock.go(5 * second);
    assert_eq!((clock.place(5 * second), clock.place(6 * second + 500_000_000), clock.goes()), (2_000_000, 3_500_000, true));
    // Within the buffer the device is in, the machine's clock says where; before and after it, the device does.
    let mut kept = clock;
    kept.keep(6 * second, 2_990_000, 21_333);
    assert_eq!(kept, clock);
    kept.keep(6 * second, 2_900_000, 21_333);
    assert_eq!((kept.place(6 * second), kept.place(7 * second)), (2_921_333, 3_921_333));
    kept.keep(7 * second, 4_100_000, 21_333);
    assert_eq!(kept.place(7 * second), 4_100_000);
    kept.stop(8 * second);
    kept.keep(9 * second, 0, 21_333);
    assert_eq!((kept.goes(), kept.place(99 * second)), (false, 5_100_000));
    // A machine's clock a part in a thousand off the device's stays within a buffer of it, and never goes back.
    let (mut clock, mut last) = (Clock::new(), 0);
    clock.go(0);
    for ms in 1..60_000u64 {
        let (now, heard) = (ms * 1_001_000, ms * 1000 / 21_333 * 21_333);
        clock.keep(now, heard, 21_333);
        assert!(clock.place(now) >= last && clock.place(now).abs_diff(ms * 1000) <= 21_334, "{ms}: {}", clock.place(now));
        last = clock.place(now);
    }
}

#[test]
fn a_video_goes_faster_and_slower() {
    use clock::Clock;
    let second = 1_000_000_000;
    let mut clock = Clock::new();
    clock.stand(1_000_000);
    clock.set(150);
    clock.go(3 * second);
    assert_eq!((clock.place(3 * second), clock.place(5 * second), clock.takes(300_000)), (1_000_000, 4_000_000, 200_000));
    // Stopped and set again it goes on from its place; where it stands does not change its speed.
    clock.stop(5 * second);
    clock.set(50);
    clock.go(6 * second);
    assert_eq!((clock.place(8 * second), clock.takes(300_000)), (5_000_000, 600_000));
    clock.stand(0);
    assert_eq!((clock.speed(), clock.goes(), clock.place(99 * second)), (50, false, 0));
    // In step with a device that tells a buffer at a time, at every speed.
    for speed in [50, 75, 125, 150, 200u32] {
        let (mut clock, mut last) = (Clock::new(), 0);
        clock.set(speed);
        clock.go(0);
        let of = |device: u64| device * speed as u64 / 100;
        for ms in 1..60_000u64 {
            let (now, heard) = (ms * 999_000, of(ms * 1000 / 21_333 * 21_333));
            clock.keep(now, heard, of(21_333));
            assert!(clock.place(now) >= last && clock.place(now).abs_diff(of(ms * 1000)) <= of(21_333) + 2, "{speed} {ms}: {}", clock.place(now));
            last = clock.place(now);
        }
    }
}

#[test]
fn zooming_keeps_what_is_under_the_pointer() {
    let mut look = Look::new((4000, 3000), (800, 600));
    assert!(!look.moves() && look.fitted());
    // The middle first.
    look.set(Some(100), None);
    assert_eq!((look.total(), look.from(), look.part()), ((4000, 3000), (1600, 1200), (0, 0, 800, 600)));
    look.shift(-37, 11);
    assert_eq!(look.from(), (1563, 1211));
    look.shift(-100_000, 100_000);
    assert_eq!(look.from(), (0, 2400));
    look.shift(5, -5);
    assert_eq!(look.from(), (5, 2395));
    // About a pixel: what is there stays there, within a pixel of the fitted picture, up and down again.
    let mut look = Look::new((4000, 3000), (800, 600));
    for at in [(100, 500), (790, 10), (400, 300)] {
        let under = |look: &Look| { let (from, total) = (look.from(), look.total()); (((from.0 + at.0) * 2 + 1) as f64 / 2.0 / total.0 as f64, ((from.1 + at.1) * 2 + 1) as f64 / 2.0 / total.1 as f64) };
        look.set(None, None);
        let was = under(&look);
        for _ in 0..4 {
            look.larger(Some(at));
            let now = under(&look);
            assert!((now.0 - was.0).abs() * 800.0 <= 1.0 && (now.1 - was.1).abs() * 600.0 <= 1.0, "{at:?} {}: {was:?} {now:?}", look.percent());
        }
        assert_eq!(look.percent(), 200);
        for percent in [100, 50, 25] { look.smaller(Some(at)); assert_eq!(look.percent(), percent); }
        look.smaller(Some(at));
        assert!(look.fitted() && look.percent() == 20);
        look.smaller(Some(at));
        assert!(look.fitted());
    }
    // The steps end; a small picture is fitted at its full size, and larger from there.
    let mut small = Look::new((10, 10), (800, 600));
    small.larger(None);
    assert_eq!((small.percent(), small.part()), (200, (390, 290, 20, 20)));
    for _ in 0..9 { small.larger(None); }
    assert_eq!(small.percent(), 800);
    small.resize((40, 40));
    assert_eq!((small.moves(), small.part()), (true, (0, 0, 40, 40)));
    small.turned((10, 10));
    assert_eq!(small.percent(), 800);
}

#[test]
fn what_is_painted_is_the_part_shown() {
    let (w, h) = (37, 23);
    let dots: Vec<u32> = (0..w * h).map(|i| (i % w * 6) as u32 * 0x10000 + (i / w * 10) as u32 * 0x100 + 7).collect();
    // At its full size the very pixels, wherever it is seen from; twice as large each twice.
    for (total, from, size) in [((37, 23), (0, 0), (37, 23)), ((37, 23), (5, 9), (20, 14)), ((74, 46), (11, 3), (50, 40))] {
        let mut out = vec![0; 60 * 50];
        paint(&dots, (w, h), Turn::default(), total, from, &mut out, 60, size);
        let part = total.0 / w;
        for y in 0..50 { for x in 0..60 {
            let want = if x < size.0 && y < size.1 { dots[(from.1 + y) / part * w + (from.0 + x) / part] } else { 0 };
            assert_eq!(out[y * 60 + x], want, "{total:?} {x},{y}");
        } }
    }
    // Shrunk, a pixel is the mean of those that fall in it, as the decoder's own shrinking is when there are four or fewer.
    let png = data("big.png");
    let whole = Picture::decode(&png, 0, (4096, 4096), &mut || {}).unwrap();
    for most in [(80, 48), (53, 32), (40, 24)] {
        let small = Picture::decode(&png, 0, most, &mut || {}).unwrap();
        let size = (small.width, small.height);
        let mut out = vec![0; size.0 * size.1];
        paint(&whole.dots, (whole.width, whole.height), Turn::default(), size, (0, 0), &mut out, size.0, size);
        assert_eq!(out, small.dots, "{size:?}");
    }
}

#[test]
fn a_thumbnail_is_the_picture_shrunk_and_upright() {
    // The camera's picture lies on its side: its left lower corner is shown at the upper left.
    let data = data("exif.jpg");
    let turn = exif::read(&data).turn;
    let picture = Picture::decode(&data, 0, turn.size(cache::SIZE), &mut || {}).unwrap();
    let (held, size) = ((picture.width, picture.height), turn.size((picture.width, picture.height)));
    assert_eq!((held, size), ((40, 24), (24, 40)));
    let mut dots = vec![0; size.0 * size.1];
    paint(&picture.dots, held, turn, size, (0, 0), &mut dots, size.0, size);
    assert_eq!((dots[0], dots[size.0 - 1], dots[size.0 * size.1 - 1]), (picture.dots[23 * 40], picture.dots[0], picture.dots[39]));
    // Kept as a JPEG and read back it is nearly the same.
    let mut jpeg = Vec::new();
    jpeg::Encoder::new(85).encode(&dots, size.0, size.1, size.0, &mut jpeg);
    let kept = cache::write(cache::Source { path: "a.jpg", size: 9, modified: 9 }, cache::Shown { size: (24, 40), ms: 0 }, &jpeg);
    let (_, jpeg) = cache::read(&kept, cache::Source { path: "a.jpg", size: 9, modified: 9 }).unwrap();
    let back = Picture::decode(jpeg, 0, cache::SIZE, &mut || {}).unwrap();
    assert_eq!((back.width, back.height), size);
    let off: u32 = back.dots.iter().zip(&dots).map(|(a, b)| [16, 8, 0].iter().map(|s| (a >> s & 255).abs_diff(b >> s & 255)).sum::<u32>()).sum();
    assert!(off / (dots.len() as u32 * 3) < 8, "{}", off / (dots.len() as u32 * 3));
}

#[test]
fn the_trash_keeps_a_pictures_name() {
    let name = shelf::thrown(Some((2026, 12, 24)), "Вид 1.JPG");
    assert_eq!(name, "2026-12-24 Вид 1.JPG");
    assert_eq!(shelf::whence(&name), Some(((2026, 12, 24), "Вид 1.JPG")));
    // What another program threw away there is not this one's.
    assert_eq!(shelf::whence("2026-12-24 2026-12-13_1423_07.wav"), None);
    assert_eq!(shelf::free("a.JPG", |name| ["a.JPG", "a (2).JPG"].contains(&name)), "a (3).JPG");
    assert_eq!(shelf::title("Лето", ".JPG").unwrap(), "Лето.JPG");
    assert!(shelf::title(" ", ".jpg").is_err() && shelf::title("a/b", ".jpg").is_err());
}

#[test]
fn several_are_marked_and_go_into_folders() {
    let files: Vec<File> = ["data/photos/a.jpg", "data/photos/x/b.png", "data/photos/x/c.gif", "data/videos/x/deep/d.avi", "data/videos/e.avi"].iter().map(|path| listed(path, 0)).collect();
    let mut marks = marks::Marks::default();
    for path in ["data/photos/x/c.gif", "data/photos/a.jpg", "data/videos/e.avi", "data/photos/a.jpg"] { marks.turn(path); }
    assert_eq!((marks.of(&files), marks.count(), marks.size(&files)), (vec!["data/photos/x/c.gif".to_string(), "data/videos/e.avi".into()], 2, 2));
    // Those that are no more lose their marks; all, and then none.
    marks.keep(&files[..3]);
    assert_eq!((marks.count(), marks.has("data/videos/e.avi")), (1, false));
    marks.all(&files);
    assert_eq!(marks.count(), 5);
    marks.all(&files);
    assert_eq!(marks.count(), 0);
    // The chosen one stays, or the next that stays comes, or the one before.
    let after = |chosen, gone: &[usize]| marks::after(&files, chosen, |path| gone.iter().any(|&at| files[at].path == path)).map(|path| files.iter().position(|file| file.path == path).unwrap());
    assert_eq!([after(1, &[0]), after(1, &[1, 2]), after(4, &[4, 3]), after(2, &[0, 1, 2, 3, 4]), after(9, &[])], [Some(1), Some(3), Some(2), None, None]);
    // A folder is one of the place the picture was found in, however deep it is there.
    let dirs: Vec<String> = ["data", "data/photos", "data/videos", "data/photo"].map(String::from).into();
    assert_eq!(files.iter().map(|file| marks::place(&dirs, &file.path)).collect::<Vec<_>>(), ["data/photos", "data/photos", "data/photos", "data/videos", "data/videos"]);
    assert_eq!((marks::place(&[String::new()], "a.jpg"), marks::place(&["ram:".into()], "ram:a.jpg"), marks::place(&["b".into()], "ram:a.jpg")), ("", "ram:", ""));
    assert_eq!((marks::folder("data/photos", " Лето 2026. "), marks::folder("ram:", "x"), marks::folder("data", "  ")), (Ok("data/photos/Лето 2026".into()), Ok("ram:x".into()), Ok("data".into())));
    for typed in ["a/b", "..", ".x", "a:b", "Trash", &"x".repeat(61)] { assert!(marks::folder("data", typed).is_err(), "{typed}"); }
    assert_eq!(marks::folders(&dirs, &files).into_iter().collect::<Vec<_>>(), ["x"]);
}

#[test]
fn turns_given_by_hand_are_kept() {
    use turns::Turns;
    let (a, b, c) = (listed("data/photos/a b.jpg", 7), listed("data/photos/Вид.png", 8), listed("c.avi", 9));
    let mut turns = Turns::default();
    assert_eq!(turns.write(), None);
    for file in [&a, &b, &b, &c, &c, &c, &c] { turns.turn(file); }
    assert_eq!([&a, &b, &c].map(|file| turns.of(file)), [1, 2, 0]);
    let kept = turns.write().unwrap();
    assert_eq!((String::from_utf8_lossy(&kept), turns.write()), ("MIND GALLERY TURNS 1\n1 1 7 data/photos/a b.jpg\n2 1 8 data/photos/Вид.png\n".into(), None));
    // Read again it is the same; a file written anew is as it says itself.
    let mut turns = Turns::read(&kept);
    assert_eq!((turns.of(&a), turns.of(&b), turns.of(&File { modified: 9, ..a.clone() }), turns.of(&File { size: 2, ..a.clone() }), turns.write()), (1, 2, 0, 0, None));
    // The turn goes where the file goes, over one that was there, and away with it.
    turns.moved(&a.path, Some(&b.path));
    assert_eq!((turns.of(&a), turns.of(&b), turns.of(&File { path: b.path.clone(), ..a.clone() })), (0, 0, 1));
    turns.moved("data/none.png", None);
    turns.moved(&b.path, None);
    assert_eq!(turns.write().unwrap(), b"MIND GALLERY TURNS 1\n");
    // Lines that say nothing are passed over, and another kind of file is none.
    let damaged = "MIND GALLERY TURNS 1\n4 1 7 a\n0 1 7 a\nx\n1 1 7\n1 1 7 \n\n3 1 7 a\n1 -1 7 b\n2 1 99999999999 b";
    assert_eq!((Turns::read(damaged.as_bytes()).of(&listed("a", 7)), Turns::read(damaged.as_bytes()).of(&listed("b", 7))), (3, 0));
    for data in [&b"1 1 7 a\n"[..], b"MIND GALLERY TURNS 11 7 a", b"\xFF", b""] { assert_eq!(Turns::read(data).of(&listed("a", 7)), 0); }
    // Past the most, or too many bytes, the first ones go.
    for (count, name) in [(turns::MOST + 5, "x".to_string()), (3000, "x".repeat(250))] {
        let files: Vec<File> = (0..count).map(|n| listed(&format!("{name}{n}"), 7)).collect();
        let mut turns = Turns::default();
        for file in &files { turns.turn(file); }
        let data = turns.write().unwrap();
        let again = Turns::read(&data);
        let there = files.iter().filter(|file| again.of(file) == 1).count();
        assert!(data.len() <= turns::LARGEST && files[count - there..].iter().all(|file| again.of(file) == 1), "{count}");
        assert!(there == turns::MOST || data.len() + 300 > turns::LARGEST, "{there}");
    }
}

// What a worker answers about `data`, in memory that begins where a dot may.
fn answered(ask: Ask, data: &[u8]) -> Vec<u32> { answered_on(&mut None, ask, data) }
fn answered_on(stage: &mut Option<moving::Stage>, ask: Ask, data: &[u8]) -> Vec<u32> {
    let answer = wire::answer(Ask::of_word(ask.word()), data, 0x123456, stage, |length| movie::Movie::open(length, &mut |at, buffer| {
        let there = data.get(at..).unwrap_or(&[]);
        let got = there.len().min(buffer.len());
        buffer[..got].copy_from_slice(&there[..got]);
        got
    }));
    let mut out = vec![0u32; answer.length().div_ceil(4)];
    answer.put(&mut bytes_mut(&mut out)[..answer.length()]);
    out
}
fn bytes(words: &[u32]) -> &[u8] { unsafe { core::slice::from_raw_parts(words.as_ptr().cast(), words.len() * 4) } }
fn bytes_mut(words: &mut [u32]) -> &mut [u8] { unsafe { core::slice::from_raw_parts_mut(words.as_mut_ptr().cast(), words.len() * 4) } }

#[test]
fn a_worker_answers_what_the_decoder_reads() {
    for ask in [Ask::Picture { most: (1, 65_535), upright: true }, Ask::Picture { most: (4898, 4899), upright: false }, Ask::Moving { most: (0, 65_535), at: 0 }, Ask::Moving { most: (65_535, 1), at: 0xFF_FFFF }, Ask::Index { length: 0 }, Ask::Index { length: u32::MAX as usize }] { assert_eq!(Ask::of_word(ask.word()), ask); }
    let (mut read, mut refused) = (0, 0);
    for entry in std::fs::read_dir("tests/data/images").unwrap() {
        let name = entry.unwrap().file_name().into_string().unwrap();
        let file = data(&name);
        for most in [(1, 1), (30, 17), (160, 120), (1280, 700), (16_384, 16_384)] {
            let answer = answered(Ask::Picture { most, upright: false }, &file);
            match (wire::picture(bytes(&answer)), Picture::decode(&file, 0x123456, most, &mut || {})) {
                (Ok(seen), Ok(picture)) => {
                    assert_eq!((seen.kind, seen.stored, seen.coarse, seen.width, seen.height), (picture.kind, picture.stored, picture.coarse, picture.width, picture.height), "{name}");
                    assert!(wire::dots(bytes(&answer), &seen) == picture.dots, "{name} in {most:?}");
                    assert_eq!(seen.exif, exif::read(&file), "{name}");
                    read += 1;
                }
                (Err(told), Err(why)) => { assert_eq!(told, why, "{name}"); refused += 1; }
                (told, why) => panic!("{name}: {told:?} and not {:?}", why.err()),
            }
        }
    }
    assert!(read > 150 && refused > 50, "{read} read, {refused} refused");
    // Asked for as it is seen, one taken on its side fits the other way round.
    let answer = answered(Ask::Picture { most: (12, 700), upright: true }, &data("exif.jpg"));
    let seen = wire::picture(bytes(&answer)).unwrap();
    assert_eq!((seen.exif.turn.size((seen.width, seen.height)), &seen.exif.camera[..], seen.exif.taken), ((12, 20), "MIND Phone 1", Some(((2026, 11, 30), (9, 8, 7)))));
    // A video's index, and what is no video.
    let file = std::fs::read("tests/data/video/ntsc24.avi").unwrap();
    let movie = wire::index(bytes(&answered(Ask::Index { length: file.len() }, &file))).unwrap();
    assert_eq!(Some(&movie), movie::Movie::unpacked(&movie.packed()).as_ref());
    assert_eq!(wire::index(bytes(&answered(Ask::Index { length: 9 }, b"no video."))), Err("not an AVI file".into()));
    // One answer is not another.
    assert_eq!(wire::index(bytes(&answer)), Err(wire::BROKEN.into()));
}

/// The pictures of a GIF that moves (267-APP-0389), asked for in any order and size, are those that ImageMagick shows, and those
/// of a WebP (000-APP-0391) what libwebp makes of them.
#[test]
fn a_worker_answers_with_each_picture_of_a_moving_one() {
    each_picture("moves.gif", "GIF", &[200, 50, 100, 700, 120, 330]);
    each_picture("moves.webp", "WEBP", &[200, 50, 100, 700, 33]);
}

fn each_picture(name: &str, kind: &str, pauses: &[u32]) {
    let (file, count) = (data(name), pauses.len());
    let all: Vec<u32> = data(&format!("{name}.rgb")).chunks(3).map(|c| u32::from_be_bytes([0, c[0], c[1], c[2]])).map(|dot| if dot == 0x336699 { 0x123456 } else { dot }).collect();
    let seen = |answer: &[u32]| wire::picture(bytes(answer));
    let first = seen(&answered(Ask::Picture { most: (99, 99), upright: true }, &file)).unwrap();
    assert_eq!((first.of, first.repeats, first.pause), (count, Some(3), 200));
    let mut stage = None;
    for at in [0, 1, 2, 3, 4, count - 1, 0, 3, 3, 1] { for most in [(24, 16), (500, 500), (12, 16), (7, 3)] {
        let answer = answered_on(&mut stage, Ask::Moving { most, at }, &file);
        let told = seen(&answer).unwrap();
        let mut want = vec![0; most.0 * most.1];
        let (width, height) = picture::shrink(&all[at * 24 * 16..][..24 * 16], (24, 16), most, &mut want).unwrap();
        assert_eq!((told.kind, told.stored, told.width, told.height, told.of, told.repeats, told.pause), (kind, (24, 16), width, height, count, Some(3), pauses[at]));
        assert!(wire::dots(bytes(&answer), &told) == &want[..width * height], "{at} in {most:?}");
    } }
    // One there is not, and what does not move or is no GIF.
    assert_eq!(seen(&answered_on(&mut stage, Ask::Moving { most: (9, 9), at: count }, &file)), Err("there are fewer pictures in it".into()));
    assert_eq!(seen(&answered_on(&mut stage, Ask::Moving { most: (9, 9), at: count - 1 }, &file)).unwrap().pause, pauses[count - 1]);
    assert_eq!(seen(&answered(Ask::Moving { most: (9, 9), at: 0 }, &data("exif.jpg"))), Err("not a GIF".into()));
    for (name, of) in [("few.gif", 1), ("moving.gif", 2), ("usual.webp", 1), ("exif.jpg", 0), ("grey.png", 0)] { assert_eq!(seen(&answered(Ask::Picture { most: (99, 99), upright: true }, &data(name))).unwrap().of, of, "{name}"); }
    // One too large to be kept whole shows its first picture alone: 4096 by 2049 dots.
    let mut large = data("moving.gif");
    (large[6], large[7], large[8], large[9]) = (0, 16, 1, 8);
    assert_eq!(seen(&answered(Ask::Picture { most: (99, 99), upright: true }, &large)).unwrap().of, 0);
    assert_eq!(seen(&answered(Ask::Moving { most: (9, 9), at: 0 }, &large)), Err("too large a moving picture".into()));
}

/// The pictures of a GIF follow one another by their pauses, as often as the file says; stopped by hand it goes on from there.
#[test]
fn the_pictures_of_a_gif_come_when_they_are_due() {
    // Shown as the gallery does it: whatever is due is shown at once, and the pause of picture `at` is 100 * (at + 1).
    let run = |moves: &mut Moves, from: u64, to: u64| {
        let mut shown = Vec::new();
        for now in from..to { if let Some(at) = moves.next(now) { moves.shown(at, now, 100 * (at as u32 + 1)); shown.push((now, at)); } }
        shown
    };
    // Once: it stands at the last one, and then goes once more.
    let mut once = Moves::new(3, None);
    assert_eq!((once.times(), once.goes(), once.over(), once.wait(5)), (Some(1), false, false, None));
    once.go(1000, 100);
    assert_eq!((once.wait(1040), once.wait(2000)), (Some(60), Some(0)));
    assert_eq!(run(&mut once, 1000, 9000), [(1100, 1), (1300, 2)]);
    assert_eq!((once.at, once.goes(), once.over()), (2, false, true));
    once.go(10_000, 300);
    assert_eq!((run(&mut once, 10_000, 19_000), once.over()), (vec![(10_000, 0), (10_100, 1), (10_300, 2)], true));
    // Again twice: three times in all; for ever.
    let mut thrice = Moves::new(2, Some(2));
    thrice.go(0, 100);
    assert_eq!((thrice.times(), run(&mut thrice, 0, 5000), thrice.over()), (Some(3), vec![(100, 1), (300, 0), (400, 1), (600, 0), (700, 1)], true));
    let mut ever = Moves::new(2, Some(0));
    ever.go(0, 100);
    assert_eq!((ever.times(), run(&mut ever, 0, 300_000).len(), ever.goes(), ever.over()), (None, 1999, true, false));
    // Stopped in the middle and gone on; a step by hand goes round the ends and stops it.
    let mut held = Moves::new(4, Some(0));
    held.go(0, 100);
    assert_eq!(run(&mut held, 0, 250), [(100, 1)]);
    held.stop();
    assert_eq!((run(&mut held, 250, 900), held.over()), (vec![], false));
    held.go(1000, 200);
    assert_eq!(run(&mut held, 1000, 1300), [(1200, 2)]);
    for (by, to) in [(1, 3), (1, 0), (-1, 3), (-1, 2)] { let at = held.step(by); held.shown(at, 1300, 100); assert_eq!((at, held.at, held.goes()), (to, to, false)); }
    // One late by less than its pause leaves the others when they were due; by more, all come later.
    let mut late = Moves::new(9, None);
    late.go(0, 100);
    assert_eq!((late.next(150), { late.shown(1, 150, 200); late.wait(150) }, late.next(900), { late.shown(2, 900, 300); late.wait(900) }), (Some(1), Some(150), Some(2), Some(300)));
    // Where it is damaged it ends; one picture alone stands still.
    late.ends(3);
    assert_eq!((late.next(1200), late.over(), late.of), (None, true, 3));
    let mut ends = Moves::new(5, Some(0));
    ends.go(0, 100);
    ends.ends(1);
    assert_eq!((ends.at, ends.of, ends.next(100), ends.goes()), (0, 1, None, false));
}

#[test]
fn an_answer_is_trusted_no_more_than_a_file() {
    let mut seed = 0x1234_5678_9ABC_DEF1u64;
    let mut random = |below: usize| { seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17; (seed >> 11) as usize % below };
    let answers = [answered(Ask::Picture { most: (160, 120), upright: true }, &data("exif.jpg")), answered(Ask::Moving { most: (160, 120), at: 4 }, &data("moves.gif")), answered(Ask::Picture { most: (9, 9), upright: true }, b"nothing")];
    let (mut taken, mut refused) = (0, 0);
    for answer in &answers {
        for len in 0..wire::HEAD { assert_eq!(wire::picture(&bytes(answer)[..len]), Err(wire::BROKEN.into())); }
        for _ in 0..50_000 {
            let mut bad = answer.clone();
            for _ in 0..1 + random(3) {
                let among = if random(4) == 0 { 64 } else { 16 };
                let at = if random(5) == 0 { 56 + random(3) } else { random(among) };
                bad[at] = [0, 1, 7, 200, u32::MAX, answer[at] ^ 1 << random(32), random(1 << 16) as u32][random(7)];
            }
            if random(4) == 0 { let len = 64 + random(bad.len() - 63); bad.truncate(len); }
            match wire::picture(bytes(&bad)) {
                Ok(seen) => {
                    taken += 1;
                    assert_eq!(wire::dots(bytes(&bad), &seen).len(), seen.width * seen.height);
                    assert!(seen.of < 1 << 24 && seen.pause < 1 << 24);
                    assert!(seen.width <= seen.stored.0 && seen.height <= seen.stored.1 && seen.stored.0 <= 16_384 && seen.stored.1 <= 16_384 && !seen.exif.camera.contains(char::is_control) && seen.exif.turn.quarters < 4);
                }
                Err(why) => { refused += 1; assert!(!why.is_empty() && why.len() <= 160 && !why.contains(char::is_control)); }
            }
        }
    }
    assert!(taken > 10_000 && refused > 10_000, "{taken} taken, {refused} refused");
}
