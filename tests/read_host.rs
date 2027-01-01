//! Host tests of `read`, the reader of texts (266-APP-0274): the encodings guessed and decoded, a text's lines joined
//! into paragraphs, words broken at a line's end, pages, words found, and what is kept of a text; and of FB2 books
//! (266-APP-0275): the description, titles, tones, verse, notes, contents, archives, and damaged documents; and their
//! pictures (266-APP-0276); and of EPUB books (266-APP-0278): what they are put together from, their contents, links and
//! notes, lists, tables and tones, style sheets, protection, and damaged archives and documents; and of DOCX documents
//! (266-APP-0279) and those of Word 97 to 2003 (266-APP-0280): styles, numbers, tables, notes, fields, drawings, and damage.
//! Run: rustc --edition=2021 -O -C debug-assertions=on --test tests/read_host.rs -o <out> && <out>
extern crate alloc;
extern crate self as mind;

#[allow(dead_code)]
#[path = "../libmind/src/json.rs"]
mod json;
#[allow(dead_code)]
#[path = "../libmind/src/sha256.rs"]
mod sha256;
#[allow(dead_code)]
#[path = "../libmind/src/xml.rs"]
mod xml;
#[allow(dead_code)]
#[path = "../libmind/src/inflate.rs"]
mod inflate;
#[allow(dead_code)]
#[path = "../libmind/src/zip.rs"]
mod zip;
#[allow(dead_code)]
#[path = "../libmind/src/deflate.rs"]
mod deflate;
#[allow(dead_code)]
#[path = "../libmind/src/jpeg.rs"]
mod jpeg;
#[allow(dead_code)]
#[path = "../libmind/src/jpegdec.rs"]
mod jpegdec;
#[allow(dead_code)]
#[path = "../libmind/src/png.rs"]
mod png;
#[path = "../libmind/src/bmp.rs"]
mod bmp;
#[allow(dead_code)]
#[path = "../libmind/src/gif.rs"]
mod gif;
#[path = "../libmind/src/webp.rs"]
mod webp;
#[path = "../libmind/src/vp8.rs"]
mod vp8;
#[path = "../libmind/src/vp8_tables.rs"]
mod vp8_tables;
#[path = "../libmind/src/vp8l.rs"]
mod vp8l;
#[allow(dead_code)]
#[path = "../libmind/src/picture.rs"]
mod picture;
#[allow(dead_code)]
#[path = "../libmind/src/html.rs"]
mod html;
#[allow(dead_code)]
#[path = "../common/font16.rs"]
mod font16;
#[allow(dead_code)]
#[path = "../libmind/src/opentype.rs"]
mod opentype;
#[allow(dead_code)]
#[path = "../libmind/src/outline.rs"]
mod outline;
#[allow(dead_code)]
#[path = "../libmind/src/metafile/mod.rs"]
mod metafile;
#[allow(dead_code)]
#[path = "../libmind/src/voice"]
mod voice { pub mod math; }
#[allow(dead_code)]
mod metafile_files;
#[allow(dead_code)]
#[path = "../libmind/src/cff.rs"]
mod cff;
#[allow(dead_code)]
#[path = "../libmind/src/raster.rs"]
mod raster;
#[allow(dead_code)]
#[path = "../libmind/src/shape.rs"]
mod shape;
#[path = "../read/src/archive.rs"]
mod archive;
#[path = "../read/src/book.rs"]
mod book;
#[path = "../libmind/src/charset.rs"]
mod charset;
#[path = "../libmind/src/css.rs"]
mod css;
#[path = "../read/src/documents.rs"]
mod documents;
#[path = "../read/src/compound.rs"]
mod compound;
#[path = "../read/src/doc.rs"]
mod doc;
#[path = "../read/src/docx.rs"]
mod docx;
#[path = "../read/src/embedded.rs"]
mod embedded;
#[path = "../read/src/epub.rs"]
mod epub;
#[path = "../read/src/fb2.rs"]
mod fb2;
#[path = "../read/src/find.rs"]
mod find;
#[allow(dead_code)]
#[path = "../libmind/src/letters.rs"]
mod letters;
#[allow(dead_code)]
#[path = "../libmind/src/faces.rs"]
mod faces;
#[allow(dead_code)]
#[path = "../libmind/src/breaking.rs"]
mod breaking;
#[path = "../read/src/flow.rs"]
mod flow;
#[path = "../read/src/formats.rs"]
mod formats;
#[path = "../libmind/src/hyphen.rs"]
mod hyphen;
#[allow(dead_code)]
#[path = "../read/src/keep.rs"]
mod keep;
#[allow(dead_code)]
#[path = "../read/src/layout.rs"]
mod layout;
#[path = "../read/src/making.rs"]
mod making;
#[allow(dead_code)]
#[path = "../libmind/src/numbers.rs"]
mod numbers;
#[allow(dead_code)]
#[path = "../read/src/pages.rs"]
mod pages;
#[path = "../read/src/pictures.rs"]
mod pictures;
#[path = "../read/src/text.rs"]
mod text;
#[allow(dead_code)]
#[path = "../read/src/typeset.rs"]
mod typeset;
#[path = "../read/src/wire.rs"]
mod wire;
#[path = "../read/src/xhtml.rs"]
mod xhtml;

/// As in `mind::input`.
pub mod input {
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct Pointer { pub buttons: u8, pub dx: i32, pub dy: i32, pub wheel: i32, pub across: i32, pub x: usize, pub y: usize }
}

use book::{Block, Book, Lines, Look, Place, Span, Target, Tone};
use charset::Charset;
use hyphen::Hyphens;
use layout::{cells, Kind, Laid};
use pages::{Pager, Setting, Spot};
use metafile_files::{Emf, Wmf};
use pictures::Pictures;
use text::Text;

// Our own words, of no one's book.
const STORY: &str = "Старый смотритель поднимался на маяк каждый вечер, когда солнце касалось воды. Лестница была крутая, ступени стёрлись, и он давно знал каждую из них. «Ещё один день», — говорил он сам себе, зажигая лампу.\n\nНочью пришёл туман. Корабль шёл из-за мыса медленно, и капитан всматривался в темноту: где-то здесь должен был быть огонь. Подъезжая к берегу, он услышал колокол.\n\n— Право руля! — крикнул кто-то на палубе.\n\nУтром они встретились на пристани, и смотритель рассказал капитану, как сорок лет назад сам водил корабли. Большой чайник стоял на столе, объявление о погоде висело у двери.\n";

fn encoded(text: &str, charset: Charset) -> Vec<u8> {
    match charset {
        Charset::Utf8 => text.as_bytes().to_vec(),
        Charset::Utf16Le => text.encode_utf16().flat_map(u16::to_le_bytes).collect(),
        Charset::Utf16Be => text.encode_utf16().flat_map(u16::to_be_bytes).collect(),
        page => {
            let high: Vec<u8> = (0x80..=0xFF).collect();
            let table: Vec<char> = page.decode(&high).chars().collect();
            text.chars().map(|ch| if ch.is_ascii() { ch as u8 } else { table.iter().position(|&c| c == ch).map_or(b'?', |i| 0x80 + i as u8) }).collect()
        }
    }
}

// A text broken at a column as a file of the old days is, with an empty line between paragraphs.
fn broken(text: &str, column: usize) -> String {
    let mut out = String::new();
    for paragraph in text.split('\n') {
        let mut used = 0;
        for word in paragraph.split_whitespace() {
            let n = word.chars().count();
            if used > 0 && used + 1 + n > column { out.push('\n'); used = 0; }
            if used > 0 { out.push(' '); used += 1; }
            out.push_str(word);
            used += n;
        }
        out.push('\n');
    }
    out
}

fn paragraphs(text: &Text) -> Vec<String> { (0..text.chapters()).flat_map(|c| text.chapter(c).0).map(|b| b.text).collect() }

#[test]
fn the_encodings_are_guessed_and_decoded() {
    for charset in charset::ALL.into_iter().filter(|&charset| charset != Charset::Windows1252) {
        let bytes = encoded(STORY, charset);
        assert_eq!(charset::guess(&bytes), charset);
        let decoded = charset.decode(&bytes);
        if matches!(charset, Charset::Koi8R | Charset::Cp866) { assert_eq!(decoded.replace(['?', '«', '»', '—'], ""), STORY.replace(['«', '»', '—'], ""), "{:?}", charset); } else { assert_eq!(decoded, STORY); }
        assert_eq!(Charset::named(charset.name()), Some(charset));
        // A few words are enough, and capitals alone.
        assert_eq!(charset::guess(&encoded("Привет, мир! Как дела?", charset)), charset);
        assert_eq!(charset::guess(&encoded("ГЛАВА ПЕРВАЯ. НАЧАЛО ПУТИ И ДРУГИЕ ИСТОРИИ", charset)), charset);
        // English before it does not hide it.
        assert_eq!(charset::guess(&encoded(&("An English preface. ".repeat(900) + STORY), charset)), charset);
    }
    assert_eq!(charset::guess(b"plain ascii"), Charset::Utf8);
    assert_eq!(charset::guess(b""), Charset::Utf8);
    // UTF-8 cut in a character, and with a broken one, stays UTF-8.
    let bytes = encoded(STORY, Charset::Utf8);
    assert_eq!(charset::guess(&bytes[..101]), Charset::Utf8);
    let mut damaged = bytes.clone();
    damaged[200] = 0xFF;
    assert_eq!(charset::guess(&damaged), Charset::Utf8);
    // A mark says it, and is not shown.
    for (mark, charset) in [(&[0xEF, 0xBB, 0xBF][..], Charset::Utf8), (&[0xFF, 0xFE], Charset::Utf16Le), (&[0xFE, 0xFF], Charset::Utf16Be)] {
        let text = Text::new([mark, &encoded("Да.\nНет.", charset)].concat(), None, false);
        assert_eq!((text.charset, paragraphs(&text)), (charset, vec!["Да.".to_string(), "Нет.".to_string()]));
    }
}

#[test]
fn lines_broken_at_a_column_become_paragraphs() {
    let whole: Vec<String> = STORY.split('\n').filter(|p| !p.is_empty()).map(String::from).collect();
    for column in [60, 72, 78] {
        let file = broken(STORY, column);
        for end in ["\n", "\r\n", "\r"] {
            let text = Text::new(file.replace('\n', end).into_bytes(), None, false);
            assert!(text.lines() == Lines::Joined, "column {}", column);
            assert_eq!(paragraphs(&text), whole, "column {}, {:?}", column, end);
        }
        // As it is in the file.
        let text = Text::new(file.clone().into_bytes(), None, true);
        assert_eq!(paragraphs(&text), file.lines().filter(|l| !l.is_empty()).map(String::from).collect::<Vec<_>>());
        // Paragraphs told by their first line set in, not by empty lines.
        let set_in: String = file.split("\n\n").map(|p| format!("    {}\n", p.trim_end())).collect();
        let text = Text::new(set_in.into_bytes(), None, false);
        assert_eq!(paragraphs(&text), whole, "set in, column {}", column);
        assert!(text.chapter(0).0.iter().all(|b| b.indent && !b.gap));
    }
    // A paragraph a line: nothing is joined, and each is set in when no empty line parts them.
    let text = Text::new(STORY.replace("\n\n", "\n").into_bytes(), None, false);
    assert_eq!(text.lines(), Lines::Paragraphs);
    assert_eq!(paragraphs(&text), whole);
    assert!(text.chapter(0).0.iter().all(|b| b.indent));
    // A list among broken lines stays in lines.
    let text = Text::new((broken(STORY, 72) + "\nКупить на берегу:\nхлеб\nсоль\nкеросин для лампы\n").into_bytes(), None, false);
    assert_eq!(paragraphs(&text)[whole.len()..], ["Купить на берегу:", "хлеб", "соль", "керосин для лампы"]);
    // Verse stays in lines.
    let pentameter = "Когда над морем медленно светало,\nИ гасли звёзды в сером серебре,\nУсталая волна к камням припала,\nКак старый пёс к хозяйской конуре;\nСмотритель лампу гасит осторожно,\nИ, прислонясь к холодному стеклу,\nОн видит всё, что видеть невозможно:\nТуман, и берег, и ночную мглу,\nИ как идут далёкие суда\nТуда, где нет ни берега, ни следа.\n";
    let wide = pentameter.replace(",\n", ", и всё как прежде,\n").replace(";\n", ", и всё как прежде;\n");
    for verse in [pentameter, &wide] {
        let text = Text::new(verse.as_bytes().to_vec(), None, false);
        assert_eq!(paragraphs(&text), verse.lines().map(String::from).collect::<Vec<_>>());
    }
    let verse = "Идёт тихо ночь,\nгорит звезда,\nи гонит прочь\nтоску вода.\n\nА на заре\nпоёт петух,\nи на дворе\nпроснулся дух.\n";
    let text = Text::new(verse.as_bytes().to_vec(), None, false);
    assert_eq!(paragraphs(&text), verse.lines().filter(|l| !l.is_empty()).map(String::from).collect::<Vec<_>>());
    assert_eq!(text.chapter(0).0.iter().filter(|b| b.gap).count(), 1);
}

#[test]
fn a_word_parted_at_a_lines_end_is_whole_again() {
    let file = "Старый смотритель маяка каждый вечер не спеша подни-\nмался на башню, и ступени под ним негромко скрипели.\nВ этот раз он вышел с фонарём в руке не сразу из-\nза угла, а потом постоял ещё, пока ему вслед кто-\nто не крикнул вдогонку, и он обернулся посмотреть,\nкто там стоит у самой воды и чего ему в этот час\nна пустой пристани нужно.\n";
    let text = Text::new(file.as_bytes().to_vec(), None, false);
    assert_eq!(text.lines(), Lines::Joined);
    let all = paragraphs(&text).join(" ");
    for word in ["поднимался", "из-за", "кто-то"] { assert!(all.contains(word), "{}: {}", word, all); }
}

#[test]
fn a_large_text_is_cut_at_the_ends_of_paragraphs() {
    let long: String = (0..400).map(|i| format!("{}. {}", i, STORY)).collect();
    for charset in [Charset::Utf8, Charset::Utf16Le, Charset::Utf16Be, Charset::Windows1251] {
        let bytes = encoded(&broken(&long, 72), charset);
        let text = Text::new(bytes.clone(), None, false);
        assert_eq!(text.charset, charset);
        assert!(text.chapters() > 5);
        assert_eq!((0..text.chapters()).map(|c| text.weight(c)).sum::<usize>(), bytes.len(), "every byte is in a piece");
        assert_eq!(paragraphs(&text), long.split('\n').filter(|p| !p.is_empty()).map(String::from).collect::<Vec<_>>(), "{:?}", charset);
    }
    // One line without an end, with spaces and without, in characters of several bytes.
    for unit in ["слово и дело ", "слитно", "🙂"] {
        for charset in [Charset::Utf8, Charset::Utf16Be, Charset::Utf16Le] {
            let line = unit.repeat(200_000 / unit.len());
            let text = Text::new(encoded(&line, charset), Some(charset), false);
            assert!(text.chapters() > 1);
            assert!(!paragraphs(&text).concat().contains('\u{FFFD}'), "{} {:?}: no character is cut", unit, charset);
        }
    }
    assert_eq!(Text::new(Vec::new(), None, false).chapters(), 1);
}

fn parted(hyphens: &Hyphens, word: &str) -> String {
    let word: Vec<char> = word.chars().collect();
    let places = hyphens.places(&word);
    word.iter().enumerate().flat_map(|(i, &ch)| places.contains(&i).then_some('-').into_iter().chain([ch])).collect()
}

#[test]
fn words_are_parted_by_the_rules() {
    let hyphens = Hyphens::new();
    for want in ["мас-са", "по-езд", "подъ-езд", "вой-на", "май-ка", "боль-шой", "пись-мо", "сест-ра", "объ-явить", "смот-ри-тель"] {
        let word = want.replace('-', "");
        let got = parted(&hyphens, &word);
        // Every place wanted is found; the rules allow more than one in a cluster (се-стра, сес-тра, сест-ра).
        let places = |text: &str| { let mut at = 0; text.chars().filter_map(|ch| if ch == '-' { Some(at) } else { at += 1; None }).collect::<Vec<usize>>() };
        for at in places(want) { assert!(places(&got).contains(&at), "{} but {}", want, got); }
    }
    // One syllable, one letter to leave or carry, and marks that belong to the letter before.
    for word in ["страсть", "мир", "яма", "ива", "аист", "пять"] { assert_eq!(parted(&hyphens, word), word); }
    for word in ["семья", "район", "объявление", "подъезжая", "съёмка", "большевик", "коробейник"] {
        let got = parted(&hyphens, word);
        if let Some((before, after)) = got.split_once('-') { assert!(!after.starts_with(['ь', 'ъ', 'й', 'ы']) && before.chars().count() >= 2, "{}", got); }
        for part in got.split('-') { assert!(part.chars().any(|ch| "аеёиоуыэюя".contains(ch)), "{}: a part without a vowel", got); }
    }
    // TeX's own examples and exceptions; the case does not matter.
    for want in ["hy-phen-ation", "com-puter", "as-so-ciate", "ta-ble", "present", "al-go-rithm", "Al-go-rithm", "sci-ence", "the", "read"] { assert_eq!(parted(&hyphens, &want.replace('-', "")), want); }
    assert_eq!(parted(&hyphens, "словоword"), "словоword");
}

fn lines(block: Block, width: usize) -> Vec<String> {
    let laid = Laid::new(&[block], 0, width, 0, &Hyphens::new());
    laid.lines.iter().map(|line| " ".repeat(line.indent) + &laid.shown(line).map(|c| c.1).collect::<String>() + if line.hyphen { "-" } else { "" }).collect()
}

#[test]
fn lines_fit_and_nothing_is_lost() {
    for width in [1, 2, 5, 11, 20, 33, 40, 66, 200] {
        for paragraph in STORY.split('\n').filter(|p| !p.is_empty()) {
            for indent in [false, true] {
                let got = lines(Block { text: paragraph.into(), indent, ..Block::default() }, width);
                assert!(got.iter().all(|l| l.chars().count() <= width), "{} {:?}", width, got);
                let laid = Laid::new(&[Block { text: paragraph.into(), indent, ..Block::default() }], 0, width, 0, &Hyphens::new());
                let back: String = laid.lines.iter().flat_map(|l| laid.shown(l).map(|c| c.1).collect::<Vec<_>>()).filter(|c| *c != ' ').collect();
                assert_eq!(back, paragraph.replace(' ', ""), "width {}", width);
                assert!(laid.lines.windows(2).all(|p| p[0].at < p[1].at));
            }
        }
    }
    let text = |text: &str| Block { text: text.into(), ..Block::default() };
    // A dash stays with the word before it, and a speech's with the word after.
    assert_eq!(lines(text("Он сказал — да, и ушёл"), 9), ["Он", "сказал —", "да, и", "ушёл"]);
    assert_eq!(lines(text("— Пойдём отсюда"), 9), ["— Пойдём", "отсюда"]);
    // A word is broken only when much of the line would be empty; an address never, unless it is longer than the line.
    assert_eq!(lines(text("и смотритель"), 9), ["и смотри-", "тель"]);
    // The paragraph's last line is not the end of a word of two letters.
    assert_eq!(lines(text("у горизонта."), 11), ["у гори-", "зонта."]);
    assert_eq!(lines(text("a http://example.com/x"), 12), ["a http://", "example.com/", "x"]);
    // A hyphen of the word's own, and one the text allows.
    assert_eq!(lines(text("серо-зелёный"), 8), ["серо-", "зелёный"]);
    assert_eq!(lines(text("пере\u{AD}движной"), 7), ["пере-", "движной"]);
    assert_eq!(lines(text("пере\u{AD}движной"), 20), ["передвижной"]);
    // Lines as they are keep their spaces.
    assert_eq!(lines(Block { text: "  a   b  c".into(), fixed: true, ..Block::default() }, 20), ["  a   b  c"]);
}

fn shown(pager: &mut Pager, book: &dyn Book) -> Vec<Vec<String>> {
    pager.page(book).columns.iter().map(|column| column.iter().map(|&spot: &Spot| {
        let line = pager.line(book, spot).unwrap();
        pager.chapter(book, spot.chapter).shown(&line).map(|c| c.1).collect()
    }).collect()).collect()
}

fn long() -> Text { Text::new((0..300).map(|i| format!("Абзац {}. {}", i, STORY)).collect::<String>().into_bytes(), None, false) }

#[test]
fn pages_follow_one_another_and_go_back() {
    let book = long();
    assert!(book.chapters() > 3);
    for setting in [Setting { width: 40, rows: 11, columns: 1, size: 0 }, Setting { width: 66, rows: 20, columns: 2, size: 0 }] {
        let mut pager = Pager::new();
        pager.set(&book, setting);
        let (mut tops, mut read, mut percent) = (vec![pager.place()], String::new(), 0);
        loop {
            let page = shown(&mut pager, &book);
            assert_eq!(page.len(), setting.columns);
            for column in &page { assert!(column.len() <= setting.rows && column.first().is_none_or(|l| !l.is_empty()), "no column begins with an empty line"); read.push_str(&column.concat()); }
            let now = pager.thousandths(&book);
            assert!(now >= percent);
            percent = now;
            if !pager.next(&book) { break; }
            tops.push(pager.place());
        }
        assert_eq!(percent, 1000);
        // Every character once, in order.
        let whole: String = (0..book.chapters()).flat_map(|c| book.chapter(c).0).map(|b| b.text).collect();
        assert_eq!(read.replace(' ', ""), whole.replace(' ', ""));
        for &top in tops.iter().rev().skip(1) { assert!(pager.previous(&book)); assert_eq!(pager.place(), top); }
        assert!(!pager.previous(&book));
        // The end, and back from it by lines: no page is left out.
        pager.end(&book);
        assert_eq!((pager.thousandths(&book), pager.next(&book)), (1000, false));
        assert!(pager.page(&book).columns.iter().flatten().count() + 3 * setting.columns >= setting.rows * setting.columns, "the last page is full");
        assert!(pager.previous(&book) && pager.page(&book).next.is_some());
    }
}

#[test]
fn a_place_is_kept_at_any_width() {
    let book = long();
    let mut pager = Pager::new();
    pager.set(&book, Setting { width: 66, rows: 20, columns: 1, size: 0 });
    pager.go_thousandths(&book, 374);
    let (place, near) = (pager.place(), pager.thousandths(&book));
    assert!((373..=374).contains(&near), "{}", near);
    for width in [30, 120, 66] {
        pager.set(&book, Setting { width, rows: 9, columns: 1, size: 0 });
        assert_eq!(pager.place(), place);
        assert!(pager.shows(&book, place));
    }
    // By lines on and back.
    pager.scroll(&book, 5);
    let on = pager.place();
    assert!(on > place);
    pager.scroll(&book, 3);
    pager.scroll(&book, -3);
    assert_eq!(pager.place(), on);
    pager.go(&book, Place::default());
    assert!(!pager.scroll(&book, -1));
    pager.end(&book);
    assert!(!pager.scroll(&book, 1));
    // The same text read as its lines are has its places where they were.
    let file = broken(&(0..300).map(|i| format!("Абзац {}. {}", i, STORY)).collect::<String>(), 72);
    let (joined, as_is) = (Text::new(file.clone().into_bytes(), None, false), Text::new(file.into_bytes(), None, true));
    let (hit, _) = find::find(&joined, "Абзац 200.", Place::default(), false).unwrap();
    assert_eq!(find::find(&as_is, "Абзац 200.", Place::default(), false).unwrap().0.place, hit.place);
}

#[test]
fn words_are_found_both_ways_and_round_the_end() {
    let book = long();
    let start = Place::default();
    let (first, round) = find::find(&book, "СМОТРИТЕЛЬ поднимался", start, false).unwrap();
    assert!(!round);
    let block = &book.chapter(first.place.chapter).0[first.block];
    assert_eq!(block.text.chars().skip(first.from).take(first.to - first.from).collect::<String>(), "смотритель поднимался");
    // Each once: three hundred of them.
    let (mut count, mut from) = (1, Place { at: first.place.at + 1, ..first.place });
    let last = loop {
        let (hit, round) = find::find(&book, "смотритель поднимался", from, false).unwrap();
        if round { assert_eq!(hit, first); break from; }
        count += 1;
        from = Place { at: hit.place.at + 1, ..hit.place };
    };
    assert_eq!(count, 300);
    let (back, round) = find::find(&book, "смотритель поднимался", Place { at: last.at - 1, ..last }, true).unwrap();
    assert!(!round && back.place < last);
    let (back, round) = find::find(&book, "смотритель поднимался", first.place, true).unwrap();
    assert!(round && back.place.chapter == book.chapters() - 1);
    // е is ё, quotes and dashes are of any kind.
    assert!(find::find(&book, "еще один день\", - говорил", start, false).is_some());
    for none in ["", "  ", "нет такого"] { assert_eq!(find::find(&book, none, start, false), None); }
    // A search that is not wanted any longer stops at the chapter it came to; each is asked for once, the first again at the end.
    let count = book.chapters();
    for back in [false, true] {
        let order: Vec<usize> = (0..=count).map(|nth| if back { count + 1 - nth } else { 1 + nth } % count).collect();
        for stop in [1, count, count + 1] {
            let mut asked = vec![];
            assert_eq!(find::find_while(&book, "нет такого", Place { chapter: 1, at: 0 }, back, &mut |nth| { asked.push(nth); asked.len() < stop }), Err(order[stop - 1]), "{back} {stop}");
            assert_eq!(asked, order[..stop]);
        }
    }
    // The only one, from after it.
    let small = Text::new("одно слово".into(), None, false);
    assert!(matches!(find::find(&small, "слово", Place { chapter: 0, at: 7 }, false), Some((hit, true)) if hit.from == 5));
    // Found over a line's end of the file.
    let file = Text::new(broken(STORY, 60).into_bytes(), None, false);
    for words in STORY.split('\n').filter(|p| !p.is_empty()) { assert!(find::find(&file, words, start, false).is_some()); }
    // The page goes to what was found, and stays when it is on it.
    let mut pager = Pager::new();
    pager.set(&book, Setting { width: 66, rows: 20, columns: 1, size: 0 });
    pager.show(&book, back.place);
    let place = pager.place();
    assert!(pager.shows(&book, back.place) && place < back.place);
    pager.show(&book, back.place);
    assert_eq!(pager.place(), place);
}

#[test]
fn what_is_kept_reads_back() {
    let mark = |at, words: &str| keep::Mark { place: Place { chapter: 2, at }, words: words.into() };
    let kept = keep::Kept {
        name: String::from("Книга «А» — Автор"), path: "data/книги/a \"b\"\\c.txt".into(), charset: Some(Charset::Koi8R), as_is: true, place: Place { chapter: 3, at: 1234 }, zoom: "125".into(), turn: 3, anew: true, thousandths: 374, seen: 1_798_000_000,
        marks: vec![mark(5, "первые слова\u{1}"), mark(90, "")],
    };
    assert_eq!(keep::Kept::read(kept.text().as_bytes()), Ok(kept.clone()));
    let plain = keep::Kept::default();
    assert_eq!(keep::Kept::read(plain.text().as_bytes()), Ok(plain));
    // Cut short anywhere it is refused, not half read; members it does not know are passed over.
    let text = kept.text();
    for end in (0..text.trim_end().len()).filter(|&n| text.is_char_boundary(n)) { assert!(keep::Kept::read(text[..end].as_bytes()).is_err()); }
    assert!(keep::Kept::read(b"{\"path\":\"a\",\"later\":[1,{\"x\":null}]}").is_ok());
    // A text is known by what is in it.
    let (a, b) = (keep::name(STORY.as_bytes()), keep::name(&STORY.as_bytes()[1..]));
    assert!(a != b && a.len() == 21 && a == keep::name(STORY.as_bytes()));
}

#[test]
fn any_bytes_are_a_text() {
    let mut seed = 1u32;
    let mut next = || { seed ^= seed << 13; seed ^= seed >> 17; seed ^= seed << 5; seed };
    let mut pager = Pager::new();
    for round in 0..400 {
        let kinds: &[u8] = if round % 2 == 0 { b"a \n\r\t-\x0C" } else { b"\xD0\xB0\xE2\x80\x94 \n\x00\xFF" };
        let size = next() as usize % if round % 20 == 0 { 200_000 } else { 600 };
        let bytes: Vec<u8> = (0..size).map(|_| if next() % 4 == 0 { next() as u8 } else { kinds[next() as usize % kinds.len()] }).collect();
        for charset in [None, Some(charset::ALL[round % charset::ALL.len()])] {
            let book = Text::new(bytes.clone(), charset, round % 3 == 0);
            let setting = Setting { width: 1 + next() as usize % 90, rows: 1 + next() as usize % 40, columns: 1 + next() as usize % 2, size: 0 };
            pager.set(&book, setting);
            pager.go_thousandths(&book, next() as usize % 1001);
            for _ in 0..6 { shown(&mut pager, &book); pager.next(&book); pager.scroll(&book, 3); pager.previous(&book); pager.scroll(&book, -2); }
            pager.end(&book);
            assert!(!pager.next(&book));
            find::find(&book, "a a", pager.place(), next() % 2 == 0);
        }
    }
    let _ = Kind::Blank;
}

// A book of our own words with all an FB2 file has.
const LIGHTHOUSE: &str = r##"<?xml version="1.0" encoding="utf-8"?>
<FictionBook xmlns="http://www.gribuser.ru/xml/fictionbook/2.0" xmlns:l="http://www.w3.org/1999/xlink">
<stylesheet type="text/css">p { color: red }</stylesheet>
<description><title-info><genre>prose</genre>
<author><first-name>Анна</first-name><middle-name>П.</middle-name><last-name>Маякова</last-name></author><author><nickname>Кит</nickname></author>
<book-title>Огонь &amp; туман</book-title><annotation><p>О смотрителе <strong>маяка</strong>.</p><p>И о корабле.</p></annotation>
<date value="2026-12-24">2026</date><translator><last-name>Проба</last-name></translator><sequence name="Берег" number="2"/></title-info>
<document-info><author><nickname>Чужой</nickname></author><id>1</id></document-info></description>
<body><title><p>Огонь и туман</p></title>
<epigraph><p>Свет виден дальше, чем слышен колокол.</p><text-author>Из журнала</text-author></epigraph>
<section id="one"><title><p>Глава первая</p><p>Вечер</p></title>
<p>Смотритель
   поднимался <emphasis>медленно, <strong>очень</strong> медленно</emphasis>.<a l:href="#n1" type="note">[1]</a> Дальше<a l:href="#n2" type="note"><sup>2</sup></a>.</p>
<p>См. <a l:href="#two">вторую главу</a> и <a l:href="https://example.org/a?b=1&amp;c=2">адрес</a>, <a l:href="#lost">пропажу</a>.</p>
<subtitle>* * *</subtitle>
<cite><p>Запись в журнале.</p><text-author>Смотритель</text-author></cite>
<poem><title><p>Песня</p></title><stanza><v>Гори, гори, огонь,</v><v>Над тёмною водой.</v></stanza><stanza><v>Плыви, корабль, домой.</v></stanza><text-author>Матросы</text-author><date>1901</date></poem>
<image l:href="#map.png" alt="карта берега"/>
<empty-line/>
<p>После карты.</p>
<table><tr><th>День</th><th>Ветер</th></tr><tr><td>1</td><td>северный</td></tr></table>
</section>
<section id="two"><title><p>Часть вторая.</p></title><section><title><p>Утро</p></title><p>Туман ушёл.</p></section><section><p>Без заглавия.</p></section><section><title><p>День</p></title><p id="here">Корабль пришёл.</p></section></section>
</body>
<body name="notes"><title><p>Примечания</p></title>
<section id="n1"><title><p>1</p></title><p>О лестнице маяка.</p><p>Она крутая.</p></section>
<section id="n2"><title><p>2</p></title><p>О дороге.</p></section></body>
<binary id="map.png" content-type="image/png">iVBORw0KGgo=</binary>
</FictionBook>"##;

fn opened(bytes: &[u8]) -> Box<dyn Book> { formats::book(bytes.to_vec(), None, false, 32 << 20).unwrap_or_else(|why| panic!("{}", why)) }
fn lines_of(book: &dyn Book, chapter: usize) -> Vec<String> { book.chapter(chapter).0.into_iter().map(|block| format!("{}{}{:?}{}{}: {}", if block.gap { "| " } else { "" }, if block.indent { "> " } else { "" }, block.look, if block.inset > 0 { format!(" {}", block.inset) } else { String::new() }, if block.aside { " aside" } else { "" }, block.text)).collect() }
// The words of a block with a tone.
fn toned(block: &Block, tone: impl Fn(Tone) -> bool) -> Vec<String> { block.spans.iter().filter(|span| tone(span.tone)).map(|span| block.text.chars().skip(span.from).take(span.to - span.from).collect()).collect() }

#[test]
fn a_fictionbook_is_a_book() {
    let book = opened(LIGHTHOUSE.as_bytes());
    assert_eq!((book.format(), book.charset(), book.lines(), book.damaged()), ("FB2", Charset::Utf8, Lines::Nothing, 0));
    assert_eq!(book.name(), "Огонь & туман — Анна П. Маякова, Кит");
    assert_eq!(lines_of(&*book, 0), ["Subtitle: Анна П. Маякова, Кит", "| Title: Огонь & туман", "| Subtitle: Берег, 2", "| Subtitle: Translated by Проба", "| Subtitle: 2026", "| > Text: О смотрителе маяка.", "> Text: И о корабле."]);
    assert_eq!(lines_of(&*book, 1), ["| Title: Огонь и туман", "| Text aside: Свет виден дальше, чем слышен колокол.", "Author aside: Из журнала"]);
    assert_eq!(lines_of(&*book, 2), [
        "| Title: Глава первая", "Title: Вечер", "| > Text: Смотритель поднимался медленно, очень медленно.[1] Дальше[2].", "> Text: См. вторую главу и адрес, пропажу.", "| Subtitle: * * *",
        "| > Text 1: Запись в журнале.", "Author 1: Смотритель", "| Subtitle 2: Песня", "| Verse 2: Гори, гори, огонь,", "Verse 2: Над тёмною водой.", "| Verse 2: Плыви, корабль, домой.", "| Author 2: Матросы", "Author 2: 1901",
        "| Picture: [picture: карта берега]", "| > Text: После карты.", "| Text: День │ Ветер", "Text: 1 │ северный",
    ]);
    // A title right under another begins no page of its own, and a section without one goes on after an empty line.
    assert_eq!(lines_of(&*book, 3), ["| Title: Часть вторая.", "| Title: Утро", "| > Text: Туман ушёл.", "| > Text: Без заглавия."]);
    assert_eq!(lines_of(&*book, 4), ["| Title: День", "| > Text: Корабль пришёл."]);
    assert_eq!(lines_of(&*book, 5), ["| Title: Примечания", "| Text: 1", "| > Text: О лестнице маяка.", "> Text: Она крутая.", "| Text: 2", "| > Text: О дороге."]);
    assert_eq!((book.chapters(), (0..6).any(|chapter| book.joined(chapter))), (6, false));
    let contents: Vec<(usize, &str, usize)> = book.contents().iter().map(|entry| (entry.depth, entry.title.as_str(), entry.place.chapter)).collect();
    assert_eq!(contents, [(0, "Огонь & туман", 0), (0, "Огонь и туман", 1), (0, "Глава первая. Вечер", 2), (0, "Часть вторая.", 3), (1, "Утро", 3), (1, "День", 4), (0, "Примечания", 5)]);
    let (blocks, length) = book.chapter(3);
    assert_eq!((blocks[1].at, book.contents()[4].place), ("Часть вторая.".chars().count() + 1, Place { chapter: 3, at: blocks[1].at }));
    assert_eq!(length, blocks.iter().map(|block| block.text.chars().count() + 1).sum::<usize>());
}

#[test]
fn tones_and_links_of_a_book() {
    let book = opened(LIGHTHOUSE.as_bytes());
    let (blocks, _) = book.chapter(2);
    assert_eq!(toned(&blocks[2], |tone| tone == Tone::Emphasis), ["медленно, очень медленно"]);
    assert_eq!(toned(&blocks[2], |tone| tone == Tone::Strong), ["очень"]);
    let links = |block: &Block| -> Vec<usize> { block.spans.iter().filter_map(|span| match span.tone { Tone::Link(link) => Some(link), _ => None }).collect() };
    assert_eq!(toned(&blocks[2], |tone| matches!(tone, Tone::Link(_))), ["[1]", "[2]"]);
    let note = |link| match book.follow(link) { Target::Note(blocks, place) => (blocks.iter().map(|block| block.text.clone()).collect::<Vec<_>>().join("/"), place.chapter), other => panic!("{:?}", other) };
    assert_eq!(note(links(&blocks[2])[0]), (String::from("1/О лестнице маяка./Она крутая."), 5));
    assert_eq!(note(links(&blocks[2])[1]), (String::from("2/О дороге."), 5));
    let to = links(&blocks[3]);
    assert_eq!(book.follow(to[0]), Target::Place(Place { chapter: 3, at: 0 }));
    assert_eq!(book.follow(to[1]), Target::Outside(String::from("https://example.org/a?b=1&c=2")));
    assert_eq!(book.follow(to[2]), Target::Nowhere);
    let picture = blocks.iter().find(|block| block.look == Look::Picture).expect("a picture");
    assert_eq!(book.follow(links(picture)[0]), Target::Picture);
    assert_eq!(book.follow(usize::MAX / 2), Target::Nowhere);
    // What is emphasised is found in the lines too, the innermost tone last.
    let laid = Laid::new(&blocks, 0, 60, 0, &Hyphens::new());
    let at = blocks[2].text.chars().position(|ch| ch == 'ч').expect("the word");
    assert_eq!(laid.blocks[2].tones(at).collect::<Vec<_>>(), [Tone::Emphasis, Tone::Strong]);
}

#[test]
fn titles_verse_and_epigraphs_are_set() {
    let hyphens = Hyphens::new();
    let set = |block: Block, width| { let laid = Laid::new(&[block], 0, width, 0, &hyphens); laid.lines.iter().map(|line| format!("{}{}", " ".repeat(line.indent), laid.shown(line).map(|ch| ch.1).chain(line.hyphen.then_some('-')).collect::<String>())).collect::<Vec<_>>() };
    let block = |look, text: &str| Block { look, text: String::from(text), ..Block::default() };
    assert_eq!(set(block(Look::Title, "Глава"), 25), ["          Глава"]);
    assert_eq!(set(block(Look::Title, "О необыкновенном путешествии"), 24), ["    О необыкновенном", "      путешествии"]);
    assert_eq!(set(Block { inset: 2, ..block(Look::Verse, "Над тёмною водой огни горели долго") }, 28), ["      Над тёмною водой огни", "         горели долго"]);
    assert_eq!(set(Block { aside: true, ..block(Look::Author, "Из журнала") }, 40), ["                              Из журнала"]);
    assert_eq!(set(Block { aside: true, ..block(Look::Text, "Свет виден дальше, чем слышен колокол.") }, 42), ["              Свет виден дальше, чем слы-", "              шен колокол."]);
    // On a page as narrow as a word nothing is set in, and all is there.
    for width in 1..14 {
        for look in [Look::Text, Look::Title, Look::Subtitle, Look::Verse, Look::Author, Look::Picture] {
            let lines = set(Block { inset: 9, aside: true, indent: true, ..block(look, "Свет виден далеко") }, width);
            assert_eq!(lines.concat().replace([' ', '-'], ""), "Светвидендалеко", "{:?} {}", look, width);
            assert!(lines.iter().all(|line| line.chars().count() <= width));
        }
    }
}

#[test]
fn a_book_in_other_encodings_and_archives() {
    let blocks = opened(LIGHTHOUSE.as_bytes()).chapter(4);
    for (charset, name) in [(Charset::Windows1251, "windows-1251"), (Charset::Koi8R, "koi8-r"), (Charset::Cp866, "cp866"), (Charset::Windows1251, "utf-8"), (Charset::Utf16Le, "utf-16"), (Charset::Utf16Be, "UTF-16")] {
        let text = LIGHTHOUSE.replace("encoding=\"utf-8\"", &format!("encoding=\"{}\"", name));
        let mut book = opened(&encoded(&text, charset));
        assert_eq!((book.format(), book.charset()), ("FB2", charset), "{}", name);
        assert_eq!(book.chapter(4), blocks, "{}", name);
        // Another encoding chosen by hand, and the first again.
        book.again(Some(Charset::Koi8R), false);
        assert_eq!(book.chapter(4) == blocks, charset == Charset::Koi8R || charset.unit() == 2);
        book.again(None, false);
        assert_eq!((book.charset(), book.chapter(4) == blocks), (charset, true));
    }
    // One that says another encoding than it is in is told by its bytes.
    assert_eq!(opened(LIGHTHOUSE.replace("encoding=\"utf-8\"", "encoding=\"windows-1251\"").as_bytes()).charset(), Charset::Utf8);
    let bytes = LIGHTHOUSE.as_bytes();
    for name in [&b"book.fb2"[..], b"dir/Book.FB2", b"\xAE\xA3\xAE\xAD\xEC.fb2", b"a:b\\c.fb2"] {
        let archive = stored(&[(b"readme.txt", b"no"), (name, bytes)]);
        assert_eq!(opened(&archive).chapter(4), blocks, "{:?}", name);
    }
    let refused = |bytes: &[u8]| formats::book(bytes.to_vec(), None, false, 1 << 20).err().expect("refused");
    assert_eq!(refused(&stored(&[(b"readme.txt", b"no")])), "an archive without a book that can be read");
    assert_eq!(refused(&stored(&[(b"a.fb2", b"no")])), "the archive's book is not FB2");
    assert_eq!(refused(b"PK\x03\x04 and nothing else"), "the archive cannot be read: Malformed");
    assert_eq!(refused(&stored(&[(b"a.fb2", &vec![b' '; 2 << 20])])), "the book in the archive is larger than 1 MB");
}

// A ZIP archive of files as they are.
fn stored(files: &[(&[u8], &[u8])]) -> Vec<u8> {
    let (mut out, mut directory) = (Vec::new(), Vec::new());
    for (name, bytes) in files {
        let at = out.len() as u32;
        let mut same = vec![20, 0, 0, 0, 0, 0, 0, 0, 0, 0];
        same.extend(zip::crc32_update(0, bytes).to_le_bytes());
        for size in [bytes.len(), bytes.len()] { same.extend((size as u32).to_le_bytes()); }
        same.extend((name.len() as u16).to_le_bytes());
        same.extend([0, 0]);
        out.extend(b"PK\x03\x04"); out.extend(&same); out.extend(*name); out.extend(*bytes);
        directory.extend(b"PK\x01\x02\x14\x00"); directory.extend(&same); directory.extend([0; 10]); directory.extend(at.to_le_bytes()); directory.extend(*name);
    }
    let at = out.len() as u32;
    out.extend(&directory);
    out.extend(b"PK\x05\x06\0\0\0\0");
    for _ in 0..2 { out.extend((files.len() as u16).to_le_bytes()); }
    out.extend((directory.len() as u32).to_le_bytes()); out.extend(at.to_le_bytes()); out.extend([0, 0]);
    out
}

// What must hold of any book, however damaged: places in order, links and contents within it, tones within the text.
fn is_whole(book: &dyn Book) -> usize {
    assert!(book.chapters() > 0);
    let mut characters = 0;
    let mut lengths = Vec::new();
    for chapter in 0..book.chapters() {
        let (blocks, length) = book.chapter(chapter);
        let mut at = 0;
        for block in &blocks {
            let count = block.text.chars().count();
            assert!(block.at >= at && count > 0 && !block.text.contains(['\n', '\0', '\u{202E}']), "{} {:?} {:?}", at, block, blocks.iter().take_while(|one| *one != block).last());
            assert!(block.spans.iter().all(|span: &Span| span.from < span.to && span.to <= count), "{:?}", block);
            at = block.at + count;
            characters += count;
            for span in &block.spans { if let Tone::Link(link) = span.tone { if let Target::Place(place) | Target::Note(_, place) = book.follow(link) { assert!(place.chapter < book.chapters()); } } }
        }
        for block in blocks.iter().filter(|block| block.picture.is_some()) { assert!(block.look == Look::Picture && matches!(block.spans[0].tone, Tone::Link(link) if book.follow(link) == Target::Picture && book.picture(link).is_some())); }
        assert!(length >= at);
        lengths.push(length);
    }
    for entry in book.contents() { assert!(entry.place.at <= lengths[entry.place.chapter] && !entry.title.is_empty(), "{:?}", entry); }
    characters
}

#[test]
fn a_long_chapter_goes_on_as_others() {
    let paragraph = format!("<p>{}</p>", "слово и дело ".repeat(20));
    let long = |inner: &str| format!("<FictionBook><body><section><title><p>Всё</p></title><p id='a'>Начало</p>{}<p id='z'>Конец</p></section></body></FictionBook>", inner);
    let text = |book: &dyn Book| -> String { (0..book.chapters()).flat_map(|chapter| book.chapter(chapter).0).map(|block| block.text.replace(' ', "")).collect() };
    // By paragraphs; in one paragraph with a tone all through; in a section of data; in verse.
    let whole = "словоидело".repeat(20);
    for (inner, most) in [
        (paragraph.repeat(1000), 1000), (format!("<p><emphasis>{}</emphasis></p>", "слово и дело ".repeat(20_000)), 1000), (format!("<p><![CDATA[{}]]></p>", "слово и дело ".repeat(20_000)), 1000),
        (format!("<poem><stanza>{}</stanza></poem>", paragraph.replace("p>", "v>").repeat(1000)), 1000),
    ] {
        let book = opened(long(&inner).as_bytes());
        assert_eq!(book.damaged(), 0);
        is_whole(&*book);
        assert_eq!(text(&*book), format!("ВсёНачало{}Конец", whole.repeat(most)));
        assert!(book.chapters() > 5 && (1..book.chapters()).all(|chapter| book.joined(chapter)) && (0..book.chapters()).all(|chapter| book.weight(chapter) < 80 * 1024), "{}", book.chapters());
        // A tone, and how the text is set, go on where the paragraph was cut.
        let (first, second) = (book.chapter(1).0, book.chapter(2).0);
        let (last, next) = (first.last().expect("text"), &second[0]);
        assert_eq!((last.look, last.inset), (next.look, next.inset));
        if inner.contains("emphasis") { assert_eq!((next.spans[0].from, next.spans[0].tone, next.indent, next.gap), (0, Tone::Emphasis, false, false)); }
    }
}

#[test]
fn a_book_that_is_not_well_formed_is_read_as_far_as_it_goes() {
    let text = |document: &str| -> Vec<String> { let book = opened(document.as_bytes()); is_whole(&*book); (0..book.chapters()).flat_map(|chapter| lines_of(&*book, chapter)).collect() };
    // Paragraphs without an end, text in none, unknown elements, a tone that ends after its paragraph, an end too many.
    assert_eq!(text("<FictionBook><body><section><p>Один<p>Два</section>три<foo>четыре</foo><p><strong>пять</p> шесть</strong><p>семь"), ["| > Text: Один", "> Text: Два", "| > Text: тричетыре", "> Text: пять", "> Text: шесть", "> Text: семь"]);
    // A description never ended is not the book's end.
    assert_eq!(text("<FictionBook><description><title-info><book-title>Имя<body><p>Текст</p></body>"), ["| Title: Имя", "> Text: Текст"]);
    assert_eq!(text("<FictionBook>"), [""; 0]);
    assert_eq!(text("<FictionBook><body><section/><section><title/><p/><p> </p></section></body></FictionBook>"), [""; 0]);
    assert_eq!(text("<x:FictionBook><x:body><x:p>С приставкой&#x202E;&#0;</x:p></x:body></x:FictionBook>"), ["> Text: С приставкой"]);
    // Elements within one another past any book's depth.
    let deep = format!("<FictionBook><body>{}<p>Глубоко</p>{}<p>Мелко</p></body></FictionBook>", "<section>".repeat(5000), "</section>".repeat(5000));
    assert_eq!(text(&deep), ["| > Text: Глубоко", "| > Text: Мелко"]);
    // An empty book has a page, and nothing on it moves.
    let (book, mut pager) = (opened(b"<FictionBook>"), Pager::new());
    pager.set(&*book, Setting { width: 40, rows: 10, columns: 1, size: 0 });
    assert!(!pager.next(&*book) && !pager.previous(&*book) && !pager.scroll(&*book, 5) && pager.thousandths(&*book) == 1000);
    pager.end(&*book);
    // The first chapter with nothing in it is passed over.
    let book = opened(b"<FictionBook><body><title/></body><body><p>Text</p></body></FictionBook>");
    pager.set(&*book, Setting { width: 40, rows: 10, columns: 1, size: 0 });
    pager.go(&*book, Place::default());
    assert_eq!(pager.page(&*book).columns[0].len(), 1);
}

fn image(name: &str) -> Vec<u8> { std::fs::read(format!("tests/data/images/{name}")).unwrap() }
// As a file has it: in lines of 76 letters.
fn base64(bytes: &[u8]) -> String {
    let letters = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for (i, three) in bytes.chunks(3).enumerate() {
        if i > 0 && i % 19 == 0 { out.push_str("\r\n"); }
        let bits = three.iter().fold(0usize, |bits, &b| bits << 8 | b as usize) << (8 * (3 - three.len()));
        for letter in 0..4 { out.push(if letter > three.len() { '=' } else { letters[bits >> (18 - 6 * letter) & 63] as char }); }
    }
    out
}
fn binary(id: &str, bytes: &[u8]) -> String { format!("<binary content-type='image/x' id='{id}'>\n{}\n</binary>", base64(bytes)) }
// The beginning of a PNG file of a size.
fn png_of(width: u32, height: u32) -> Vec<u8> { [&b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR"[..], &width.to_be_bytes(), &height.to_be_bytes()].concat() }
fn pictures_of(book: &dyn Book) -> Vec<usize> { (0..book.chapters()).flat_map(|chapter| book.chapter(chapter).0).filter(|block| block.picture.is_some()).map(|block| match block.spans[0].tone { Tone::Link(link) => link, _ => unreachable!() }).collect() }

// A book of our own with a cover and pictures between its words, in a paragraph alone and among its words.
fn pictured() -> String {
    format!("<FictionBook xmlns:l='x'><description><title-info><book-title>Маяк</book-title><coverpage><image l:href='#cover'/></coverpage></title-info></description><body><section><title><p><image l:href='#mark'/></p><p>Глава</p></title><p>До карты.</p><image l:href='#map' title='Карта берега'/><p> <image l:href='#mark'/> </p><p>Слово <image l:href='#mark'/> внутри.</p><image l:href='#gone'/><image l:href='#film'/><image/><image l:href='https://example.org/a.png'/><p>После.</p></section></body>{}{}{}{}</FictionBook>",
        binary("map", &image("big.png")), binary("cover", &image("big.jpg")), binary("mark", &image("halves.png")), binary("film", b"GIF89a\x10\0\x10\0"))
}

#[test]
fn a_books_pictures_are_found_and_read() {
    let book = opened(pictured().as_bytes());
    assert_eq!(lines_of(&*book, 0), ["Picture: [picture]", "| Title: Маяк"]);
    assert_eq!(lines_of(&*book, 1), ["| Picture: [picture]", "Title: Глава", "| > Text: До карты.", "| Picture: [picture: Карта берега]", "| > Picture: [picture]", "> Text: Слово [picture] внутри.", "| Picture: [picture]", "| Picture: [picture]", "| Picture: [picture]", "| Picture: [picture]", "| > Text: После."]);
    let sizes: Vec<_> = (0..2).flat_map(|chapter| book.chapter(chapter).0).filter(|block| block.look == Look::Picture).map(|block| block.picture).collect();
    assert_eq!(sizes, [Some((160, 96)), Some((64, 40)), Some((160, 96)), Some((64, 40)), None, Some((16, 16)), None, None]);
    let links = pictures_of(&*book);
    for (&link, name) in links.iter().zip(["big.jpg", "halves.png", "big.png", "halves.png"]) { assert!(book.picture(link) == Some(image(name)), "{name}"); }
    // One among words, and those that are not there or are of another kind.
    let follow = |block: &Block| match block.spans[0].tone { Tone::Link(link) => (book.follow(link), book.picture(link).map(|file| file.len())), _ => unreachable!() };
    let blocks = book.chapter(1).0;
    assert_eq!((follow(&blocks[5]), follow(&blocks[6]), follow(&blocks[7])), ((Target::Picture, Some(image("halves.png").len())), (Target::Nowhere, None), (Target::Picture, Some(10))));
    assert_eq!((follow(&blocks[8]), follow(&blocks[9])), ((Target::Nowhere, None), (Target::Nowhere, None)));
    // The characters of a chapter are as many whether it is read or gone through: its contents are in their places.
    assert_eq!(book.contents().iter().map(|entry| (entry.title.as_str(), entry.place)).collect::<Vec<_>>(), [("Маяк", Place { chapter: 0, at: 0 }), ("Глава", Place { chapter: 1, at: 0 })]);
    // Each is read once for a size, and the oldest is let go.
    let mut pictures = Pictures::new(0xFF_FFFF);
    let (cover, mark) = (links[0], links[1]);
    let read = pictures.read(&*book, cover, (80, 80), 0).as_ref().unwrap();
    assert_eq!((read.kind, read.stored, (read.width, read.height), read.dots.len()), ("JPEG", (160, 96), (80, 48), 80 * 48));
    assert!(pictures.get(cover, (80, 80)).is_some() && pictures.get(cover, (80, 81)).is_none() && pictures.get(mark, (80, 80)).is_none());
    assert_eq!(pictures.read(&*book, 0, (8, 8), 0).as_ref().err(), Some(&"it is not in the book"));
    pictures.read(&*book, mark, (2048, 1024), 0).as_ref().unwrap();
    assert!(pictures.get(cover, (80, 80)).is_none() && pictures.get(mark, (2048, 1024)).is_some());
    pictures.read(&*book, cover, (80, 80), 0).as_ref().unwrap();
    assert!(pictures.get(mark, (2048, 1024)).is_some(), "what it has of dots counts, not what it might");
}

#[test]
fn pictures_are_laid_out_with_their_words() {
    // Never larger than its pixels, in the shape it has, a cell at least.
    for (size, cols, rows, wanted) in [((600, 800), 76, 46, (69, 46)), ((600, 800), 40, 46, (39, 26)), ((160, 96), 76, 46, (20, 6)), ((120, 40), 76, 46, (15, 3)), ((600, 8), 76, 46, (75, 1)), ((3, 2), 76, 46, (1, 1)), ((8, 4000), 76, 46, (1, 46)), ((4096, 1), 10, 1, (10, 1)), ((16, 16), 76, 46, (2, 1))] {
        assert_eq!(cells(size, (8, 16), cols, rows), wanted, "{size:?} {cols} {rows}");
    }
    // In cells of two dots across and down, whose picture's pixels are as many.
    assert_eq!((cells((900, 500), (2, 4), 80, 24), cells((60, 40), (2, 4), 80, 24)), ((79, 22), (30, 10)));
    let hyphens = Hyphens::new();
    let block = |text: &str| Block { text: text.into(), at: 100, gap: true, look: Look::Picture, picture: Some((160, 96)), ..Block::default() };
    let laid = Laid::new(&[block("[picture: Карта берега]"), Block { text: "После.".into(), at: 130, ..Block::default() }], 136, 40, 20, &hyphens);
    let shape: Vec<_> = laid.lines.iter().map(|line| (line.kind, line.from, line.to, line.at, line.indent)).collect();
    assert_eq!(shape[..3], [(Kind::Blank, 0, 0, 100, 0), (Kind::Picture, 0, 6, 100, 10), (Kind::Picture, 1, 6, 100, 10)]);
    assert_eq!(shape[7..], [(Kind::Text, 10, 22, 110, 14), (Kind::Text, 0, 6, 130, 0)]);
    assert_eq!((laid.shown(&laid.lines[7]).map(|c| c.1).collect::<String>(), laid.blocks[0].picture), ("Карта берега".into(), Some((20, 6))));
    assert_eq!([100, 105, 110, 115, 130].map(|at| laid.line_of(at)), [1, 1, 7, 7, 8]);
    // Without words it has no line of text; where pictures are not shown, or its size is not known, it is named.
    assert!(Laid::new(&[block("[picture]")], 109, 40, 20, &hyphens).lines[1..].iter().all(|line| line.kind == Kind::Picture));
    for (block, rows) in [(block("[picture]"), 0), (Block { picture: None, ..block("[picture]") }, 20)] {
        let laid = Laid::new(&[block], 109, 40, rows, &hyphens);
        assert_eq!((laid.lines.len(), laid.shown(&laid.lines[1]).map(|c| c.1).collect::<String>()), (2, "[picture]".into()));
    }
    // It and its words fit on a page, however low.
    for rows in 1..30 { assert!(Laid::new(&[Block { gap: false, picture: Some((600, 2000)), ..block("[picture: Башня]") }], 116, 40, rows, &hyphens).lines.len() <= rows.max(2), "{rows}"); }
}

#[test]
fn a_picture_is_not_parted_and_nothing_is_passed_over() {
    let mut seed = 0x9E37_79B9_7F4A_7C15u64;
    let mut random = move |below: usize| { seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17; (seed >> 11) as usize % below.max(1) };
    let mut parted = 0;
    for _ in 0..60 {
        let sizes: Vec<(u32, u32)> = (0..6).map(|_| (1 + random(900) as u32, 1 + random(900) as u32)).collect();
        let body: String = (0..40).map(|i| match random(4) {
            0 => format!("<image l:href='#p{}'{}/>", random(6), if random(2) == 0 { " alt='Рисунок к главе'" } else { "" }),
            1 if i % 9 == 0 => format!("</section><section><title><p>Глава {i}</p></title>"),
            n => format!("<p>{}</p>", "Свет виден с моря далеко. ".repeat(n * 3)),
        }).collect();
        let binaries: String = sizes.iter().enumerate().map(|(i, &(w, h))| binary(&format!("p{i}"), &png_of(w, h))).collect();
        let book = opened(format!("<FictionBook><body><section>{body}</section></body>{binaries}</FictionBook>").as_bytes());
        let setting = Setting { width: 10 + random(80), rows: 1 + random(50), columns: 1 + random(2), size: 0 };
        let mut pager = Pager::new();
        pager.set(&*book, setting);
        let (mut read, mut tops) = (Vec::new(), vec![pager.place()]);
        loop {
            let page = pager.page(&*book);
            for column in &page.columns {
                let lines: Vec<_> = column.iter().map(|&spot| (spot, pager.line(&*book, spot).unwrap())).collect();
                assert!(lines.len() <= setting.rows);
                // A picture that begins or ends in a column is whole in it.
                for (i, (_, line)) in lines.iter().enumerate().filter(|(_, (_, line))| line.kind == Kind::Picture) {
                    assert!(i >= line.from && i - line.from + line.to <= lines.len(), "{setting:?} {i} {line:?} of {}", lines.len());
                }
                read.extend(column.iter().copied());
            }
            parted += page.columns.iter().rev().skip(1).any(|column| column.len() < setting.rows) as usize;
            if !pager.next(&*book) { break; }
            tops.push(pager.place());
        }
        let all: Vec<Spot> = (0..book.chapters()).flat_map(|chapter| { let laid = pager.chapter(&*book, chapter); laid.lines.iter().enumerate().filter(|(_, line)| line.kind != Kind::Blank).map(|(line, _)| Spot { chapter, line }).collect::<Vec<_>>() }).collect();
        read.retain(|&spot| pager.line(&*book, spot).unwrap().kind != Kind::Blank);
        assert_eq!(read, all, "each line once, in order");
        // From the end back with no pages remembered: each page goes on to the one it was left from.
        pager.end(&*book);
        assert!(pager.page(&*book).next.is_none());
        loop {
            let was = pager.page(&*book).columns[0][0];
            if !pager.previous(&*book) { break; }
            let page = pager.page(&*book);
            let first = page.columns[0][0];
            let blank = |from: Spot| from.chapter == was.chapter && (from.line..was.line).all(|line| pager.line(&*book, Spot { line, ..was }).unwrap().kind == Kind::Blank);
            assert!(first < was && page.next.is_none_or(blank), "{setting:?}: {first:?} {:?} {was:?}", page.next);
        }
        assert_eq!(pager.place(), Place::default());
        // Shown when it is asked for, wherever it is.
        for &spot in all.iter().step_by(7) {
            let place = Place { chapter: spot.chapter, at: pager.line(&*book, spot).unwrap().at };
            pager.show(&*book, place);
            assert!(pager.shows(&*book, place), "{setting:?} {place:?}");
        }
    }
    assert!(parted > 40, "{parted}");
}

#[test]
fn mutated_books_are_read_without_a_crash() {
    let mut seed = 0x9E37_79B9_7F4A_7C15u64;
    let mut random = move |below: usize| { seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17; (seed >> 11) as usize % below.max(1) };
    let long = LIGHTHOUSE.replace("<p>После карты.</p>", &"<p>После карты <emphasis>долго</emphasis>.</p>".repeat(1500));
    let archive = stored(&[(b"book.fb2", LIGHTHOUSE.as_bytes())]);
    let pictured = pictured();
    let mut fb2 = 0;
    for round in 0..6000 {
        let from: &[u8] = match round % 30 { 0 => long.as_bytes(), 1..=5 => &archive, 6..=11 => pictured.as_bytes(), _ => LIGHTHOUSE.as_bytes() };
        let mut bytes = from.to_vec();
        for _ in 0..random(8) + 1 {
            let at = random(bytes.len());
            match random(6) {
                0 => bytes[at] = random(256) as u8,
                1 => bytes[at] = b"<>&;'\"/![]="[random(11)],
                2 => bytes.truncate(at.max(20)),
                3 => { let end = (at + random(60)).min(bytes.len()); bytes.drain(at..end); if bytes.is_empty() { bytes.push(b'<'); } }
                // A tag put where it does not belong.
                4 => { let tag: &[u8] = [&b"<section>"[..], b"</section>", b"<title>", b"</title>", b"</p>", b"<p>", b"<body>", b"</body>", b"<poem>", b"<a href='#n1'>", b"<image/>", b"<![CDATA["][random(12)]; bytes.splice(at..at, tag.iter().copied()); }
                _ => { let end = (at + random(200)).min(bytes.len()); let part = bytes[at..end].to_vec(); let to = random(bytes.len()); bytes.splice(to..to, part); }
            }
        }
        let Ok(book) = formats::book(bytes, None, false, 1 << 20) else { continue };
        is_whole(&*book);
        fb2 += (book.format() == "FB2") as usize;
        if round % 10 == 0 {
            let mut pager = Pager::new();
            pager.set(&*book, Setting { width: 30 + random(50), rows: 5 + random(30), columns: 1 + random(2), size: 0 });
            for link in pictures_of(&*book) { let _ = Pictures::new(0xFF_FFFF).read(&*book, link, (1 + random(200), 1 + random(200)), 0); }
            let mut pages = 1;
            while pager.next(&*book) { pages += 1; assert!(pages < 20_000); }
            pager.go_thousandths(&*book, random(1001));
            let _ = find::find(&*book, "маяка", pager.place(), random(2) == 0);
        }
    }
    assert!(fb2 > 4000, "{}", fb2);
}

const CONTAINER: &str = r#"<?xml version="1.0"?><container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles><rootfile full-path="OEBPS/package.opf" media-type="application/oebps-package+xml"/></rootfiles></container>"#;

// An EPUB file: `metadata` and `spine` of its package, whose list has every file given, by its name for an id.
fn epub(metadata: &str, spine: &[&str], files: &[(&str, &[u8])]) -> Vec<u8> {
    let kind = |name: &str| match name.rsplit('.').next().unwrap() { "xhtml" => "application/xhtml+xml", "css" => "text/css", "ncx" => "application/x-dtbncx+xml", "png" => "image/png", "jpg" => "image/jpeg", _ => "application/octet-stream" };
    let items: String = files.iter().filter(|file| !file.0.starts_with("META-INF")).map(|(name, _)| format!("<item id='{name}' href='{}' media-type='{}'{}/>", name.replace(' ', "%20"), kind(name), if *name == "nav.xhtml" { " properties='nav'" } else { "" })).collect();
    let spine: String = spine.iter().map(|name| format!("<itemref idref='{name}'/>")).collect();
    let package = format!("<?xml version='1.0' encoding='utf-8'?><package xmlns='http://www.idpf.org/2007/opf' version='3.0'><metadata xmlns:dc='http://purl.org/dc/elements/1.1/' xmlns:opf='http://www.idpf.org/2007/opf'>{metadata}</metadata><manifest>{items}</manifest><spine>{spine}</spine></package>");
    let names: Vec<String> = files.iter().map(|(name, _)| if name.starts_with("META-INF") { name.to_string() } else { format!("OEBPS/{name}") }).collect();
    let mut all: Vec<(&[u8], &[u8])> = vec![(b"mimetype", b"application/epub+zip"), (b"META-INF/container.xml", CONTAINER.as_bytes()), (b"OEBPS/package.opf", package.as_bytes())];
    all.extend(names.iter().zip(files).map(|(name, file)| (name.as_bytes(), file.1)));
    stored(&all)
}
fn xhtml(head: &str, body: &str) -> String { format!("<?xml version='1.0' encoding='utf-8'?><!DOCTYPE html><html xmlns='http://www.w3.org/1999/xhtml' xmlns:epub='http://www.idpf.org/2007/ops'><head><title>Не видно</title>{head}</head><body>{body}</body></html>") }
// A book of one document without a page of its own, and the lines of that document.
fn document(head: &str, body: &str) -> Box<dyn Book> { opened(&epub("", &["a.xhtml"], &[("a.xhtml", xhtml(head, body).as_bytes())])) }
fn body(body: &str) -> Vec<String> { let book = document("", body); is_whole(&*book); assert_eq!(book.damaged(), 0, "{}", body); lines_of(&*book, 0) }
fn links(block: &Block) -> Vec<usize> { block.spans.iter().filter_map(|span| match span.tone { Tone::Link(link) => Some(link), _ => None }).collect() }
fn note_of(book: &dyn Book, link: usize) -> String { match book.follow(link) { Target::Note(blocks, _) => blocks.iter().map(|block| block.text.clone()).collect::<Vec<_>>().join("/"), other => panic!("{:?}", other) } }

const METADATA: &str = "<dc:title id='t'>Огонь &amp; туман</dc:title><dc:creator id='c1'>Анна Маякова</dc:creator><dc:creator id='c2'>Редактор</dc:creator><dc:creator opf:role='aut'>Кит</dc:creator><dc:contributor id='c3'>Проба</dc:contributor><meta property='role' refines='#c1'>aut</meta><meta refines='#c2' property='role'>edt</meta><meta refines='#c3' property='role'>trl</meta><dc:date>2026-12-24T00:00:00Z</dc:date><dc:description>&lt;p&gt;О &lt;b&gt;маяке&lt;/b&gt;.&lt;/p&gt;&lt;p&gt;И о &lt;a href='x'&gt;корабле&lt;/a&gt;.&lt;/p&gt;</dc:description><meta property='belongs-to-collection' id='s'>Берег</meta><meta refines='#s' property='group-position'>2</meta><meta name='cover' content='images/cover.png'/>";

// The book of these tests: a cover, two documents, notes, a contents of two depths.
fn lighthouse(contents: (&str, &str)) -> Vec<u8> {
    let cover = xhtml("", "<div><svg:svg xmlns:svg='http://www.w3.org/2000/svg' viewBox='0 0 9 9'><svg:title>Обложка</svg:title><svg:image width='9' height='9' xlink:href='images/cover.png'/></svg:svg></div>");
    let one = xhtml("<link rel='stylesheet' href='style/a.css'/>", "<a id='top'></a><h1 id='one'>Глава первая<br/>Вечер</h1><p>Смотритель поднимался.<a epub:type='noteref' href='text/notes%20of.xhtml#n1'>1</a> Дальше<sup><a id='r2' href='text/notes%20of.xhtml#n2'>2</a></sup>.</p><h2 id='sub'>Утро</h2><p id='here'>Туман ушёл, см. <a href='text/two.xhtml#mid'>дальше</a>, <a href='#top'>начало</a>, <a href='https://example.org/?a=1&amp;b=2'>адрес</a>, <a href='lost.xhtml'>пропажу</a>, <a href='images/map.png'>карту</a>.</p>");
    let two = xhtml("<link rel='stylesheet' href='../style/a.css'/>", "<h1 id='two'>Глава вторая</h1><p class='first'>Корабль <span id='mid'/>пришёл.</p><figure><img src='../images/map.png' alt='карта берега'/><figcaption>Берег</figcaption></figure><p>Конец.</p>");
    let notes = xhtml("", "<h2>Примечания</h2><aside epub:type='footnote' id='n1'><p>О лестнице маяка.</p><p>Она крутая.</p></aside><p><a id='n2'/><a href='../one.xhtml#r2'>[2]</a> О <i>дороге</i>.</p><p>Другое.</p>");
    epub(METADATA, &["cover.xhtml", "one.xhtml", "text/two.xhtml", "text/notes of.xhtml"], &[
        ("cover.xhtml", cover.as_bytes()), ("one.xhtml", one.as_bytes()), ("text/two.xhtml", two.as_bytes()), ("text/notes of.xhtml", notes.as_bytes()), (contents.0, contents.1.as_bytes()),
        ("style/a.css", b".first { font-style: italic }"), ("images/cover.png", &png_of(600, 900)), ("images/map.png", &png_of(320, 200)),
    ])
}
const NAV: &str = "<html xmlns:epub='x'><body><nav epub:type='landmarks'><ol><li><a href='one.xhtml'>Начало</a></li></ol></nav><nav epub:type='toc'><h1>Содержание</h1><ol><li><span>Часть <b>первая</b></span><ol><li><a href='one.xhtml'>Глава первая</a></li><li><a href='one.xhtml#sub'>Утро</a></li></ol></li><li><a href='text/two.xhtml#two'>Глава&#160;вторая</a></li><li><a href='text/two.xhtml#mid'>  </a></li><li><a href='http://example.org'>Чужое</a></li><li><a href='text/notes%20of.xhtml'>Примечания</a></li></ol></nav></body></html>";

#[test]
fn an_epub_is_a_book() {
    let bytes = lighthouse(("nav.xhtml", NAV));
    let mut book = opened(&bytes);
    is_whole(&*book);
    assert_eq!((book.format(), book.charset(), book.lines(), book.damaged()), ("EPUB", Charset::Utf8, Lines::Nothing, 0));
    assert_eq!(book.name(), "Огонь & туман — Анна Маякова, Кит");
    // The page of the cover alone is that of the book itself.
    assert_eq!(lines_of(&*book, 0), ["Picture: [picture]", "| Subtitle: Анна Маякова, Кит", "| Title: Огонь & туман", "| Subtitle: Берег, 2", "| Subtitle: Translated by Проба", "| > Text: О маяке.", "> Text: И о корабле."]);
    assert_eq!(book.chapter(0).0[0].picture, Some((600, 900)));
    assert_eq!(lines_of(&*book, 1), ["| Title: Глава первая", "Title: Вечер", "| > Text: Смотритель поднимался.[1] Дальше[2]."]);
    assert_eq!(lines_of(&*book, 2), ["| Title: Утро", "| > Text: Туман ушёл, см. дальше, начало, адрес, пропажу, карту."]);
    assert_eq!(lines_of(&*book, 3), ["| Title: Глава вторая", "| > Text: Корабль пришёл.", "| Picture: [picture: карта берега]", "| Text: Берег", "| > Text: Конец."]);
    assert_eq!(lines_of(&*book, 4), ["| Title: Примечания", "| > Text: О лестнице маяка.", "> Text: Она крутая.", "| > Text: [2] О дороге.", "> Text: Другое."]);
    assert_eq!((book.chapters(), (0..5).any(|chapter| book.joined(chapter))), (5, false));
    let entries = |book: &dyn Book| -> Vec<(usize, String, usize, usize)> { book.contents().iter().map(|entry| (entry.depth, entry.title.clone(), entry.place.chapter, entry.place.at)).collect() };
    let line = |depth, title: &str, chapter| (depth, String::from(title), chapter, 0);
    let expected = [line(0, "Огонь & туман", 0), line(0, "Часть первая", 1), line(1, "Глава первая", 1), line(1, "Утро", 2), line(0, "Глава\u{A0}вторая", 3), line(0, "Примечания", 4)];
    assert_eq!(entries(&*book), expected);
    // The contents of version 2, for a book without the other.
    let ncx = "<ncx><head/><docTitle><text>Имя</text></docTitle><navMap><navPoint><navLabel><text>Часть <!-- --> первая</text></navLabel><navPoint><navLabel><text>Глава первая</text></navLabel><content src='one.xhtml'/></navPoint><navPoint><navLabel><text>Утро</text></navLabel><content src='one.xhtml#sub'/></navPoint></navPoint><navPoint><navLabel><text>Глава&#160;вторая</text></navLabel><content src='text/two.xhtml#two'/></navPoint><navPoint><navLabel><text>Примечания</text></navLabel><content src='text/notes%20of.xhtml'/></navPoint></navMap><pageList><pageTarget><navLabel><text>7</text></navLabel><content src='one.xhtml'/></pageTarget></pageList></ncx>";
    assert_eq!(entries(&*opened(&lighthouse(("toc.ncx", ncx)))), expected);
    // Neither: the titles in the text.
    let titles = entries(&*opened(&lighthouse(("nothing.bin", ""))));
    assert_eq!(titles, [line(0, "Огонь & туман", 0), line(0, "Глава первая. Вечер", 1), line(1, "Утро", 2), line(0, "Глава вторая", 3), line(1, "Примечания", 4)]);
    // The encoding is not chosen by hand.
    let before = book.chapter(1);
    book.again(Some(Charset::Koi8R), true);
    assert_eq!(book.chapter(1), before);
}

#[test]
fn links_and_notes_lead_from_file_to_file() {
    let book = opened(&lighthouse(("nav.xhtml", NAV)));
    let (one, sub, notes) = (book.chapter(1).0, book.chapter(2).0, book.chapter(4).0);
    assert_eq!(toned(&one[2], |tone| matches!(tone, Tone::Link(_))), ["[1]", "[2]"]);
    assert_eq!(links(&one[2]).into_iter().map(|link| note_of(&*book, link)).collect::<Vec<_>>(), ["О лестнице маяка./Она крутая.", "[2] О дороге."]);
    let to = links(&sub[1]);
    assert_eq!(book.follow(to[0]), Target::Place(Place { chapter: 3, at: "Глава вторая Корабль ".chars().count() }));
    // A name before the first title of a file is that title's place.
    assert_eq!(book.follow(to[1]), Target::Place(Place { chapter: 1, at: 0 }));
    assert_eq!(book.follow(to[2]), Target::Outside(String::from("https://example.org/?a=1&b=2")));
    assert_eq!((book.follow(to[3]), book.follow(to[4])), (Target::Nowhere, Target::Picture));
    assert_eq!((book.picture(to[4]), book.picture(to[0])), (Some(png_of(320, 200)), None));
    // Back from a note: into the middle of a paragraph, so no note of its own.
    assert_eq!(book.follow(links(&notes[3])[0]), Target::Place(Place { chapter: 1, at: "Глава первая Вечер Смотритель поднимался.[1] Дальше[".chars().count() - 1 }));
    // What the description links to is outside the book, and a link that is in none is none.
    assert!(book.chapter(0).0.iter().skip(1).all(|block| links(block).is_empty()));
    assert_eq!((book.follow(usize::MAX - 1), book.follow(1 << 40)), (Target::Nowhere, Target::Nowhere));
    // The number of a note may be a title or a paragraph of its own; a chapter's number leads to the chapter; a page's to its place.
    let book = document("<style>.up { vertical-align: super }</style>", "<p>Слово<a class='up' href='#n'><span class='up'>1</span></a>, <a href='#n'>(1)</a>, <a href='#n'>1</a>, <sup><a href='#ch'>2</a></sup>, <a href='#s'>*</a>, <a class='up' href='#n'>3</a></p><div id='n'><h3>1</h3><p>О слове.</p></div><p id='s'>* О знаке.</p><h1 id='ch'>Глава</h1><p>Текст</p>");
    let to = links(&book.chapter(0).0[0]);
    assert_eq!(book.chapter(0).0[0].text, "Слово[1], (1), 1, [2], *, [3]");
    assert_eq!([0, 1, 4, 5].map(|link| note_of(&*book, to[link])), ["1/О слове.", "1/О слове.", "* О знаке.", "1/О слове."]);
    assert!(matches!((book.follow(to[2]), book.follow(to[3])), (Target::Place(Place { chapter: 0, .. }), Target::Place(Place { chapter: 1, at: 0 }))));
    // A note as long as a chapter is shown in part.
    let long = document("", &format!("<p><sup><a href='#n'>1</a></sup></p><div id='n'>{}</div>", "<p>Слово и дело.</p>".repeat(1000)));
    assert!(matches!(long.follow(links(&long.chapter(0).0[0])[0]), Target::Note(blocks, _) if blocks.len() < 500 && blocks[blocks.len() - 1].text.ends_with(" …")));
}

#[test]
fn elements_are_set_as_they_stand_in_print() {
    assert_eq!(body("<p>Один</p><p>\n Два  <span>и</span>\n три </p>Просто<div>текст</div>"), ["> Text: Один", "> Text: Два и три", "> Text: Просто", "> Text: текст"]);
    assert_eq!(body("<blockquote><p>Запись.</p></blockquote><p>Да</p><hr/><p>Нет</p><p>&#160;</p><p>Конец</p>"), ["| > Text 1: Запись.", "| > Text: Да", "| Text: * * *", "| > Text: Нет", "| > Text: Конец"]);
    // Lists within lists, their numbers, and those that have marks of their own.
    assert_eq!(body("<ul><li>Раз</li><li><p>Два</p><p>ещё</p><ol start='3'><li>три<li value='7'>семь</li><li>восемь</li></ol></li><li>• Сам</li></ul>"), ["| Verse: •  Раз", "Verse: •  Два", "Text 1: ещё", "Verse 1: 3. три", "Verse 1: 7. семь", "Verse 1: 8. восемь", "Verse: • Сам"]);
    assert_eq!(body("<nav><ol><li><a href='#x'>Глава</a></li></ol></nav><dl><dt>Слово</dt><dd>что это</dd></dl>"), ["| Text 1: Глава", "| > Text: Слово", "Text 1: что это"]);
    // Verse: lines ended one by one, an empty one between stanzas; long ones are paragraphs.
    assert_eq!(body("<p>Гори, гори, огонь,<br/>Над тёмною водой.<br/><br/>Плыви домой.</p><p>Проза.</p>"), ["Verse: Гори, гори, огонь,", "Verse: Над тёмною водой.", "| Verse: Плыви домой.", "> Text: Проза."]);
    let long = "слово и дело ".repeat(20);
    assert_eq!(body(&format!("<p>{long}<br/>{long}</p>")), [format!("> Text: {}", long.trim()), format!("> Text: {}", long.trim())]);
    // Tables by rows; what a cell holds is on one line.
    assert_eq!(body("<table><caption>Погода</caption><tr><th>День</th><th>Ветер</th></tr><tr><td><p>1</p><p>2</p></td><td>северный<br/>сильный</td></tr></table><p>Да</p>"), ["| Text: Погода", "Text: День │ Ветер", "Text: 1 2 │ северный сильный", "| > Text: Да"]);
    // A program as it is.
    let book = document("", "<pre>\nfn main() {\n\tlet a = 1;\n\n}</pre><p>Да</p>");
    assert_eq!(book.chapter(0).0.iter().map(|block| (block.text.as_str(), block.fixed, block.gap)).collect::<Vec<_>>(), [("fn main() {", true, true), ("        let a = 1;", true, false), ("}", true, true), ("Да", false, true)]);
    // Powers, marks under the line, a formula in words, readings over characters.
    assert_eq!(body("<p>10<sup>6</sup> м<sup>2</sup>, H<sub>2</sub>O, 1<sup>st</sup>, <math alttext='E = mc^2'><mi>E</mi></math>, <ruby>漢<rp>(</rp><rt>кан</rt><rp>)</rp></ruby></p>"), ["> Text: 10^6 м^2, H2O, 1st, E = mc^2, 漢(кан)"]);
    // Scripts, forms, what is hidden, and the numbers of pages in print are not shown.
    assert_eq!(body("<p>Да<script>if (a) { b }</script><span epub:type='pagebreak'>12</span><span hidden=''>x</span><span style='display:none'>y</span><button>z</button></p><svg><text>w</text></svg>"), ["> Text: Да"]);
    // The picture of a letter is that letter; characters by their names of HTML.
    assert_eq!(body("<p><img src='o.png' alt='О'/>днажды &eacute;&nbsp;&hellip; &amp;lt; <![CDATA[<b>&amp;]]></p>"), ["> Text: Однажды é\u{A0}… &lt; <b>&amp;"]);
    // A page of titles is one page, and a title under a picture stays with it.
    let book = document("", "<h1>Том</h1><h2>Глава</h2><p>Да</p><h2>Другая</h2><p>Да</p><h3>Часть</h3><p>Да</p>");
    assert_eq!((0..book.chapters()).map(|chapter| lines_of(&*book, chapter).len()).collect::<Vec<_>>(), [3, 4]);
    // Where a paragraph, an item or a cell was not ended, the next one ends it, as in HTML.
    assert_eq!(lines_of(&*document("", "<p>Один<p>Два<div>Три</div><ul><li>а<li>б</ul><table><tr><td>1<td>2<tr><td>3</table></i>Четыре<br>пять"), 0), ["> Text: Один", "> Text: Два", "> Text: Три", "| Verse: •  а", "Verse: •  б", "| Text: 1 │ 2", "Text: 3", "| Verse: Четыре", "Verse: пять"]);
}

#[test]
fn style_sheets_say_what_a_page_of_cells_can_show() {
    let css = "/* { */ @charset \"utf-8\"; @media print { p { font-weight: bold } } @font-face { font-family: X; src: url(a;b) }
        .slanted, em.no { font-style: italic } em.no{font-style:normal!important} p.mid{text-align:center} div.right P { text-align : right }
        #strong { font: bold 1em/1.2 serif } .struck { text-decoration: line-through } .gone { display: none } .up { vertical-align: 0.4em }
        blockquote > p.in, a:hover, p + p { font-weight: 700 } .a.b { font-weight: bold } .a { font-weight: normal; font-style: oblique } ul.plain { list-style: none } .x { content: \"}\"; font-style: italic }";
    let book = document(&format!("<style type='text/css'>{css}</style>"), "<p class='slanted'>Всё <em class='no'>кроме</em> этого</p><p class='mid'>Посередине</p><div class='right'><div><p>Справа</p></div></div><p id='strong'>Жирно</p><p><span class='struck'>Нет</span> да<span class='gone'>x</span></p><blockquote><p class='in'>В записи</p></blockquote><p class='in'>Вне</p><p class='b a'>Оба</p><p class='a'>Один</p><ul class='plain'><li>Без точки</li></ul><p style='text-align:right; font-style: italic'>Сам</p><p class='x'>Дальше</p><p align='center'>По-старому</p>");
    let (blocks, _) = book.chapter(0);
    let said: Vec<(String, book::Align, Vec<String>, Vec<String>)> = blocks.iter().map(|block| (block.text.clone(), block.align, toned(block, |tone| tone == Tone::Emphasis), toned(block, |tone| tone == Tone::Strong))).collect();
    let is = |text: &str, align, slanted: &[&str], strong: &[&str]| (String::from(text), align, slanted.iter().map(|one| one.to_string()).collect::<Vec<_>>(), strong.iter().map(|one| one.to_string()).collect::<Vec<_>>());
    use book::Align::{Middle, Own, Right};
    assert_eq!(said, [
        is("Всё кроме этого", Own, &["Всё ", " этого"], &[]), is("Посередине", Middle, &[], &[]), is("Справа", Right, &[], &[]), is("Жирно", Own, &[], &["Жирно"]), is("Нет да", Own, &[], &[]),
        is("В записи", Own, &[], &["В записи"]), is("Вне", Own, &[], &[]), is("Оба", Own, &["Оба"], &["Оба"]), is("Один", Own, &["Один"], &[]), is("Без точки", Own, &[], &[]),
        is("Сам", Right, &["Сам"], &[]), is("Дальше", Own, &["Дальше"], &[]), is("По-старому", Middle, &[], &[]),
    ]);
    assert_eq!(toned(&blocks[4], |tone| tone == Tone::Struck), ["Нет"]);
    // A sheet is of the documents that name it, and the one named last says more.
    let page = |links: &str| xhtml(links, "<p class='c'>Слово</p>");
    let link = |name: &str| format!("<link href='{name}' rel='stylesheet' type='text/css'/>");
    let book = opened(&epub("", &["a.xhtml", "b.xhtml", "c.xhtml"], &[("a.xhtml", page(&(link("1.css") + &link("2.css"))).as_bytes()), ("b.xhtml", page(&(link("2.css") + &link("1.css"))).as_bytes()), ("c.xhtml", page("").as_bytes()), ("1.css", b".c{font-style:italic}"), ("2.css", b".c{font-style:normal;font-weight:bold}")]));
    assert_eq!((0..3).map(|chapter| book.chapter(chapter).0[0].spans.iter().map(|span| span.tone).collect::<Vec<_>>()).collect::<Vec<_>>(), [vec![Tone::Strong], vec![Tone::Strong, Tone::Emphasis], vec![]]);
    // On the page: in the middle and at the right, with no word parted.
    let laid = Laid::new(&[Block { text: String::from("Подъезжающий"), align: Middle, ..Block::default() }, Block { text: String::from("Анна"), align: Right, indent: true, ..Block::default() }], 0, 20, 0, &Hyphens::new());
    assert_eq!(laid.lines.iter().map(|line| (line.indent, line.hyphen)).collect::<Vec<_>>(), [(4, false), (16, false)]);
}

#[test]
fn an_epub_is_put_together_from_its_files() {
    // In other encodings, with names of other letters and another case, and places written another way.
    let wide = xhtml("", "<p>Широко</p>").replace("utf-8", "utf-16");
    let old = xhtml("", "<p>По-старому</p>").replace("utf-8", "windows-1251");
    let mut wide_bytes = vec![0xFF, 0xFE];
    wide_bytes.extend(encoded(&wide, Charset::Utf16Le));
    let see = xhtml("", "<p><a href='./x/../%D0%B3%D0%BB%D0%B0%D0%B2%D0%B0.xhtml#%D0%B3'>туда</a> <a href='/OEBPS/OLD.xhtml'>сюда</a> <a href='mailto:a@b'>туда</a></p>");
    let book = opened(&epub("", &["wide.xhtml", "old.xhtml", "lost.xhtml", "глава.xhtml", "see.xhtml", "empty.xhtml"], &[("wide.xhtml", &wide_bytes), ("OLD.xhtml", b"<p>no</p>"), ("old.xhtml", &encoded(&old, Charset::Windows1251)), ("глава.xhtml", xhtml("", "<p>Начало</p><p id='г'>Глава</p>").as_bytes()), ("see.xhtml", see.as_bytes()), ("empty.xhtml", xhtml("", "<div id='e'/>").as_bytes())]));
    is_whole(&*book);
    assert_eq!((0..book.chapters()).flat_map(|chapter| lines_of(&*book, chapter)).collect::<Vec<_>>(), ["> Text: Широко", "> Text: По-старому", "> Text: Начало", "> Text: Глава", "> Text: туда сюда туда"]);
    // One document of the order is not in the list.
    assert_eq!(book.damaged(), 1);
    let to = links(&book.chapter(3).0[0]);
    assert_eq!(book.follow(to[0]), Target::Place(Place { chapter: 2, at: 7 }));
    assert_eq!((book.follow(to[1]), book.follow(to[2])), (Target::Nowhere, Target::Outside(String::from("mailto:a@b"))));
    // Without a container the package is found by its name; without the first file, which says what it is, by the container.
    let bytes = epub("<dc:title>Имя</dc:title>", &["a.xhtml"], &[("a.xhtml", xhtml("", "<p>Да</p>").as_bytes())]);
    let renamed = |from: &[u8], to: &[u8]| { let mut bytes = bytes.clone(); while let Some(at) = bytes.windows(from.len()).position(|part| part == from) { bytes[at..at + to.len()].copy_from_slice(to); } bytes };
    for bytes in [bytes.clone(), renamed(b"META-INF/container.xml", b"META-INF/containe_.xml"), renamed(b"mimetype", b"mimetyp_"), renamed(b"full-path=\"OEBPS/package", b"full-path=\"OEBPS/packagX")] { assert_eq!(opened(&bytes).name(), "Имя"); }
    let refused = |bytes: &[u8]| formats::book(bytes.to_vec(), None, false, 1 << 20).err().expect("refused");
    assert_eq!(refused(&stored(&[(b"mimetype", b"application/epub+zip")])), "an EPUB file without its package");
    assert_eq!(refused(&epub("", &["b.xhtml"], &[])), "an EPUB file without a document that can be read");
    assert_eq!(refused(&epub("", &["a.xhtml"], &[("a.xhtml", &vec![b' '; 9 << 20])])), "a document of the book is larger than 8 MB");
    // Protection is named; fonts turned about are not it, and neither is a word of rights alone.
    let method = |name: &str| format!("<encryption xmlns:enc='x'><enc:EncryptedData><enc:EncryptionMethod Algorithm='{name}'/><KeyInfo><EncryptionMethod Algorithm='rsa'/></KeyInfo><enc:CipherData><enc:CipherReference URI='OEBPS/a.xhtml'/></enc:CipherData></enc:EncryptedData></encryption>");
    let text = xhtml("", "<p>Да</p>");
    let with = |algorithm: &str, name: &str, bytes: &[u8]| epub("", &["a.xhtml"], &[("a.xhtml", text.as_bytes()), ("META-INF/encryption.xml", method(algorithm).as_bytes()), (name, bytes)]);
    for font in ["http://www.idpf.org/2008/embedding", "http://ns.adobe.com/pdf/enc#RC"] { assert_eq!(opened(&with(font, "META-INF/rights.xml", b"<x xmlns='http://ns.adobe.com/adept'/>")).chapter(0).0.len(), 1); }
    let aes = "http://www.w3.org/2001/04/xmlenc#aes128-cbc";
    for (name, bytes, scheme) in [("META-INF/rights.xml", &b"<adept:rights xmlns:adept='http://ns.adobe.com/adept'/>"[..], "Adobe ADEPT"), ("META-INF/sinf.xml", b"", "Apple FairPlay"), ("META-INF/license.lcpl", b"{}", "Readium LCP"), ("META-INF/rights.xml", b"<kdrm/>", "Kobo"), ("META-INF/x", b"", "encryption of an unknown kind")] {
        assert_eq!(refused(&with(aes, name, bytes)), format!("the book is protected ({scheme}): only books without protection are read"));
    }
}

#[test]
fn a_long_document_goes_on_as_chapters() {
    let paragraph = format!("<p>{}</p>", "слово и дело ".repeat(20));
    let text = |book: &dyn Book| -> String { (0..book.chapters()).flat_map(|chapter| book.chapter(chapter).0).map(|block| block.text.replace(' ', "")).collect() };
    let whole = "словоидело".repeat(20);
    let rows = "<tr><td>слово</td><td>и дело</td></tr>".repeat(8000);
    for (inner, expected) in [
        (paragraph.repeat(1000), whole.repeat(1000)), (format!("<div class='s'><p>{}</p></div>", "слово и дело ".repeat(20_000)), whole.repeat(1000)), (format!("<p class='s'><![CDATA[{}]]></p>", "слово и дело ".repeat(20_000)), whole.repeat(1000)),
        (format!("<ol>{}</ol>", "<li>слово и дело</li>".repeat(9000)), (1..=9000).map(|n| format!("{n}.словоидело")).collect()), (format!("<pre class='s'>{}</pre>", "слово и дело\n".repeat(20_000)), whole.repeat(1000)), (format!("<table>{rows}</table>"), "слово│идело".repeat(8000)),
    ] {
        let book = document("<style>.s { font-style: italic }</style>", &format!("<h1>Всё</h1><p id='a'>Начало</p>{inner}<p id='z'>Конец</p><p><a href='#z'>з</a><a href='#a'>а</a></p>"));
        assert_eq!(book.damaged(), 0);
        is_whole(&*book);
        assert!(text(&*book) == format!("ВсёНачало{expected}Конецза"), "{}", &inner[..60]);
        assert!(book.chapters() > 5 && (1..book.chapters()).all(|chapter| book.joined(chapter)) && (0..book.chapters()).all(|chapter| book.weight(chapter) < 80 * 1024), "{} {} {}", &inner[..60], book.chapters(), (1..book.chapters()).all(|chapter| book.joined(chapter)));
        let (first, second) = (book.chapter(1).0, book.chapter(2).0);
        let (last, next) = (first.last().expect("text"), &second[0]);
        assert_eq!((last.look, last.inset, last.fixed), (next.look, next.inset, next.fixed));
        if inner.contains("class='s'") { assert_eq!((next.spans[0].from, next.spans[0].tone, next.indent, next.gap), (0, Tone::Emphasis, false, false)); }
        // The places named lie where their words do, however many chapters on.
        let end = book.chapter(book.chapters() - 1).0;
        let to: Vec<Place> = links(&end[end.len() - 1]).into_iter().map(|link| match book.follow(link) { Target::Place(place) => place, other => panic!("{:?}", other) }).collect();
        assert_eq!(to, [Place { chapter: book.chapters() - 1, at: end[end.len() - 2].at }, Place { chapter: 0, at: 4 }]);
    }
}

#[test]
fn mutated_epubs_are_read_without_a_crash() {
    let mut seed = 0xC2B2_AE3D_27D4_EB4Fu64;
    let mut random = move |below: usize| { seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17; (seed >> 11) as usize % below.max(1) };
    const TAGS: [&str; 34] = ["<div>", "</div>", "<p>", "</p>", "<h1>", "</h1>", "<h2 id='n'>", "<ul>", "</ul>", "<ol>", "<li>", "</li>", "<table>", "</table>", "<tr>", "<td>", "</td>", "<pre>", "</pre>", "<a href='#n'>", "</a>", "<sup>", "</sup>", "<br/>", "<hr/>", "<img src='images/map.png' alt='x y'/>", "<svg>", "</svg>", "<b>", "</b>", "<i class='c'>", "</i>", "<![CDATA[", "<p id='n'>"];
    const CSS: [&str; 22] = ["{", "}", ";", ":", "/*", "*/", "\"", ".c", "#n", "p ", "font-style:italic", "text-align:right", "display:none", "@media x", "@font-face{", "@font-face{font-family:A;src:url(images/map.png)}", "font-family:A", "src:", "url(", ")", ",", "font:bold 1em A"];
    let (mut opened, mut whole, mut fonts) = (0, 0, 0);
    for round in 0..5000 {
        // A document of tags as they come, with words between them, and a sheet of the same kind.
        let mut soup: String = (0..random(60)).map(|_| format!("{}{}", TAGS[random(TAGS.len())], ["", " ", "слово и дело ", "1", "\n", "&nbsp;", "&#x41;"][random(7)])).collect();
        if round % 50 == 0 { soup = soup.repeat(400); }
        let sheet: String = (0..random(40)).map(|_| CSS[random(CSS.len())]).collect();
        let mut files = lighthouse(("nav.xhtml", NAV));
        if round % 2 == 0 { files = epub(METADATA, &["one.xhtml", "a.xhtml"], &[("one.xhtml", xhtml("", &soup).as_bytes()), ("a.xhtml", xhtml(&format!("<style>{sheet}</style>"), &soup).as_bytes()), ("nav.xhtml", soup.as_bytes()), ("images/map.png", &png_of(9, 9)), ("META-INF/encryption.xml", format!("<encryption><EncryptedData><EncryptionMethod Algorithm='http://www.idpf.org/2008/embedding'/>{soup}<CipherReference URI='OEBPS/images/map.png'/></EncryptedData></encryption>").as_bytes())]); }
        else {
            // The bytes of an archive changed, their sums made right again so that the damage is read.
            for _ in 0..random(6) + 1 { let at = random(files.len()); files[at] = [random(256) as u8, b'<', b'>', b'/', b'"', b'#', b'&'][random(7)]; }
            if random(20) > 0 { mended(&mut files); }
        }
        let Ok(book) = formats::book(files, None, false, 4 << 20) else { continue };
        opened += 1;
        whole += (is_whole(&*book) > 0) as usize;
        fonts += (0..book.fonts().len()).filter(|&nth| book.font(nth).is_err()).count();
        if round % 10 == 0 {
            let mut pager = Pager::new();
            pager.set(&*book, Setting { width: 20 + random(60), rows: 4 + random(30), columns: 1 + random(2), size: 0 });
            let mut pages = 1;
            while pager.next(&*book) { pages += 1; assert!(pages < 40_000); }
            let _ = find::find(&*book, "дело", pager.place(), random(2) == 0);
        }
    }
    assert!(opened > 4000 && whole > 3500 && fonts > 200, "{} {} {}", opened, whole, fonts);
}

// ---- DOCX (266-APP-0279) ----

const WORD: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
const OFFICE: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const STYLES: &str = "<w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:ascii='Times'/></w:rPr></w:rPrDefault></w:docDefaults>
    <w:style w:type='paragraph' w:default='1' w:styleId='a'><w:name w:val='Normal'/></w:style>
    <w:style w:type='paragraph' w:styleId='1'><w:name w:val='heading 1'/><w:basedOn w:val='a'/><w:pPr><w:pageBreakBefore/><w:outlineLvl w:val='0'/></w:pPr><w:rPr><w:b/></w:rPr></w:style>
    <w:style w:type='paragraph' w:styleId='2'><w:name w:val='Мой раздел'/><w:basedOn w:val='a'/><w:pPr><w:numPr><w:ilvl w:val='0'/><w:numId w:val='3'/></w:numPr><w:outlineLvl w:val='1'/></w:pPr></w:style>
    <w:style w:type='paragraph' w:styleId='q'><w:name w:val='Quote'/></w:style><w:style w:type='paragraph' w:styleId='q2'><w:name w:val='Мой отрывок'/><w:basedOn w:val='q'/></w:style>
    <w:style w:type='paragraph' w:styleId='t1'><w:name w:val='toc 1'/></w:style><w:style w:type='paragraph' w:styleId='t2'><w:name w:val='toc 2'/></w:style>
    <w:style w:type='paragraph' w:styleId='c'><w:name w:val='Listing'/><w:rPr><w:rFonts w:ascii='Courier New'/></w:rPr></w:style>
    <w:style w:type='character' w:styleId='s'><w:name w:val='Strong'/><w:rPr><w:b/></w:rPr></w:style>
    <w:style w:type='character' w:styleId='e'><w:name w:val='Both'/><w:basedOn w:val='s'/><w:rPr><w:i/></w:rPr></w:style>";
const NUMBERING: &str = "<w:abstractNum w:abstractNumId='0'><w:lvl w:ilvl='0'><w:start w:val='1'/><w:numFmt w:val='decimal'/><w:lvlText w:val='%1.'/></w:lvl><w:lvl w:ilvl='1'><w:start w:val='1'/><w:numFmt w:val='lowerLetter'/><w:lvlText w:val='%1.%2)'/></w:lvl></w:abstractNum>
    <w:abstractNum w:abstractNumId='1'><w:lvl w:ilvl='0'><w:numFmt w:val='bullet'/><w:lvlText w:val='&#xF0B7;'/></w:lvl></w:abstractNum>
    <w:abstractNum w:abstractNumId='2'><w:lvl w:ilvl='0'><w:start w:val='4'/><w:numFmt w:val='upperRoman'/><w:lvlText w:val='§ %1'/><w:pStyle w:val='2'/></w:lvl></w:abstractNum>
    <w:num w:numId='1'><w:abstractNumId w:val='0'/></w:num><w:num w:numId='2'><w:abstractNumId w:val='1'/></w:num><w:num w:numId='3'><w:abstractNumId w:val='2'/></w:num>
    <w:num w:numId='4'><w:abstractNumId w:val='0'/><w:lvlOverride w:ilvl='0'><w:startOverride w:val='1'/></w:lvlOverride></w:num>";

// A document of a body; `more`: what other parts and relations it has, as (id, kind, target, what is in it).
fn docx_with(body: &str, more: &[(&str, &str, &str, &[u8])]) -> Vec<u8> {
    let word = |root: &str, inner: &str| format!("<?xml version='1.0'?><w:{root} xmlns:w='{WORD}' xmlns:r='{OFFICE}' xmlns:wp='urn:wp' xmlns:a='urn:a' xmlns:v='urn:v' xmlns:o='urn:o' xmlns:m='http://schemas.openxmlformats.org/officeDocument/2006/math' xmlns:mc='http://schemas.openxmlformats.org/markup-compatibility/2006' xmlns:wps='urn:wps'>{inner}</w:{root}>").into_bytes();
    let links: String = more.iter().filter(|one| !one.0.is_empty()).map(|(id, kind, target, bytes)| format!("<Relationship Id='{id}' Type='{OFFICE}/{kind}' Target='{target}'{}/>", if bytes.is_empty() && target.contains(':') { " TargetMode='External'" } else { "" })).collect();
    let rels = |links: &str| format!("<Relationships xmlns='http://schemas.openxmlformats.org/package/2006/relationships'>{links}</Relationships>").into_bytes();
    let mut files = vec![
        (String::from("[Content_Types].xml"), b"<Types/>".to_vec()),
        (String::from("_rels/.rels"), rels(&format!("<Relationship Id='a' Type='{OFFICE}/officeDocument' Target='word/document.xml'/><Relationship Id='b' Type='http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties' Target='docProps/core.xml'/>"))),
        (String::from("docProps/core.xml"), b"<cp:coreProperties xmlns:cp='c' xmlns:dc='d'><dc:title>\xD0\x9E\xD1\x82\xD1\x87\xD1\x91\xD1\x82 &amp; \xD0\xBF\xD0\xBB\xD0\xB0\xD0\xBD</dc:title><dc:creator>\xD0\x90. \xD0\x9C\xD0\xB0\xD1\x8F\xD0\xBA\xD0\xBE\xD0\xB2\xD0\xB0</dc:creator></cp:coreProperties>".to_vec()),
        (String::from("word/_rels/document.xml.rels"), rels(&format!("<Relationship Id='s' Type='{OFFICE}/styles' Target='styles.xml'/><Relationship Id='n' Type='{OFFICE}/numbering' Target='/word/numbering.xml'/>{links}"))),
        (String::from("word/document.xml"), word("document", &format!("<w:body>{body}<w:sectPr/></w:body>"))),
        (String::from("word/styles.xml"), word("styles", STYLES)), (String::from("word/numbering.xml"), word("numbering", NUMBERING)),
    ];
    for (_, kind, target, bytes) in more.iter().filter(|one| !one.3.is_empty()) { files.push((format!("word/{target}"), if matches!(*kind, "footnotes" | "endnotes") { word(kind, std::str::from_utf8(bytes).unwrap()) } else { bytes.to_vec() })); }
    let files: Vec<(&[u8], &[u8])> = files.iter().map(|(name, bytes)| (name.as_bytes(), bytes.as_slice())).collect();
    stored(&files)
}
fn docx_of(body: &str) -> Box<dyn Book> { opened(&docx_with(body, &[])) }
// A paragraph with a style, and with what else it says.
fn para(style: &str, text: &str) -> String { let style = if style.is_empty() || style.starts_with('<') { String::from(style) } else { format!("<w:pStyle w:val='{style}'/>") }; format!("<w:p><w:pPr>{style}</w:pPr>{text}</w:p>") }
fn run(says: &str, text: &str) -> String { format!("<w:r><w:rPr>{says}</w:rPr><w:t xml:space='preserve'>{text}</w:t></w:r>") }
fn words_of(book: &dyn Book) -> Vec<String> { (0..book.chapters()).flat_map(|chapter| book.chapter(chapter).0).filter(|block| !block.text.trim().is_empty()).map(|block| block.text).collect() }

#[test]
fn styles_and_lists_of_a_document() {
    let list = |list: &str, level: usize, text: &str| para(&format!("<w:numPr><w:ilvl w:val='{level}'/><w:numId w:val='{list}'/></w:numPr>"), &run("", text));
    let body = [
        para("1", &run("", "Первая глава")),
        para("", &[run("", "Обычный "), run("<w:rStyle w:val='s'/>", "жирный"), run("<w:rStyle w:val='e'/><w:b w:val='0'/>", " только курсив"), run("<w:strike/>", " лишнее"), run("<w:caps/>", " крупно"), run("<w:vanish/>", " скрыто"), run("", " и m"), run("<w:vertAlign w:val='superscript'/>", "2"), run("", ".")].concat()),
        para("<w:jc w:val='center'/>", &run("", "Посередине")), para("<w:jc w:val='right'/>", &run("", "Справа")),
        para("2", &run("", "Раздел")), para("q", &run("", "Цитата.")), para("q2", &run("", "Её продолжение.")),
        list("1", 0, "раз"), list("1", 1, "а"), list("1", 1, "б"), list("1", 0, "два"), list("1", 1, "снова а"),
        para("", &run("", "Между списками.")), list("1", 0, "три"), list("4", 0, "сначала"), list("4", 0, "и дальше"), list("2", 0, "точка"),
        para("2", &run("", "Другой раздел")), para("c", &run("", "let a = 1;")), para("c", &run("", "  a + 1")),
        para("", &format!("{}<w:r><w:tab/><w:br/><w:t> вторая&#160;строка </w:t><w:noBreakHyphen/><w:t>1</w:t></w:r>", run("", "Строка"))),
    ].concat();
    let book = docx_of(&body);
    assert_eq!((book.format(), book.name().as_str(), book.damaged(), book.remark()), ("DOCX", "Отчёт & план — А. Маякова", 0, ""));
    assert_eq!(lines_of(&*book, 0), [
        "| Title: Первая глава", "| > Text: Обычный жирный только курсив лишнее КРУПНО и m^2.", "Text: Посередине", "Text: Справа",
        "| Title: § IV Раздел", "| > Text 1: Цитата.", "> Text 1: Её продолжение.",
        "| Verse: 1. раз", "Verse 1: 1.a) а", "Verse 1: 1.b) б", "Verse: 2. два", "Verse 1: 2.a) снова а", "| > Text: Между списками.", "| Verse: 3. три", "Verse: 1. сначала", "Verse: 2. и дальше", "Verse: •  точка",
        "| Title: § V Другой раздел", "| Text: let a = 1;", "Text:   a + 1", "| Verse: Строка", "Verse: вторая\u{A0}строка-1",
    ]);
    let blocks = book.chapter(0).0;
    assert_eq!((toned(&blocks[1], |tone| tone == Tone::Strong), toned(&blocks[1], |tone| tone == Tone::Emphasis), toned(&blocks[1], |tone| tone == Tone::Struck)), (vec![String::from("жирный")], vec![String::from(" только курсив")], vec![String::from(" лишнее")]));
    assert_eq!((blocks[2].align, blocks[3].align, blocks[18].fixed), (book::Align::Middle, book::Align::Right, true));
    assert_eq!(book.contents().iter().map(|entry| (entry.depth, entry.title.as_str())).collect::<Vec<_>>(), [(0, "Первая глава"), (1, "§ IV Раздел"), (1, "§ V Другой раздел")]);
}

#[test]
fn numbers_are_written_as_the_format_names_them() {
    use numbers::{Form, Level, List, Mark, Numbers, Scheme};
    for (name, expected) in [("decimal", "1 4 27 40"), ("decimalZero", "01 04 27 40"), ("upperRoman", "I IV XXVII XL"), ("lowerRoman", "i iv xxvii xl"), ("upperLetter", "A D AA NN"), ("lowerLetter", "a d aa nn"), ("russianLower", "а г э лл"), ("ordinal", "1st 4th 27th 40th"), ("numberInDash", "- 1 - - 4 - - 27 - - 40 -"), ("chicago", "* § ‡‡‡‡‡‡‡ §§§§§§§§§§"), ("hebrew1", "1 4 27 40"), ("none", "   ")] {
        assert_eq!([1, 4, 27, 40].map(|number| Form::named(name.as_bytes()).write(number)).join(" "), expected, "{name}");
    }
    assert_eq!([0, 1994, 3999, 10_000].map(|number| Form::Roman.write(number)), ["0", "MCMXCIV", "MMMCMXCIX", "10000"]);
    assert_eq!([11, 12, 13, 21, 22, 23, 111, 101].map(|number| Form::Ordinal.write(number)), ["11th", "12th", "13th", "21st", "22nd", "23rd", "111th", "101st"]);
    let mut scheme = Scheme::new(7);
    for (at, text) in ["%1", "%1.%2", "%1.%2.%3", "(%4)"].into_iter().enumerate() { scheme.levels[at] = Level { text: String::from(text), form: if at == 0 { Form::Roman } else { Form::Decimal }, legal: at == 2, restart: (at == 3).then_some(1), ..Level::default() }; }
    let list = |id: u32, scheme: u32| { let mut list = List::new(id); list.scheme = scheme; list };
    let mut numbers = Numbers { schemes: vec![scheme], lists: vec![list(1, 7), list(2, 9)] };
    // The fourth level begins anew after the first alone, the third writes all as decimals, and one that was skipped is counted, as LibreOffice does.
    let mut says = |levels: &[usize]| levels.iter().map(|&level| match numbers.next(1, level) { Some(Mark::Text(text)) => text, other => format!("{:?}", other) }).collect::<Vec<_>>().join(" ");
    assert_eq!(says(&[2, 3, 3, 1, 3, 2, 0, 3, 1, 1]), "1.1.1 (1) (2) I.2 (3) 1.2.2 II (1) II.2 II.3");
    assert_eq!((numbers.next(2, 0), numbers.next(3, 0)), (None, None));
}

#[test]
fn tables_notes_and_links_of_a_document() {
    let cell = |inner: String| format!("<w:tc><w:tcPr/>{inner}</w:tc>");
    let row = |says: &str, cells: &[&str]| format!("<w:tr><w:trPr>{says}</w:trPr>{}</w:tr>", cells.iter().map(|text| cell(para("", &run("", text)))).collect::<String>());
    let note = |name: &str, id: i32| format!("<w:r><w:{name}Reference w:id='{id}'/></w:r>");
    let long = "слово и дело ".repeat(60);
    let body = [
        para("", &format!("{}{}{}{}", run("", "Слово"), note("footnote", 2), run("", " и другое"), note("endnote", 5))),
        format!("<w:tbl><w:tblPr/><w:tblGrid/>{}{}{}{}</w:tbl>", row("<w:tblHeader/>", &["День", "Ветер"]), row("", &["1", "северный"]), row("", &["", "южный"]), row("", &["2", &long])),
        para("", &format!("<w:bookmarkStart w:id='1' w:name='Место 1'/>{}<w:hyperlink w:anchor='Место 1'>{}</w:hyperlink><w:hyperlink r:id='out' w:anchor='x'>{}</w:hyperlink><w:hyperlink w:anchor='нет'>{}</w:hyperlink>{}", run("", "Сюда "), run("", "сюда"), run("", " наружу"), run("", " никуда"), note("footnote", 1))),
    ].concat();
    let notes = format!("<w:footnote w:id='0' w:type='separator'><w:p/></w:footnote><w:footnote w:id='1'>{}</w:footnote><w:footnote w:id='2'>{}{}</w:footnote>", para("", &run("", " Вторая.")), para("", &format!("<w:r><w:footnoteRef/></w:r>{}", run("", " О слове."))), para("", &run("", "Ещё о нём.")));
    let ends = format!("<w:endnote w:id='5'>{}</w:endnote>", para("", &run("", "В конце.")));
    let book = opened(&docx_with(&body, &[("f", "footnotes", "footnotes.xml", notes.as_bytes()), ("e", "endnotes", "endnotes.xml", ends.as_bytes()), ("out", "hyperlink", "https://example.org/a?b=1&amp;c=2", b"")]));
    assert_eq!(lines_of(&*book, 0), [
        "> Text: Слово[1] и другое[i]", "| Text: День │ Ветер", "Text: 1 │ северный", "Text: \u{A0} │ южный", "| > Text: 2", &format!("> Text: {}", long.trim_end()), "> Text: Сюда сюда наружу никуда[2]",
    ]);
    assert_eq!(lines_of(&*book, 1), ["| Title: Notes", "| > Text: [1] О слове.", "> Text: Ещё о нём.", "> Text: [i] В конце.", "> Text: [2] Вторая."]);
    assert_eq!((book.chapters(), book.damaged(), book.remark(), book.joined(1)), (2, 0, "", false));
    let blocks = book.chapter(0).0;
    let of = |block: &Block| block.spans.iter().filter_map(|span| match span.tone { Tone::Link(link) => Some(link), _ => None }).map(|link| match book.follow(link) { Target::Note(blocks, _) => blocks.iter().map(|block| block.text.as_str()).collect::<Vec<_>>().join("/"), Target::Place(place) => format!("{}:{}", place.chapter, place.at), Target::Outside(address) => address, Target::Nowhere => String::from("-"), Target::Picture => String::from("picture") }).collect::<Vec<_>>();
    assert_eq!(of(&blocks[0]), ["[1] О слове./Ещё о нём.", "[i] В конце."]);
    assert_eq!(of(&blocks[6]), [&format!("0:{}", blocks[6].at), "https://example.org/a?b=1&c=2#x", "-", "[2] Вторая."]);
}

#[test]
fn fields_drawings_and_changes_of_a_document() {
    let field = |says: &str, gives: &str| format!("<w:r><w:fldChar w:fldCharType='begin'/></w:r><w:r><w:instrText xml:space='preserve'>{says}</w:instrText></w:r><w:r><w:fldChar w:fldCharType='separate'/></w:r>{gives}<w:r><w:fldChar w:fldCharType='end'/></w:r>");
    let drawing = |kind: &str, inner: &str| format!("<w:r><w:drawing><wp:{kind}><wp:docPr id='1' name='x' descr='Карта берега'/>{inner}</wp:{kind}></w:drawing></w:r>");
    let boxed = |inner: String| format!("<mc:AlternateContent><mc:Choice Requires='wps'><w:drawing><wp:anchor><wps:txbx><w:txbxContent>{inner}</w:txbxContent></wps:txbx></wp:anchor></w:drawing></mc:Choice><mc:Fallback><w:pict><v:shape><v:textbox><w:txbxContent>{inner}</w:txbxContent></v:textbox></v:shape></w:pict></mc:Fallback></mc:AlternateContent>");
    let body = [
        para("t1", &format!("<w:r><w:fldChar w:fldCharType='begin'/></w:r><w:r><w:instrText> TOC \\o </w:instrText></w:r><w:r><w:fldChar w:fldCharType='separate'/></w:r><w:hyperlink w:anchor='_T1'>{}{}</w:hyperlink>", run("", "Глава"), field(" PAGEREF _T1 \\h ", &run("<w:webHidden/>", "7")))),
        para("t2", "<w:r><w:t>Раздел</w:t></w:r><w:r><w:fldChar w:fldCharType='end'/></w:r>"),
        para("1", &format!("<w:bookmarkStart w:id='1' w:name='_T1'/>{}", run("", "Глава"))),
        para("", &format!("{}{}{}", run("", "Адрес: "), field(" HYPERLINK \"https://example.org/\" \\l \"a b\" ", &run("", "сюда")), field(" DATE \\@ \"d\" ", &run("", ", день 5")))),
        para("", &format!("<w:r><w:fldChar w:fldCharType='begin'><w:ffData><w:checkBox><w:default w:val='0'/><w:checked/></w:checkBox></w:ffData></w:fldChar></w:r><w:r><w:instrText> FORMCHECKBOX </w:instrText></w:r><w:r><w:fldChar w:fldCharType='end'/></w:r>{}<w:r><w:sym w:font='Wingdings' w:char='F0FC'/><w:sym w:font='Symbol' w:char='F061'/></w:r>", run("", " да, ☐ нет "))),
        para("", &format!("{}{}{}", run("", "Сло"), drawing("anchor", "<a:blip r:embed='pic'/>"), run("", "во"))),
        para("", &format!("{}{}{}", run("", "Знак "), drawing("inline", "<a:blip r:embed='pic'/>"), run("", " в строке"))),
        para("", &format!("{}<w:r>{}</w:r>", run("", "Рядом рамка."), boxed(para("", &run("", "В рамке."))))),
        para("", &format!("{}<w:del w:id='1'><w:r><w:delText>старый</w:delText></w:r>{}</w:del><w:ins w:id='2'>{}</w:ins><w:r><w:commentReference w:id='1'/></w:r>", run("", "Текст "), field("PAGE", "<w:r><w:delText>3</w:delText></w:r>"), run("", "новый"))),
        para("", &format!("{}<m:oMath><m:f><m:num><m:r><m:t>a+b</m:t></m:r></m:num><m:den><m:r><m:t>2</m:t></m:r></m:den></m:f><m:r><m:t>=</m:t></m:r><m:rad><m:deg/><m:e><m:r><m:t>x</m:t></m:r></m:e></m:rad></m:oMath>", run("", "Формула "))),
        para("", "<w:r><w:object><v:shape style='width:9pt'><v:imagedata r:id='gone' o:title='Лист расчёта'/></v:shape><o:OLEObject Type='Embed' ProgID='Excel.Sheet.8' r:id='ole'/></w:object></w:r>"),
        String::from("<w:altChunk r:id='x'/>"),
    ].concat();
    let map = image("plain.jpg");
    let book = opened(&docx_with(&body, &[("pic", "image", "media/map.jpg", &map), ("gone", "image", "media/gone.emf", b""), ("m", "vbaProject", "vbaProject.bin", b"macros"), ("far", "image", "https://example.org/a.png", b"")]));
    let shown: Vec<String> = (0..book.chapters()).flat_map(|chapter| lines_of(&*book, chapter)).collect();
    assert_eq!(shown, [
        "| Verse: Глава", "Verse 1: Раздел", "| Title: Глава", "| > Text: Адрес: сюда, день 5", "> Text: [x] да, [ ] нет ✓α", "> Text: Слово", "| Picture: [picture: Карта берега]", "| > Text: Знак [picture: Карта берега] в строке",
        "> Text: Рядом рамка.", "| > Text: В рамке.", "| > Text: Текст новый", "> Text: Формула (a+b)/2=√x", "| Picture: [picture]",
    ]);
    assert_eq!(book.remark(), "never run: macros, 1 object; not shown: 1 comment, 1 deletion, 1 part of another format; not fetched: 1 thing outside the file");
    let all: Vec<Block> = (0..book.chapters()).flat_map(|chapter| book.chapter(chapter).0).collect();
    let links: Vec<usize> = all.iter().flat_map(|block| &block.spans).filter_map(|span| match span.tone { Tone::Link(link) => Some(link), _ => None }).collect();
    assert!(matches!(book.follow(links[0]), Target::Place(place) if book.chapter(place.chapter).0.iter().any(|block| block.at == place.at && block.text == "Глава" && block.look == Look::Title)));
    assert!(matches!(book.follow(links[1]), Target::Outside(address) if address == "https://example.org/#a b"));
    assert_eq!(pictures_of(&*book).into_iter().filter_map(|link| book.picture(link)).map(|bytes| bytes == map).collect::<Vec<_>>(), [true]);
}

#[test]
fn paragraphs_whose_end_was_deleted_are_one() {
    let numbered = "<w:numPr><w:ilvl w:val='0'/><w:numId w:val='1'/></w:numPr>";
    let gone = |text: &str| format!("<w:del w:id='1'><w:r><w:delText>{text}</w:delText></w:r></w:del>");
    let ended = |inner: &str| para(&format!("{numbered}<w:rPr><w:del w:id='2'/><w:b/></w:rPr>"), inner);
    let body = [
        para(numbered, &run("", "раз")), ended(&gone("удалён весь")), para(numbered, &run("", "два")), ended(&[run("", "три "), gone("и ещё ")].concat()), para("1", &run("", "продолжение")),
        // A section that ends in a paragraph of its own has no number, and a page begins after it.
        para(&format!("{numbered}<w:sectPr/>"), ""), para(numbered, &run("", "три")), para(&format!("{numbered}<w:sectPr><w:type w:val='continuous'/></w:sectPr>"), &run("", "четыре")),
        // Of a change of how it looks, what there is now.
        para(&format!("{numbered}<w:pPrChange w:id='3'><w:pPr><w:pStyle w:val='1'/></w:pPr></w:pPrChange>"), &format!("<w:r><w:rPr><w:rPrChange w:id='4'><w:rPr><w:vanish/></w:rPr></w:rPrChange></w:rPr><w:t>пять</w:t></w:r>{}", run("", "."))),
        ended(&run("", "последний")),
    ].concat();
    let book = docx_of(&body);
    assert_eq!((0..book.chapters()).flat_map(|chapter| lines_of(&*book, chapter)).collect::<Vec<_>>(), ["| Verse: 1. раз", "Verse: 2. два", "| Title: три продолжение", "| Verse: 3. три", "Verse: 4. четыре", "| Verse: 5. пять.", "| > Text: последний"]);
    assert_eq!((book.remark(), book.damaged()), ("not shown: 2 deletions", 0));
}

#[test]
fn a_document_that_is_no_text_is_refused() {
    let refused = |bytes: Vec<u8>| formats::book(bytes, None, false, 4 << 20).err().expect("a refusal");
    let of = |root: &str, path: &str, text: &str| stored(&[(b"[Content_Types].xml", b"<Types/>"), (b"_rels/.rels", format!("<Relationships><Relationship Id='a' Type='{OFFICE}/officeDocument' Target='{root}'/></Relationships>").as_bytes()), (path.as_bytes(), text.as_bytes())]);
    assert_eq!(refused(of("xl/workbook.xml", "xl/workbook.xml", "<workbook/>")), "a spreadsheet, not a text");
    assert_eq!(refused(of("ppt/presentation.xml", "ppt/presentation.xml", "<p:presentation xmlns:p='x'/>")), "a presentation, not a text");
    assert_eq!(refused(of("word/document.xml", "word/other.xml", "")), "an office file without its document");
    assert_eq!(refused(of("word/document.xml", "word/document.xml", "<html/>")), "an office file that is not a text");
    assert_eq!(refused(b"\xD0\xCF\x11\xE0\xA1\xB1\x1A\xE1 and more".to_vec()), "the file is damaged: it has no directory");
    assert!(refused(docx_with(&para("", &run("", &"слово ".repeat(700_000))), &[])).contains("larger than 4 MB"));
    // One paragraph may not repeat what is written once without end: what is made has its bound.
    let much = docx_with(&"<w:p><w:bookmarkStart w:name='b'/><w:r><w:t>&lt;</w:t></w:r></w:p>".repeat(400_000), &[]);
    assert_eq!(formats::book(much, None, false, 32 << 20).err().as_deref(), None);
}

#[test]
fn long_documents_are_whole() {
    let list = para("<w:numPr><w:ilvl w:val='0'/><w:numId w:val='1'/></w:numPr>", &run("", "слово и дело"));
    let row = format!("<w:tr><w:tc>{0}</w:tc><w:tc>{0}</w:tc></w:tr>", para("", &run("", "слово")));
    for (inner, expected) in [
        (para("", &run("", "слово и дело ")).repeat(20_000), "словоидело".repeat(20_000)), (para("", &run("<w:b/>", &"слово и дело ".repeat(20_000))), "словоидело".repeat(20_000)),
        (list.repeat(9000), (1..=9000).map(|n| format!("{n}.словоидело")).collect::<String>()), (format!("<w:tbl>{}</w:tbl>", row.repeat(8000)), "слово│слово".repeat(8000)), (para("c", &run("", "слово и дело")).repeat(20_000), "словоидело".repeat(20_000)),
    ] {
        let book = docx_of(&[para("1", &run("", "Начало")), inner, para("1", &run("", "Конец"))].concat());
        assert_eq!((book.damaged(), book.contents().len()), (0, 2));
        is_whole(&*book);
        let text: String = words_of(&*book).concat().chars().filter(|ch| !ch.is_whitespace()).collect();
        assert!(text == format!("Начало{expected}Конец"), "{}", &expected[..40]);
        assert!(book.chapters() > 3 && (0..book.chapters()).all(|chapter| book.weight(chapter) < 80 * 1024));
    }
    // What is within itself without end is read, however deep it is.
    for (begin, end) in [("<w:tbl><w:tr><w:tc>", "</w:tc></w:tr></w:tbl>"), ("<w:p><w:r><w:pict><v:shape><v:textbox><w:txbxContent>", "</w:txbxContent></v:textbox></v:shape></w:pict></w:r></w:p>"), ("<w:sdt><w:sdtContent>", "</w:sdtContent></w:sdt>"), ("<w:p><m:oMath><m:d><m:e>", ""), ("<w:p><w:r><w:fldChar w:fldCharType='begin'/></w:r>", "</w:p>"), ("<w:p><w:hyperlink w:anchor='a'>", "")] {
        let book = docx_of(&[begin.repeat(5000), para("", &run("", "глубоко")), end.repeat(5000), para("", &run("", "после"))].concat());
        is_whole(&*book);
    }
}

#[test]
fn mutated_documents_are_read_without_a_crash() {
    let mut seed = 0x9E6C_63D0_876A_3F35u64;
    let mut random = move |below: usize| { seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17; (seed >> 11) as usize % below.max(1) };
    const TAGS: [&str; 64] = [
        "<w:p><w:r><w:t>маяк</w:t></w:r></w:p>", "<w:r><w:t> берег </w:t></w:r>", "<w:p>", "</w:p>", "<w:p>", "</w:p>", "<w:pPr>", "</w:pPr>", "<w:pStyle w:val='1'/>", "<w:pStyle w:val='2'/>", "<w:pStyle w:val='t2'/>", "<w:pStyle w:val='q'/>", "<w:pStyle w:val='c'/>", "<w:numPr>", "</w:numPr>", "<w:ilvl w:val='3'/>", "<w:numId w:val='1'/>", "<w:numId w:val='4'/>",
        "<w:r>", "</w:r>", "<w:r>", "</w:r>", "<w:rPr>", "</w:rPr>", "<w:b/>", "<w:i/>", "<w:vanish/>", "<w:t>", "</w:t>", "<w:t>", "</w:t>", "<w:br/>", "<w:br w:type='page'/>", "<w:tab/>", "<w:tbl>", "</w:tbl>", "<w:tr>", "</w:tr>", "<w:tc>", "</w:tc>",
        "<w:fldChar w:fldCharType='begin'/>", "<w:instrText>", "</w:instrText>", "<w:fldChar w:fldCharType='separate'/>", "<w:fldChar w:fldCharType='end'/>", "<w:footnoteReference w:id='1'/>", "<w:footnoteReference w:customMarkFollows='1' w:id='2'/>", "<w:hyperlink w:anchor='a'>", "</w:hyperlink>", "<w:bookmarkStart w:name='a'/>",
        "<w:txbxContent>", "</w:txbxContent>", "<wp:anchor>", "</wp:anchor>", "<a:blip r:embed='pic'/>", "<w:del>", "</w:del>", "<m:oMath>", "</m:oMath>", "<m:f><m:num>", "</m:num></m:f>", "<m:t>", "</m:t>", "<w:framePr w:dropCap='drop'/>",
    ];
    let notes = format!("<w:footnote w:id='1'>{}</w:footnote><w:footnote w:id='2'>{}</w:footnote>", para("", &run("", "О слове.")), para("", &run("", "О деле.")));
    let picture = png_of(9, 9);
    let (mut read, mut whole) = (0, 0);
    for round in 0..5000 {
        let mut soup: String = (0..random(90)).map(|_| format!("{}{}", TAGS[random(TAGS.len())], ["", "", " ", "слово и дело", " PAGEREF a \\h ", "&#xF0B7;", "7"][random(7)])).collect();
        if round % 50 == 0 { soup = soup.repeat(200); }
        let mut bytes = docx_with(&soup, &[("f", "footnotes", "footnotes.xml", notes.as_bytes()), ("pic", "image", "media/map.png", &picture)]);
        if round % 2 == 1 { for _ in 0..random(6) + 1 { let at = random(bytes.len()); bytes[at] = [random(256) as u8, b'<', b'>', b'/', b'\'', b':', b'&'][random(7)]; } if random(20) > 0 { mended(&mut bytes); } }
        let Ok(book) = formats::book(bytes, None, false, 4 << 20) else { continue };
        read += 1;
        whole += (is_whole(&*book) > 0) as usize;
        if round % 10 == 0 {
            let mut pager = Pager::new();
            pager.set(&*book, Setting { width: 20 + random(60), rows: 4 + random(30), columns: 1 + random(2), size: 0 });
            let mut pages = 1;
            while pager.next(&*book) { pages += 1; assert!(pages < 40_000); }
        }
    }
    assert!(read > 4000 && whole > 1800, "{} {}", read, whole);
}

// ---- DOC (266-APP-0280) ----

#[path = "word97.rs"]
mod word97;
use word97::{blip, drawn, form, half, inline, level, listed, lists, plex, record, set, shape, shaped, within, word, Doc};

fn center() -> Vec<u8> { set(0x2403, &[1]) }
fn special() -> Vec<u8> { set(0x0855, &[1]) }
fn in_table(says: &[Vec<u8>]) -> Vec<Vec<u8>> { [&[set(0x2416, &[1])], says].concat() }

// A document with styles and lists, as `STYLES` and `NUMBERING` have them.
fn old() -> Doc {
    let mut out = Doc::default();
    let own = |name: &'static str, base: usize, set: Vec<u8>, says: Vec<u8>| (4094, 1, base, name, set, says);
    let level_one = |text: &str| level(1, 0, 0, text);
    out.part(1, word97::styles(&[
        (0, 1, 0xFFF, "Обычный", vec![], vec![]), (1, 1, 0, "заголовок 1", set(0x2407, &[1]), set(0x0835, &[1])),
        own("Мой раздел", 0, [set(0x460B, &half(3)), set(0x2640, &[1])].concat(), vec![]), own("Quote", 0, vec![], vec![]), own("Мой отрывок", 3, vec![], vec![]),
        (19, 1, 0, "оглавление 1", vec![], vec![]), (20, 1, 0, "оглавление 2", vec![], vec![]), own("Listing", 0, vec![], set(0x4A4F, &half(3))),
        (87, 2, 0xFFF, "Строгий", vec![], set(0x0835, &[1])), (4094, 2, 8, "Both", vec![], set(0x0836, &[1])),
    ]));
    out.part(15, word97::fonts(&["Times New Roman", "Symbol", "Wingdings", "Courier New"]));
    out.part(73, lists(&[
        (100, (0..9).map(|at| match at { 0 => level_one("\0."), 1 => level(1, 4, 0, "\0.\u{1})"), _ => level_one("") }).collect()),
        (200, vec![level(1, 23, 0, "\u{F0B7}")]), (300, vec![level(4, 1, 0, "§ \0")]),
    ]));
    out.part(74, listed(&[(100, vec![]), (200, vec![]), (300, vec![]), (100, vec![[&word(1)[..], &[0x10, 0, 0, 0]].concat()])]));
    out.files.push(("\u{5}SummaryInformation", 0, Some(word97::about("Отчёт & план".replace('ё', "е").as_str(), "А. Маякова"))));
    out
}

// A document with some of each: tests/data/read/pilot.doc.
fn pilot() -> Vec<u8> {
    let mut doc = old();
    let in_list = |list: usize, level: u8| vec![set(0x460B, &half(list)), set(0x260A, &[level])];
    doc.para(1, "Первая глава");
    doc.run("Обычный ", &[]).run("жирный", &[set(0x4A30, &half(8))]).run(" только курсив", &[set(0x4A30, &half(9)), set(0x0835, &[0x81])]).run(" лишнее", &[set(0x0837, &[1])]).run(" крупно", &[set(0x083B, &[1])]).run(" скрыто", &[set(0x083C, &[1])]).run(" и m", &[]).run("2", &[set(0x2A48, &[1])]).run(".", &[]).end(0, &[]);
    doc.run("Посередине", &[]).end(0, &[center()]).run("Справа", &[]).end(0, &[set(0x2461, &[2])]);
    doc.para(2, "Раздел").para(3, "Цитата.").para(4, "Ее продолжение.");
    for (list, level, text) in [(1, 0, "раз"), (1, 1, "а"), (1, 1, "б"), (1, 0, "два"), (1, 1, "снова а"), (0, 0, "Между списками."), (1, 0, "три"), (4, 0, "сначала"), (4, 0, "и дальше"), (2, 0, "точка")] { doc.run(text, &[]).end(0, &in_list(list, level)); }
    doc.para(2, "Другой раздел").para(7, "let a = 1;").para(7, "  a + 1").run("Строка\t\u{B} вторая\u{A0}строка \u{1E}1", &[]).end(0, &[]);
    for (cells, head) in [(["День", "Ветер"], true), (["1", "северный"], false), (["", "южный"], false)] {
        for text in cells { doc.run(text, &[]).ended(7, 0, &in_table(&[]), &[]); }
        doc.ended(7, 0, &in_table(&[set(0x2417, &[1]), set(0x3404, &[head as u8])]), &[]);
    }
    let map = doc.data(&inline(&shaped(&[(0x4104, 1, ""), (0x0381, 0, "Карта берега")]), &image("plain.jpg")));
    let noted = doc.at() + 5;
    doc.run("Слово", &[]).run("\u{2}", &[special()]).run(" и дело.", &[]).end(0, &[]).run("\u{1}", &[special(), set(0x6A03, &word(map))]).end(0, &[center()]).close(0);
    let ends = doc.at();
    doc.run("\u{2}", &[special()]).run(" О слове.", &[]).end(0, &[]).close(1);
    let length = doc.at() - ends;
    doc.part(2, plex(&[noted, ends + 1], &[half(1).to_vec()])).part(3, plex(&[0, length, length + 1], &[]));
    doc.bytes()
}

// A file of tests/data/read, which QEMU's checks take: what is made here. To write it again after a change: MIND_WRITE=1.
fn kept(name: &str, bytes: &[u8]) {
    let path = format!("tests/data/read/{name}");
    if std::env::var_os("MIND_WRITE").is_some() { std::fs::write(&path, bytes).unwrap(); }
    assert!(std::fs::read(&path).unwrap() == bytes, "{path} is another file");
}

// Left red and right green, twice as wide as high: of a WMF with the head that says how large it is or without, and of an EMF.
fn red_and_green() -> [Vec<u8>; 3] {
    let (mut wmf, mut emf) = (Wmf::new(), Emf::new());
    wmf.pen(0, 5, 0, 0).brush(1, 0xC8_141E).say(0x41B, &[1000, 1000, 0, 0]).brush(2, 0x00_A000).say(0x41B, &[1000, 2000, 0, 1000]);
    emf.bare().brush(1, 0xC8_141E).polygon(&[(0, 0), (500, 0), (500, 500), (0, 500)]).brush(2, 0x00_A000).polygon(&[(500, 0), (1000, 0), (1000, 500), (500, 500)]);
    [wmf.file(), wmf.bare(), emf.file()]
}

// Every picture of a book that has a size, and how large it is; each is read and is red and green whatever room there is for it.
fn drawn_of(book: &dyn Book) -> Vec<(usize, usize)> {
    pictures_of(book).into_iter().map(|link| {
        let file = book.picture(link).unwrap();
        let (own, alone) = (pictures::size(&file).unwrap(), pictures::alone(&file).unwrap());
        assert!(alone.0 >= 10 * own.0 && alone.1 >= 10 * own.1);
        for most in [(40, 20), own, (1200, 1200)] {
            let mut pictures = Pictures::new(0xF4_ECD8);
            let read = pictures.read(book, link, most, 0).as_ref().unwrap();
            assert!(["EMF", "WMF"].contains(&read.kind) && read.stored == own && read.width.abs_diff(most.0) < 2 && read.height.abs_diff(most.0 / 2) < 2, "{} {most:?} {}x{}", read.kind, read.width, read.height);
            let at = |x: usize, y: usize| read.dots[y * read.height / 10 * read.width + x * read.width / 10];
            assert_eq!([at(1, 2), at(4, 7), at(6, 2), at(8, 7)], [0xC8_141E, 0xC8_141E, 0x00_A000, 0x00_A000]);
        }
        own
    }).collect()
}

#[test]
fn pictures_that_are_lists_of_what_to_draw() {
    let [sized, bare, emf] = red_and_green();
    let blip = |id: &str| format!("<w:r><w:drawing><wp:inline><wp:docPr id='1' name='x'/><a:blip r:embed='{id}'/></wp:inline></w:drawing></w:r>");
    let body = [para("", &blip("a")), para("", "<w:r><w:object><v:shape style='width:9pt'><v:imagedata r:id='b' o:title=''/></v:shape><o:OLEObject Type='Embed' ProgID='Equation.3' r:id='o'/></w:object></w:r>"), para("", &blip("c")), para("", &blip("d"))].concat();
    let book = opened(&docx_with(&body, &[("a", "image", "media/a.wmf", &sized), ("b", "image", "media/b.wmf", &bare), ("c", "image", "media/c.emf", &emf), ("d", "image", "media/d.emf", &emf[..30])]));
    // One without a head is as large as its window; what is no more than a beginning has no size.
    assert_eq!(drawn_of(&*book), [(192, 96), (2000, 1000), (378, 189)]);
    // One that draws nothing is as clear as it says, and one of which nothing is there but its head says so.
    let book = opened(&docx_with(&para("", &blip("a")), &[("a", "image", "media/a.wmf", &Wmf::new().file())]));
    let link = pictures_of(&*book)[0];
    assert!(Pictures::new(0xF4_ECD8).read(&*book, link, (20, 10), 0).as_ref().is_ok_and(|read| read.dots.iter().all(|&dot| dot == 0xF4_ECD8)));
    let book = opened(&docx_with(&para("", &blip("a")), &[("a", "image", "media/a.emf", &emf[..108])]));
    assert_eq!(Pictures::new(0).read(&*book, pictures_of(&*book)[0], (20, 10), 0).as_ref().err(), Some(&"nothing in it can be drawn here"));

    // An old document has them packed, with their sizes apart: in the text, and beside it.
    let sum = |bytes: &[u8]| bytes.iter().fold((1u32, 0u32), |(a, b), &byte| { let a = (a + u32::from(byte)) % 65_521; (a, (a + b) % 65_521) });
    let sum = |bytes: &[u8]| { let (a, b) = sum(bytes); b << 16 | a };
    let packed = |bytes: &[u8]| { let (mut out, mut deflate) = (vec![0x78, 0x9C], deflate::Deflate::new()); deflate.write(bytes, &mut out); deflate.finish(&mut out); out.extend(sum(bytes).to_be_bytes()); out };
    let inch = 914_400;
    let bytes = |cut: usize| {
        let mut doc = old();
        let says = shaped(&[(0x4104, 1, "")]);
        for blip in [drawn(false, &packed(&bare), true, [2 * inch, inch]), drawn(true, &packed(&emf), true, [inch, inch]), drawn(false, &bare, false, [4 * inch, 2 * inch]), drawn(false, &packed(&bare)[..packed(&bare).len() - cut], true, [2 * inch, inch])] {
            let at = doc.data(&within(&says, blip));
            doc.run("\u{1}", &[special(), set(0x6A03, &word(at))]).end(0, &[]);
        }
        doc.close(0);
        doc.bytes()
    };
    let made = |cut: usize| opened(&bytes(cut));
    assert_eq!(drawn_of(&*made(0)), [(192, 96), (378, 189), (384, 192), (192, 96)]);
    // The sum at its end is not needed, nor is what says that it ends.
    assert_eq!(drawn_of(&*made(6)).len(), 4);

    // Damaged ones are drawn in part or not at all.
    let (whole, mut shown) = (bytes(0), [0, 0]);
    let mut seed = 0x5DEE_CE66_D1CE_4E5Bu64;
    let mut random = move |below: usize| { seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17; (seed >> 11) as usize % below.max(1) };
    let kept: Vec<usize> = (0..whole.len() - 32).filter(|&at| [7u8; 16] == whole[at..at + 16]).collect();
    for _ in 0..4000 {
        let mut bytes = whole.clone();
        for _ in 0..1 + random(3) { let at = (kept[random(kept.len())] + random(300)).min(bytes.len() - 1); bytes[at] = [0, 0xFF, 0x7F, 0x80, random(256) as u8][random(5)]; }
        let Ok(book) = formats::book(bytes, None, false, 64 << 20) else { continue };
        for link in pictures_of(&*book) { shown[Pictures::new(0).read(&*book, link, (64, 64), 0).is_ok() as usize] += 1; }
    }
    assert!(shown[0] > 100 && shown[1] > 8000, "{shown:?}");
}

/// The pictures of real files that are lists of what to draw: MIND_FILES=<a list of files>, MIND_TO=<directory> for what is drawn.
#[test]
#[ignore]
fn real_files_show_what_they_draw() {
    let to = std::env::var("MIND_TO").ok();
    for path in std::fs::read_to_string(std::env::var("MIND_FILES").unwrap()).unwrap().lines() {
        let Ok(book) = formats::book(std::fs::read(path).unwrap(), None, false, 64 << 20) else { continue };
        let name = path.rsplit('/').next().unwrap();
        for (nth, link) in pictures_of(&*book).into_iter().enumerate() {
            let Some(file) = book.picture(link) else { continue };
            let (Some(kind), Some(own)) = (metafile::kind(&file), pictures::size(&file)) else { continue };
            let start = std::time::Instant::now();
            let mut pictures = Pictures::new(0xFF_FFFF);
            match pictures.read(&*book, link, (own.0.min(800), own.1.min(800)), 0) {
                Ok(read) => {
                    println!("{name} {nth} {kind} {}x{} {:?}", own.0, own.1, start.elapsed());
                    if let Some(to) = &to { std::fs::write(format!("{to}/{name}.{nth:03}.ppm"), [format!("P6 {} {} 255\n", read.width, read.height).as_bytes(), &read.dots.iter().flat_map(|dot| [(dot >> 16) as u8, (dot >> 8) as u8, *dot as u8]).collect::<Vec<_>>()].concat()).unwrap(); }
                }
                Err(why) => println!("{name} {nth} {kind} {}x{} {why}", own.0, own.1),
            }
        }
    }
}

#[test]
fn an_old_document_is_a_book() {
    let bytes = pilot();
    kept("pilot.doc", &bytes);
    let book = opened(&bytes);
    assert_eq!((book.format(), book.name().as_str(), book.damaged(), book.remark(), book.chapters()), ("DOC", "Отчет & план — А. Маякова", 0, "", 2));
    assert_eq!(lines_of(&*book, 0), [
        "| Title: Первая глава", "| > Text: Обычный жирный только курсив лишнее КРУПНО и m^2.", "Text: Посередине", "Text: Справа",
        "| Title: § IV Раздел", "| > Text 1: Цитата.", "> Text 1: Ее продолжение.",
        "| Verse: 1. раз", "Verse 1: 1.a) а", "Verse 1: 1.b) б", "Verse: 2. два", "Verse 1: 2.a) снова а", "| > Text: Между списками.", "| Verse: 3. три", "Verse: 1. сначала", "Verse: 2. и дальше", "Verse: •  точка",
        "| Title: § V Другой раздел", "| Text: let a = 1;", "Text:   a + 1", "| Verse: Строка", "Verse: вторая\u{A0}строка -1",
        "| Text: День │ Ветер", "Text: 1 │ северный", "Text: \u{A0} │ южный", "| > Text: Слово[1] и дело.", "| Picture: [picture: Карта берега]",
    ]);
    assert_eq!(lines_of(&*book, 1), ["| Title: Notes", "| > Text: [1] О слове."]);
    let blocks = book.chapter(0).0;
    assert_eq!((toned(&blocks[1], |tone| tone == Tone::Strong), toned(&blocks[1], |tone| tone == Tone::Emphasis), toned(&blocks[1], |tone| tone == Tone::Struck)), (vec![String::from("жирный")], vec![String::from(" только курсив")], vec![String::from(" лишнее")]));
    assert_eq!((blocks[2].align, blocks[3].align, blocks[18].fixed), (book::Align::Middle, book::Align::Right, true));
    assert_eq!(book.contents().iter().map(|entry| (entry.depth, entry.title.as_str())).collect::<Vec<_>>(), [(0, "Первая глава"), (1, "§ IV Раздел"), (1, "§ V Другой раздел"), (0, "Notes")]);
    assert_eq!(pictures_of(&*book).into_iter().map(|link| book.picture(link) == Some(image("plain.jpg"))).collect::<Vec<_>>(), [true]);
    assert_eq!(note_of(&*book, links(&blocks[25])[0]), "[1] О слове.");
}

// The marks of a field, with what it says of itself and what it gives.
fn field(doc: &mut Doc, says: &str, gives: &str) { doc.run("\u{13}", &[special()]).run(says, &[]).run("\u{14}", &[special()]).run(gives, &[]).run("\u{15}", &[special()]); }

#[test]
fn fields_notes_and_drawings_of_an_old_document() {
    let mut doc = old();
    let map = image("plain.jpg");
    let end = |doc: &mut Doc| { doc.end(0, &[]); };
    doc.run("\u{13}", &[special()]).run(" TOC \\o ", &[]).run("\u{14}", &[special()]);
    field(&mut doc, " HYPERLINK \\l \"_T1\" ", "Глава");
    doc.end(5, &[]).run("Раздел", &[]).run("\u{15}", &[special()]).end(6, &[]);
    let chapter = doc.at();
    doc.para(1, "Глава");
    doc.run("Адрес: ", &[]);
    field(&mut doc, " HYPERLINK \"https://example.org/\" \\l \"a b\" ", "сюда");
    field(&mut doc, " DATE \\@ \"d\" ", ", день 5");
    end(&mut doc);
    // Fields of a form: one that is set, one that is as it was at first, and one of a list.
    for (says, bytes) in [(" FORMCHECKBOX ", form(1, 1, 0, &[])), (" FORMCHECKBOX ", form(1, 25, 1, &[])), (" FORMCHECKBOX ", form(1, 0, 1, &[])), (" FORMDROPDOWN ", form(2, 1, 0, &["север", "юг"]))] {
        let at = doc.data(&bytes);
        doc.run("\u{13}", &[special()]).run(says, &[]).run("\u{1}", &[special(), set(0x6A03, &word(at)), set(0x0806, &[1])]).run("\u{15}", &[special()]);
    }
    doc.run("((", &[]).run("(", &[special(), set(0x6A09, &[half(2), half(0xF0FC)].concat())]).run("(", &[special(), set(0x6A09, &[half(1), half(0xF061)].concat())]);
    end(&mut doc);
    // What is beside the text: a group of a picture and a text, a line, and one that is not shown.
    let drawn = doc.at() + 3;
    doc.run("Сло", &[]).run("\u{8}", &[special()]).run("во", &[]);
    end(&mut doc);
    let kept = doc.data(&inline(&shaped(&[(0x4104, 1, "")]), &map));
    doc.run("Знак ", &[]).run("\u{1}", &[special(), set(0x6A03, &word(kept))]).run(" в строке", &[]);
    end(&mut doc);
    let gone = set(0x0800, &[1]);
    doc.run("Текст ", &[]).run("старый", &[gone.clone()]).run("новый", &[]).run("\u{5}", &[special()]).ended(13, 0, &[], &[gone]).run(" в той же строке", &[]);
    end(&mut doc);
    let away = doc.data(&inline(&shaped(&[(0x4104, 1, ""), (0x0106, 8, ""), (0x0381, 0, "Далёкий вид")]), &[]));
    let rule = doc.data(&inline(&shaped(&[(0x03BF, 0x0800_0800, "")]), &[]));
    let art = doc.data(&inline(&shaped(&[(0x00C0, 0, "Вывеска")]), &[]));
    for at in [away, rule, art] { doc.run("\u{1}", &[special(), set(0x6A03, &word(at))]).end(0, &[]); }
    // Marks of notes: of one that is numbered, of one with a mark of its own, and of one at the end of the text.
    let noted = doc.at();
    doc.run("А", &[]).run("\u{2}", &[special()]).run(" и Б", &[]).run("** дальше", &[]).run("\u{2}", &[special()]);
    end(&mut doc);
    doc.close(0);
    let from = doc.at();
    doc.run("\u{2} Первая.", &[]).end(0, &[]).run("** Вторая.", &[]).end(0, &[]).para(0, "Её продолжение.").close(4);
    let (second, last) = (10, doc.at() - from);
    doc.run("\u{2} В конце.", &[]).end(0, &[]).close(5);
    let boxed = doc.at() - from - last;
    let text = doc.at();
    doc.para(0, "В рамке.").close(6);
    let words = doc.at() - text;
    doc.part(2, plex(&[noted + 1, noted + 6, from + 1], &[half(1).to_vec(), half(0).to_vec()])).part(3, plex(&[0, second, last, last + 1], &[]));
    doc.part(46, plex(&[noted + 15, from + 1], &[half(1).to_vec()])).part(47, plex(&[0, boxed, boxed + 1], &[]));
    doc.part(21, word97::strings(&["_T1"])).part(22, plex(&[chapter, from + 1], &[vec![0; 4]]));

    let at = doc.beside(&blip(&map));
    let known = record(2, 0xF007, &[&[0; 28][..], &word(at), &[0; 4]].concat());
    let group = record(15, 0xF003, &[shape(2, &[]), shape(3, &shaped(&[(0x4104, 1, ""), (0x0381, 0, "Карта берега")])), shape(4, &[])].concat());
    let hidden = shape(5, &shaped(&[(0x4104, 1, ""), (0x03BF, 0x2_0002, "")]));
    doc.part(50, [record(15, 0xF000, &record(31, 0xF001, &known)), vec![0], record(15, 0xF002, &record(15, 0xF003, &[shape(1, &[]), group, hidden].concat()))].concat());
    doc.part(40, plex(&[drawn, from + 1], &[[&word(2)[..], &[0; 22]].concat()]));
    let owner = |id: usize| [&[0; 14][..], &word(id), &[0; 4]].concat();
    doc.part(56, plex(&[0, words, words + 1], &[owner(4), owner(0)]));
    let root = 3 + doc.files.len() + 2;
    doc.files.extend([("Macros", 0, None), ("ObjectPool", 0, None), ("_1", root, None), ("_2", root, None)]);

    let book = opened(&doc.bytes());
    assert_eq!(book.remark(), "never run: macros, 2 objects; not shown: 1 comment, 1 deletion; not fetched: 1 thing outside the file");
    assert_eq!((0..book.chapters()).flat_map(|chapter| lines_of(&*book, chapter)).collect::<Vec<_>>(), [
        "| Verse: Глава", "Verse 1: Раздел", "| Title: Глава", "| > Text: Адрес: сюда, день 5", "> Text: [x][x][ ]юг((✓α", "> Text: Слово", "| Picture: [picture: Карта берега]", "| > Text: В рамке.",
        "| > Text: Знак [picture] в строке", "> Text: Текст новый в той же строке", "| Picture: [picture: Далёкий вид]", "| Text: * * *", "| > Text: Вывеска", "> Text: А[1] и Б[**] дальше[i]",
        "| Title: Notes", "| > Text: [1] Первая.", "> Text: ** Вторая.", "> Text: Её продолжение.", "> Text: [i] В конце.",
    ]);
    let all: Vec<Block> = (0..book.chapters()).flat_map(|chapter| book.chapter(chapter).0).collect();
    let of = |at: usize| match book.follow(links(&all[at])[0]) { Target::Place(place) => book.chapter(place.chapter).0.into_iter().find(|block| block.at == place.at).unwrap().text, Target::Outside(address) => address, other => format!("{:?}", other) };
    assert_eq!((of(0), of(3)), (String::from("Глава"), String::from("https://example.org/#a b")));
    let marks = links(&all[13]);
    assert_eq!(marks.iter().map(|&link| note_of(&*book, link)).collect::<Vec<_>>(), ["[1] Первая.", "** Вторая./Её продолжение.", "[i] В конце."]);
    assert_eq!(pictures_of(&*book).into_iter().map(|link| book.picture(link) == Some(map.clone())).collect::<Vec<_>>(), [true]);
}

#[test]
fn tables_sections_and_pieces_of_an_old_document() {
    let mut doc = old();
    let row = |doc: &mut Doc, cells: &[&str]| { for text in cells { doc.run(text, &[]).ended(7, 0, &in_table(&[]), &[]); } doc.ended(7, 0, &in_table(&[set(0x2417, &[1])]), &[]); };
    let inner = |says: &[Vec<u8>]| in_table(&[&[set(0x6649, &word(2))], says].concat());
    // A cell with a table in it is not shown on one line with the others.
    doc.run("До таблицы.", &[]).end(0, &in_table(&[]));
    for text in ["а", "б"] { doc.run(text, &[]).end(0, &inner(&[set(0x244B, &[1])])); }
    doc.end(0, &inner(&[set(0x244C, &[1])])).run("После неё.", &[]).ended(7, 0, &in_table(&[]), &[]).run("Рядом", &[]).ended(7, 0, &in_table(&[]), &[]).ended(7, 0, &in_table(&[set(0x2417, &[1])]), &[]);
    row(&mut doc, &["один", "два"]);
    // What is too long for the page that says it is in the stream of data.
    let says = [set(0x2416, &[1]), set(0x2403, &[1])].concat();
    let far = doc.data(&[&half(says.len())[..], &says].concat());
    doc.run("далеко", &[]).ended(7, 0, &[set(0x6646, &word(far))], &[]).run("близко", &[]).ended(7, 0, &in_table(&[]), &[]).ended(7, 0, &in_table(&[set(0x2417, &[1])]), &[]);
    // A page that begins within a paragraph, and one that ends with its section; the next section goes on.
    doc.run("Конец страницы\u{C}и начало", &[]).end(0, &[]).run("Раздел первый.", &[]).ended(12, 0, &[], &[]);
    let first = doc.at();
    doc.run("Раздел второй.", &[]).ended(12, 0, &[], &[]);
    let second = doc.at();
    doc.para(0, "Раздел третий.");
    let (own, other) = (doc.beside(&[&half(3)[..], &set(0x3009, &[2])].concat()), doc.beside(&[&half(3)[..], &set(0x3009, &[0])].concat()));
    // What is said of pieces: that they are of the middle and slanted, that they are bold, and that they were deleted.
    let mut from = doc.at();
    doc.longer = vec![[center(), set(0x0836, &[1])].concat()];
    for (says, text) in [(1, "косо"), (0x55 << 1 | 1 << 8, "жирно"), (0x41 << 1 | 1 << 8, "удалено")] {
        doc.run(text, &[]);
        if says != 1 { let to = doc.at(); doc.says.push((from, to, says)); }
        doc.end(0, &[]);
        if says == 1 { let to = doc.at(); doc.says.push((from, to, says)); }
        from = doc.at();
    }
    let all = doc.at();
    doc.part(6, plex(&[0, first, second, all], &[usize::MAX, own, other].map(|at| [&[0; 2][..], &word(at), &[0; 6]].concat())));
    let book = opened(&doc.bytes());
    assert_eq!((0..book.chapters()).flat_map(|chapter| lines_of(&*book, chapter)).collect::<Vec<_>>(), [
        "> Text: До таблицы.", "| Text: а │ б", "| > Text: После неё.", "> Text: Рядом", "| Text: один │ два", "Text: далеко │ близко", "| Verse: Конец страницы", "Verse: и начало",
        "| > Text: Раздел первый.", "| > Text: Раздел второй.", "> Text: Раздел третий.", "Text: косо", "> Text: жирно",
    ]);
    let last = book.chapter(book.chapters() - 1).0;
    let [slanted, bold] = &last[last.len() - 2..] else { unreachable!() };
    assert_eq!((slanted.align, toned(slanted, |tone| tone == Tone::Emphasis), toned(bold, |tone| tone == Tone::Strong)), (book::Align::Middle, vec![String::from("косо")], vec![String::from("жирно")]));
    assert_eq!(book.remark(), "not shown: 1 deletion");
}

#[test]
fn an_old_file_that_is_no_text_is_refused() {
    let refused = |bytes: &[u8]| formats::book(bytes.to_vec(), None, false, 4 << 20).err().expect("a refusal");
    let holds = |name: &'static str| refused(&word97::compound(&[(name, 0, Some(vec![7; 5000])), ("x", 0, Some(vec![1]))]));
    assert_eq!(["Workbook", "Book", "PowerPoint Document", "EncryptedPackage", "Contents"].map(holds), ["a spreadsheet, not a text", "a spreadsheet, not a text", "a presentation, not a text", "an encrypted document", "a file of an old office program that is not a text"]);
    let locked = word97::compound(&[("EncryptionInfo", 0, Some(vec![4; 900])), ("EncryptedPackage", 0, Some(vec![7; 5000])), ("WordDocument", 0, Some(vec![0; 4096]))]);
    kept("locked.docx", &locked);
    assert_eq!(refused(&locked), "an encrypted document");
    let of = |kind: usize, version: usize, flags: usize| { let mut main = vec![0; 4096]; for (at, value) in [(0, kind), (2, version), (10, flags)] { main[at..at + 2].copy_from_slice(&half(value)); } refused(&word97::compound(&[("WordDocument", 0, Some(main)), ("0Table", 0, Some(vec![0; 9]))])) };
    assert_eq!(of(0xA5EC, 0xC1, 0x100), "an encrypted document");
    assert_eq!(of(0xA5DC, 0x68, 0), "a document of Word 6 or 95: of the old ones, those of Word 97 to 2003 are read");
    assert_eq!((of(7, 0xC1, 0), of(0xA5EC, 0xC1, 0)), (String::from("the document is damaged: it does not begin as one"), String::from("the document is damaged: it does not say where its text is")));
    for mark in [b"\x9B\xA5", b"\xDB\xA5", b"\xDC\xA5"] { assert_eq!(refused(&[&mark[..], b"\x2D\0 and more"].concat()), "a document of an early Word: of the old ones, those of Word 97 to 2003 are read"); }
    // A file whose table of sectors has no room in its header; and one of which more is made than may be held.
    let of = |count: usize| { let mut long = old(); long.para(0, &"слово ".repeat(count)); formats::book(long.bytes(), None, false, 32 << 20) };
    let book = of(700_000).ok().expect("a document");
    assert_eq!(of(1_600_000).err().expect("a refusal"), making::full());
    assert_eq!((book.damaged(), (0..book.chapters()).map(|chapter| book.chapter(chapter).0.iter().map(|block| block.text.matches("слово").count()).sum::<usize>()).sum::<usize>()), (0, 700_000));
}

#[test]
fn long_old_documents_are_whole() {
    let line = vec![set(0x460B, &half(1)), set(0x260A, &[0])];
    for (kind, expected) in [(0, "словоидело".repeat(20_000)), (1, "словоидело".repeat(20_000)), (2, (1..=9000).map(|n| format!("{n}.словоидело")).collect::<String>()), (3, "слово│слово".repeat(8000)), (4, "словоидело".repeat(20_000))] {
        let mut doc = old();
        doc.para(1, "Начало");
        match kind {
            0 => for _ in 0..20_000 { doc.para(0, "слово и дело "); },
            1 => { doc.run(&"слово и дело ".repeat(20_000), &[set(0x0835, &[1])]).end(0, &[]); }
            2 => for _ in 0..9000 { doc.run("слово и дело", &[]).end(0, &line); },
            3 => for _ in 0..8000 { for _ in 0..2 { doc.run("слово", &[]).ended(7, 0, &in_table(&[]), &[]); } doc.ended(7, 0, &in_table(&[set(0x2417, &[1])]), &[]); },
            _ => for _ in 0..20_000 { doc.para(7, "слово и дело"); },
        }
        doc.para(1, "Конец");
        let book = opened(&doc.bytes());
        assert_eq!((book.damaged(), book.contents().len()), (0, 2));
        is_whole(&*book);
        let text: String = words_of(&*book).concat().chars().filter(|ch| !ch.is_whitespace()).collect();
        assert!(text == format!("Начало{expected}Конец"), "{}", &expected[..40]);
        assert!(book.chapters() > 3 && (0..book.chapters()).all(|chapter| book.weight(chapter) < 80 * 1024));
    }
}

#[test]
fn mutated_old_documents_are_read_without_a_crash() {
    let mut seed = 0x3C6E_F372_FE94_F82Bu64;
    let mut random = move |below: usize| { seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17; (seed >> 11) as usize % below.max(1) };
    let map = image("plain.jpg");
    let (mut read, mut whole) = (0, 0);
    for round in 0..5000 {
        let mut doc = old();
        let data: Vec<usize> = [inline(&shaped(&[(0x4104, 1, ""), (0x0381, 0, "Карта")]), &map), inline(&shaped(&[(0x00C0, 0, "Вывеска")]), &[]), form(1, 1, 0, &[]), form(2, 1, 0, &["а", "б"])].iter().map(|one| doc.data(one)).collect();
        let (mut notes, mut shapes) = (Vec::new(), Vec::new());
        for _ in 0..if round % 50 == 0 { 3000 } else { random(70) } {
            match random(12) {
                0..=4 => { doc.run(["маяк", " берег ", "слово и дело", "Far away", " PAGEREF a \\h ", "a\u{B}b", "\u{C}"][random(7)], &match random(8) { 0 => vec![set(0x0835, &[[1, 0, 0x80, 0x81][random(4)]])], 1 => vec![set(0x083C, &[1])], 2 => vec![set(0x0800, &[1])], 3 => vec![set(0x4A4F, &half(random(5)))], 4 => vec![set(0x4A30, &half(random(12)))], _ => vec![] }); }
                5 => { doc.run(["\u{13}", "\u{14}", "\u{15}", "\u{13} FORMCHECKBOX ", "\u{13} HYPERLINK \\l a \u{14}", "\u{5}"][random(6)], &[special()]); }
                6 => { doc.run("\u{1}", &[special(), set(0x6A03, &word(data[random(4)] + random(9) / 8)), set(0x0806, &[random(2) as u8])]); }
                7 => { notes.push(doc.at()); doc.run("\u{2}", &[special()]); }
                8 => { shapes.push(doc.at()); doc.run("\u{8}", &[special()]); }
                9 | 10 => { doc.end(random(11), &match random(5) { 0 => vec![set(0x460B, &half(random(6))), set(0x260A, &[random(10) as u8])], 1 => in_table(&[set(0x6649, &word(random(4))), set(0x244B, &[random(2) as u8]), set(0x244C, &[random(2) as u8])]), 2 => vec![set(0x2640, &[random(11) as u8])], _ => vec![] }); }
                _ => { doc.ended([7, 12][random(2)], 0, &in_table(&[set(0x2417, &[random(2) as u8])]), &[]); }
            }
        }
        let end = doc.end(0, &[]).close(0).at();
        doc.run("О слове.", &[]).end(0, &[]).run("О деле. \u{2}", &[special()]).end(0, &[]).close(5);
        let text = doc.at();
        doc.para(0, "В рамке.").run("\u{8}", &[special()]).end(0, &[]).close(6);
        let count = notes.len();
        doc.part(2, plex(&[notes, vec![end + 1]].concat(), &vec![half(random(2)).to_vec(); count])).part(3, plex(&[vec![0, 9], vec![text - end; count]].concat(), &[]));
        let count = shapes.len();
        doc.part(40, plex(&[shapes, vec![end + 1]].concat(), &vec![[&word(2)[..], &[0; 22]].concat(); count]));
        let at = doc.beside(&blip(&map));
        let known = record(2, 0xF007, &[&[0; 28][..], &word(at), &[0; 4]].concat());
        doc.part(50, [record(15, 0xF000, &record(31, 0xF001, &known)), vec![0], record(15, 0xF002, &record(15, 0xF003, &[shape(1, &[]), shape(2, &shaped(&[(0x4104, 1, "")]))].concat()))].concat());
        doc.part(56, plex(&[0, 9, 10], &[[&[0; 14][..], &word(2), &[0; 4]].concat(), vec![0; 22]]));
        let mut bytes = doc.bytes();
        // Of the damaged ones, some are damaged where the sizes and the places are.
        if round % 2 == 1 { for _ in 0..random(6) + 1 { let at = if random(2) == 0 { random(bytes.len()) } else { 512 + random(1536).min(bytes.len() - 513) }; bytes[at] = [random(256) as u8, 0, 1, 0xFF, bytes[at] ^ 1 << random(8)][random(5)]; } }
        let Ok(book) = formats::book(bytes, None, false, 4 << 20) else { continue };
        read += 1;
        whole += (is_whole(&*book) > 0) as usize;
        for link in pictures_of(&*book) { let _ = book.picture(link); }
        if round % 10 == 0 {
            let mut pager = Pager::new();
            pager.set(&*book, Setting { width: 20 + random(60), rows: 4 + random(30), columns: 1 + random(2), size: 0 });
            let mut pages = 1;
            while pager.next(&*book) { pages += 1; assert!(pages < 40_000); }
        }
    }
    assert!(read > 4000 && whole > 4000, "{} {}", read, whole);
}

// The sums of an archive's files set to what the files are.
fn mended(bytes: &mut [u8]) {
    let word = |bytes: &[u8], at: usize| bytes.get(at..at + 4).map_or(usize::MAX, |b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize);
    let Some(end) = bytes.windows(4).rposition(|part| part == b"PK\x05\x06") else { return };
    let mut at = word(bytes, end + 16);
    while bytes.get(at..at.saturating_add(46)).is_some_and(|entry| entry.starts_with(b"PK\x01\x02")) {
        let (size, name, file) = (word(bytes, at + 20), word(bytes, at + 28) & 0xFFFF, word(bytes, at + 42));
        let from = file.saturating_add(30 + name);
        if let Some(sum) = bytes.get(from..from.saturating_add(size)).map(|bytes| zip::crc32_update(0, bytes)) { bytes[at + 16..at + 20].copy_from_slice(&sum.to_le_bytes()); }
        at += 46 + name;
    }
}

#[test]
fn a_worker_and_its_program_understand_each_other() {
    use wire::{Call, End, Event, What};
    let calls = [
        Call::Event(0), Call::Event(u32::MAX), Call::Screen, Call::Show([1, 2, 65_535, 4]), Call::Words(What::Say, 7), Call::Words(What::Title, 0), Call::Words(What::Record, 9), Call::Words(What::First, 9), Call::Words(What::Looks, 1),
        Call::Types(true), Call::Types(false), Call::Forget(3), Call::End(End::Closed), Call::End(End::Shelf), Call::End(End::Take(5)), Call::End(End::Refused(40)),
    ];
    for (nth, call) in calls.into_iter().enumerate() {
        assert_eq!(Call::of(call.words()), Some(call));
        assert!(calls[..nth].iter().all(|other| other.words() != call.words()), "{call:?}");
    }
    // What is none of them is told.
    for words in [[0, 0], [0, 11], [0, usize::MAX], [5, 4 | 5 << 8], [5, 4 | usize::MAX << 8]] { assert_eq!(Call::of(words), None, "{words:?}"); }
    let pointer = input::Pointer { buttons: 0b101, wheel: -3, x: 1279, y: 799, ..Default::default() };
    for event in [Event::Nothing, Event::Key(0xFFFF_0123_4567), Event::Pointer(pointer), Event::Sized(1280, 800), Event::Sized(1, 1)] { assert_eq!(Event::of(event.words()), event); }

    let texts = ["", "Старый смотритель", "a\nb"];
    let mut room = wire::packed(texts);
    assert_eq!(wire::unpacked(&room, usize::MAX), texts);
    for length in 0..room.len() { assert!(wire::unpacked(&room[..length], usize::MAX).len() < 3); }
    // A room longer than what is in it; a length past its end.
    room.resize(4096, 0);
    assert_eq!(wire::unpacked(&room, 3), texts);
    assert!(wire::unpacked(&[0xFF; 64], 9).is_empty());
    // Words for the log and the title are a line, however they were written.
    assert_eq!(wire::line("a\nb\u{1b}[2J \u{9b}в".as_bytes(), 99), "a b [2J  в");
    assert_eq!(wire::line(b"\xFFabc", 2), "\u{FFFD}a");
}
