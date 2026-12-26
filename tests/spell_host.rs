//! Host tests of the spelling (257-APP-0321): `mind::spell` with the words that `edit` has in it. The words here are spelled
//! wrong on purpose.
//!   rustc --edition=2021 -O --test tests/spell_host.rs -o /tmp/spell_host && /tmp/spell_host
extern crate alloc;

#[path = "../libmind/src/spell.rs"]
mod spell;

use spell::*;

const RUSSIAN: &[u8] = include_bytes!("../third_party/spell/ru.words");
const ENGLISH: &[u8] = include_bytes!("../third_party/spell/en.words");

fn speller() -> Speller { Speller::both().unwrap() }

#[test]
fn words_that_are_known() {
    let speller = speller();
    for text in ["Съешь же ещё этих мягких французских булок да выпей чаю", "Москва москвичи МОСКВА ПРИВЕТ КОШКА", "еще ещё всё все ёлка елка", "кое по русски нибудь", "хост хосты кэшем токенов репозитория микроядро",
                 "недоверенный недоверенного неподделываемые междоменное многокорневая трёхуровневый видеошлюзами", "The quick brown fox jumps over the lazy dog", "colour color organise organize behaviour center centre",
                 "don't it's we're maintainer's James's dogs' o'clock", "bootloader framebuffers untrusted unmapped preconfigured subcommand", "NASA HTTP ЦПУ IT's", "London Paris Python", "a я x", "über naïve ґанок"] {
        for word in text.split(' ') { assert!(speller.knows(word), "{}", word); }
    }
    assert!(speller.knows("за\u{301}мок") && speller.knows("пере\u{AD}нос") && speller.knows("don’t"));
    assert_eq!((plain("за\u{301}мок"), plain("don’t")), ("замок".into(), "don't".into()));
}

#[test]
fn words_that_are_not() {
    let speller = speller();
    for text in ["превет карова малоко зделать незнаю невиноват нерисую вообщем координально", "москва лондон петя", "recieve teh untill seperate definately alot wich", "london", "пРивет ПРИВЕД бельёа", "cлово окнo", "unfortunatly reciever misteak",
                 "ghbdtn руддщ", "NATINOAL"] {
        for word in text.split(' ') { assert!(!speller.knows(word), "{}", word); }
    }
    assert_eq!([script("слово"), script("word"), script("cлово"), script("naïve"), script("don't")], [Script::Russian, Script::Latin, Script::Both, Script::Other, Script::Latin]);
}

#[test]
fn what_may_have_been_meant() {
    let speller = speller();
    // The one meant comes first.
    for (wrong, right) in [("превет", "привет"), ("карова", "корова"), ("малоко", "молоко"), ("зделать", "сделать"), ("незнаю", "не знаю"), ("москва", "Москва"), ("Превет", "Привет"), ("ПРЕВЕТ", "ПРИВЕТ"), ("ктото", "кто-то"), ("какойнибудь", "какой-нибудь"),
                           ("изза", "из-за"), ("порусски", "по-русски"), ("cлово", "слово"), ("Mосква", "Москва"), ("ghbdtn", "привет"), ("руддщ", "hello"), ("recieve", "receive"), ("teh", "the"), ("seperate", "separate"),
                           ("definately", "definitely"), ("dont", "don't"), ("untill", "until"), ("пРивет", "привет"), ("агенство", "агентство"), ("програма", "программа"), ("руский", "русский"), ("чуство", "чувство"), ("координально", "кардинально"), ("вообщем", "в общем")] {
        assert_eq!(speller.suggest(wrong).first().map(String::as_str), Some(right), "{}: {:?}", wrong, speller.suggest(wrong));
    }
    // Among the others.
    for (wrong, right) in [("wich", "which"), ("alot", "a lot"), ("thier", "their"), ("adress", "address"), ("прийдти", "прийти"), ("accomodate", "accommodate")] {
        assert!(speller.suggest(wrong).iter().any(|one| one == right), "{}: {:?}", wrong, speller.suggest(wrong));
    }
    for wrong in ["превет", "карова", "teh", "ььььь", "x", "", "qqqqqqqqqq", &"а".repeat(300)] {
        let given = speller.suggest(wrong);
        assert!(given.len() <= SUGGESTED && given.iter().all(|one| one.split([' ', '-']).all(|part| speller.knows(part))), "{}: {:?}", wrong, given);
    }
    assert!(speller.suggest("naïvee").is_empty());
}

#[test]
fn the_users_own_words() {
    let mut speller = speller();
    assert!(!speller.knows("Зюмбрик"));
    speller.own.push("зюмбрик".into());
    assert!(speller.knows("Зюмбрик") && speller.knows("зюмбрик") && speller.knows("ЗЮМБРИК") && !speller.knows("зюмбрика"));
}

#[test]
fn a_file_that_is_not_one() {
    for bad in [&b""[..], b"MINDSPL1", b"MINDSPL2\x01\x00\x00\x00\x02\x00\x00\x00a\x00\x00\x00\x00\x00\x00\x00\x00\x00", &RUSSIAN[..RUSSIAN.len() - 1]] { assert!(Words::new(bad).is_none()); }
    // Cut or with other steps in it, it still says something and ends.
    for cut in [200, 1000, 40_000] {
        let speller = Speller::new(&RUSSIAN[..RUSSIAN.len() / 4 / cut * cut * 4 - 4 * cut + 2 * RUSSIAN[8] as usize % 4], ENGLISH);
        if let Some(speller) = speller { speller.knows("привет"); speller.suggest("превет"); }
    }
}

#[test]
fn letters_of_two_signs() {
    let speller = speller();
    // As a Mac names files, and as some programs write.
    for word in ["мои\u{306}", "е\u{308}жик", "И\u{306}од", "Е\u{308}ЛКА", "за\u{301}мок", "сло\u{AD}во", "don’t"] { assert!(speller.knows(word), "{word}"); }
    assert_eq!(plain("И\u{306}е\u{308}з\u{306}и\u{301}"), "Йёз\u{306}и");
    assert_eq!(small("И\u{306}ОД Don’t"), "йод don't");
}

/// Words of a part of a text are those of the whole one that are partly in it.
#[test]
fn words_of_a_part() {
    let long = "слово".repeat(40);
    let text = format!("Alpha, бета (gamma) http://a.b/delta x.rs «епсилон»-zeta {long} ета's e.g. theta\u{301}.\nиота {long}kappa lambda-мю ни кси").repeat(3);
    let of = |text: &[u8]| { let mut all = Vec::new(); words(text, |at, word| all.push((at, word.to_string()))); all };
    let all = of(text.as_bytes());
    assert!(all.len() > 30);
    let bounds: Vec<usize> = text.char_indices().map(|(at, _)| at).chain([text.len()]).collect();
    for from in bounds.iter().step_by(3) {
        for to in bounds.iter().filter(|to| *to > from).step_by(7) {
            let (low, high) = (bounds.iter().rfind(|at| **at + NEAR <= *from).copied().unwrap_or(0), bounds.iter().find(|at| **at >= to + NEAR).copied().unwrap_or(text.len()));
            let mut part = Vec::new();
            words_within(&text.as_bytes()[low..high], from - low, to - low, |at, word| part.push((low + at, word.to_string())));
            // Others beside them may come too, but none twice and none that is not one.
            for word in &part { assert!(all.contains(word), "{from}..{to}: {word:?}"); }
            for word in all.iter().filter(|(at, word)| at < to && at + word.len() > *from) { assert!(part.contains(word), "{from}..{to}: no {word:?}"); }
        }
    }
}
