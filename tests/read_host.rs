//! Host tests of `read`, the reader of texts (266-APP-0274): the encodings guessed and decoded, a text's lines joined
//! into paragraphs, words broken at a line's end, pages, words found, and what is kept of a text.
//! Run: rustc --edition=2021 -O -C debug-assertions=on --test tests/read_host.rs -o <out> && <out>
extern crate alloc;
extern crate self as mind;

#[allow(dead_code)]
#[path = "../libmind/src/json.rs"]
mod json;
#[allow(dead_code)]
#[path = "../libmind/src/sha256.rs"]
mod sha256;
#[path = "../read/src/book.rs"]
mod book;
#[path = "../read/src/charset.rs"]
mod charset;
#[path = "../read/src/find.rs"]
mod find;
#[path = "../read/src/hyphen.rs"]
mod hyphen;
#[path = "../read/src/keep.rs"]
mod keep;
#[path = "../read/src/layout.rs"]
mod layout;
#[path = "../read/src/pages.rs"]
mod pages;
#[path = "../read/src/text.rs"]
mod text;

use book::{Block, Book, Place};
use charset::Charset;
use hyphen::Hyphens;
use layout::{Kind, Laid};
use pages::{Pager, Setting, Spot};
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
    for charset in charset::ALL {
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
            assert!(text.joins(), "column {}", column);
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
    assert!(!text.joins());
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
    assert!(text.joins());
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
    let laid = Laid::new(&[block], 0, width, &Hyphens::new());
    laid.lines.iter().map(|line| " ".repeat(line.indent) + &laid.shown(line).map(|c| c.1).collect::<String>() + if line.hyphen { "-" } else { "" }).collect()
}

#[test]
fn lines_fit_and_nothing_is_lost() {
    for width in [1, 2, 5, 11, 20, 33, 40, 66, 200] {
        for paragraph in STORY.split('\n').filter(|p| !p.is_empty()) {
            for indent in [false, true] {
                let got = lines(Block { text: paragraph.into(), indent, ..Block::default() }, width);
                assert!(got.iter().all(|l| l.chars().count() <= width), "{} {:?}", width, got);
                let laid = Laid::new(&[Block { text: paragraph.into(), indent, ..Block::default() }], 0, width, &Hyphens::new());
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
    for setting in [Setting { width: 40, rows: 11, columns: 1 }, Setting { width: 66, rows: 20, columns: 2 }] {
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
    pager.set(&book, Setting { width: 66, rows: 20, columns: 1 });
    pager.go_thousandths(&book, 374);
    let (place, near) = (pager.place(), pager.thousandths(&book));
    assert!((373..=374).contains(&near), "{}", near);
    for width in [30, 120, 66] {
        pager.set(&book, Setting { width, rows: 9, columns: 1 });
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
    // The only one, from after it.
    let small = Text::new("одно слово".into(), None, false);
    assert!(matches!(find::find(&small, "слово", Place { chapter: 0, at: 7 }, false), Some((hit, true)) if hit.from == 5));
    // Found over a line's end of the file.
    let file = Text::new(broken(STORY, 60).into_bytes(), None, false);
    for words in STORY.split('\n').filter(|p| !p.is_empty()) { assert!(find::find(&file, words, start, false).is_some()); }
    // The page goes to what was found, and stays when it is on it.
    let mut pager = Pager::new();
    pager.set(&book, Setting { width: 66, rows: 20, columns: 1 });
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
        path: "data/книги/a \"b\"\\c.txt".into(), charset: Some(Charset::Koi8R), as_is: true, place: Place { chapter: 3, at: 1234 }, thousandths: 374, seen: 1_798_000_000,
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
        for charset in [None, Some(charset::ALL[round % 6])] {
            let book = Text::new(bytes.clone(), charset, round % 3 == 0);
            let setting = Setting { width: 1 + next() as usize % 90, rows: 1 + next() as usize % 40, columns: 1 + next() as usize % 2 };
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
