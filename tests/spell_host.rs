//! Host tests of the spelling (257-APP-0321): `mind::spell` with the words that `edit` has in it. The words here are spelled
//! wrong on purpose.
//!   rustc --edition=2021 -O --test tests/spell_host.rs -o /tmp/spell_host && /tmp/spell_host
extern crate alloc;

#[path = "../libmind/src/spell.rs"]
mod spell;

use spell::{plain, script, Script, Speller, Words, SUGGESTED};

const RUSSIAN: &[u8] = include_bytes!("../third_party/spell/ru.words");
const ENGLISH: &[u8] = include_bytes!("../third_party/spell/en.words");

fn speller() -> Speller { Speller::new(RUSSIAN, ENGLISH).unwrap() }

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
