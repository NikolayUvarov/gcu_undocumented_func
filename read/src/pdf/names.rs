//! The names that fonts in PDF files call their glyphs by, and the codes that stand for them: the encodings of ISO 32000-1,
//! Annex D, the standard names of CFF (Adobe Technical Note 5176, Appendix A) and the Adobe Glyph List.

/// The names of codes 32 to 255 in WinAnsiEncoding; a code that means nothing there is a bullet.
const WIN: &str = "space exclam quotedbl numbersign dollar percent ampersand quotesingle parenleft parenright asterisk plus comma hyphen period slash zero one two three four five six seven eight nine colon \
    semicolon less equal greater question at A B C D E F G H I J K L M N O P Q R S T U V W X Y Z bracketleft backslash bracketright asciicircum underscore grave a b c d e f g h i j k l m n o p q \
    r s t u v w x y z braceleft bar braceright asciitilde bullet Euro bullet quotesinglbase florin quotedblbase ellipsis dagger daggerdbl circumflex perthousand Scaron guilsinglleft OE bullet \
    Zcaron bullet bullet quoteleft quoteright quotedblleft quotedblright bullet endash emdash tilde trademark scaron guilsinglright oe bullet zcaron Ydieresis space exclamdown cent sterling \
    currency yen brokenbar section dieresis copyright ordfeminine guillemotleft logicalnot hyphen registered macron degree plusminus twosuperior threesuperior acute mu paragraph periodcentered \
    cedilla onesuperior ordmasculine guillemotright onequarter onehalf threequarters questiondown Agrave Aacute Acircumflex Atilde Adieresis Aring AE Ccedilla Egrave Eacute Ecircumflex Edieresis \
    Igrave Iacute Icircumflex Idieresis Eth Ntilde Ograve Oacute Ocircumflex Otilde Odieresis multiply Oslash Ugrave Uacute Ucircumflex Udieresis Yacute Thorn germandbls agrave aacute \
    acircumflex atilde adieresis aring ae ccedilla egrave eacute ecircumflex edieresis igrave iacute icircumflex idieresis eth ntilde ograve oacute ocircumflex otilde odieresis divide oslash \
    ugrave uacute ucircumflex udieresis yacute thorn ydieresis";
/// The same in MacRomanEncoding.
const MAC: &str = "space exclam quotedbl numbersign dollar percent ampersand quotesingle parenleft parenright asterisk plus comma hyphen period slash zero one two three four five six seven eight nine colon \
    semicolon less equal greater question at A B C D E F G H I J K L M N O P Q R S T U V W X Y Z bracketleft backslash bracketright asciicircum underscore grave a b c d e f g h i j k l m n o p q \
    r s t u v w x y z braceleft bar braceright asciitilde DEL Adieresis Aring Ccedilla Eacute Ntilde Odieresis Udieresis aacute agrave acircumflex adieresis atilde aring ccedilla eacute egrave \
    ecircumflex edieresis iacute igrave icircumflex idieresis ntilde oacute ograve ocircumflex odieresis otilde uacute ugrave ucircumflex udieresis dagger degree cent sterling section bullet \
    paragraph germandbls registered copyright trademark acute dieresis notequal AE Oslash infinity plusminus lessequal greaterequal yen mu partialdiff summation product pi integral ordfeminine \
    ordmasculine Omega ae oslash questiondown exclamdown logicalnot radical florin approxequal Delta guillemotleft guillemotright ellipsis space Agrave Atilde Otilde OE oe endash emdash \
    quotedblleft quotedblright quoteleft quoteright divide lozenge ydieresis Ydieresis fraction currency guilsinglleft guilsinglright fi fl daggerdbl periodcentered quotesinglbase quotedblbase \
    perthousand Acircumflex Ecircumflex Aacute Edieresis Egrave Iacute Icircumflex Idieresis Igrave Oacute Ocircumflex apple Ograve Uacute Ucircumflex Ugrave dotlessi circumflex tilde macron \
    breve dotaccent ring cedilla hungarumlaut ogonek caron";
/// Names 0 to 390 of CFF, by number.
const CFF: &str = ".notdef space exclam quotedbl numbersign dollar percent ampersand quoteright parenleft parenright asterisk plus comma hyphen period slash zero one two three four five six seven eight nine \
    colon semicolon less equal greater question at A B C D E F G H I J K L M N O P Q R S T U V W X Y Z bracketleft backslash bracketright asciicircum underscore quoteleft a b c d e f g h i j k l \
    m n o p q r s t u v w x y z braceleft bar braceright asciitilde exclamdown cent sterling fraction yen florin section currency quotesingle quotedblleft guillemotleft guilsinglleft \
    guilsinglright fi fl endash dagger daggerdbl periodcentered paragraph bullet quotesinglbase quotedblbase quotedblright guillemotright ellipsis perthousand questiondown grave acute circumflex \
    tilde macron breve dotaccent dieresis ring cedilla hungarumlaut ogonek caron emdash AE ordfeminine Lslash Oslash OE ordmasculine ae dotlessi lslash oslash oe germandbls onesuperior \
    logicalnot mu trademark Eth onehalf plusminus Thorn onequarter divide brokenbar degree thorn threequarters twosuperior registered minus eth multiply threesuperior copyright Aacute \
    Acircumflex Adieresis Agrave Aring Atilde Ccedilla Eacute Ecircumflex Edieresis Egrave Iacute Icircumflex Idieresis Igrave Ntilde Oacute Ocircumflex Odieresis Ograve Otilde Scaron Uacute \
    Ucircumflex Udieresis Ugrave Yacute Ydieresis Zcaron aacute acircumflex adieresis agrave aring atilde ccedilla eacute ecircumflex edieresis egrave iacute icircumflex idieresis igrave ntilde \
    oacute ocircumflex odieresis ograve otilde scaron uacute ucircumflex udieresis ugrave yacute ydieresis zcaron exclamsmall Hungarumlautsmall dollaroldstyle dollarsuperior ampersandsmall \
    Acutesmall parenleftsuperior parenrightsuperior twodotenleader onedotenleader zerooldstyle oneoldstyle twooldstyle threeoldstyle fouroldstyle fiveoldstyle sixoldstyle sevenoldstyle \
    eightoldstyle nineoldstyle commasuperior threequartersemdash periodsuperior questionsmall asuperior bsuperior centsuperior dsuperior esuperior isuperior lsuperior msuperior nsuperior \
    osuperior rsuperior ssuperior tsuperior ff ffi ffl parenleftinferior parenrightinferior Circumflexsmall hyphensuperior Gravesmall Asmall Bsmall Csmall Dsmall Esmall Fsmall Gsmall Hsmall \
    Ismall Jsmall Ksmall Lsmall Msmall Nsmall Osmall Psmall Qsmall Rsmall Ssmall Tsmall Usmall Vsmall Wsmall Xsmall Ysmall Zsmall colonmonetary onefitted rupiah Tildesmall exclamdownsmall \
    centoldstyle Lslashsmall Scaronsmall Zcaronsmall Dieresissmall Brevesmall Caronsmall Dotaccentsmall Macronsmall figuredash hypheninferior Ogoneksmall Ringsmall Cedillasmall questiondownsmall \
    oneeighth threeeighths fiveeighths seveneighths onethird twothirds zerosuperior foursuperior fivesuperior sixsuperior sevensuperior eightsuperior ninesuperior zeroinferior oneinferior \
    twoinferior threeinferior fourinferior fiveinferior sixinferior seveninferior eightinferior nineinferior centinferior dollarinferior periodinferior commainferior Agravesmall Aacutesmall \
    Acircumflexsmall Atildesmall Adieresissmall Aringsmall AEsmall Ccedillasmall Egravesmall Eacutesmall Ecircumflexsmall Edieresissmall Igravesmall Iacutesmall Icircumflexsmall Idieresissmall \
    Ethsmall Ntildesmall Ogravesmall Oacutesmall Ocircumflexsmall Otildesmall Odieresissmall OEsmall Oslashsmall Ugravesmall Uacutesmall Ucircumflexsmall Udieresissmall Yacutesmall Thornsmall \
    Ydieresissmall 001.000 001.001 001.002 001.003 Black Bold Book Light Medium Regular Roman Semibold";
/// Characters of codes 32 to 255 in the fonts Symbol and ZapfDingbats.
const SYMBOL: &str = " !∀#∃%&∋()∗+,−./0123456789:;<=>?≅ΑΒΧ∆ΕΦΓΗΙϑΚΛΜΝΟΠΘΡΣΤΥςΩΞΨΖ[∴]⊥_\u{F8E5}αβχδεφγηιϕκλμνοπθρστυϖωξψζ{|}∼\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0€ϒ′≤⁄∞ƒ♣♦♥♠↔←↑→↓°±″≥×∝∂•÷≠≡≈…\u{F8E6}\u{F8E7}↵ℵℑℜ℘⊗⊕∅∩∪⊃⊇⊄⊂⊆∈∉∠∇\u{F6DA}\u{F6D9}\u{F6DB}∏√⋅¬∧∨⇔⇐⇑⇒⇓◊〈\u{F8E8}\u{F8E9}\u{F8EA}∑\u{F8EB}\u{F8EC}\u{F8ED}\u{F8EE}\u{F8EF}\u{F8F0}\u{F8F1}\u{F8F2}\u{F8F3}\u{F8F4}ð〉∫⌠\u{F8F5}⌡\u{F8F6}\u{F8F7}\u{F8F8}\u{F8F9}\u{F8FA}\u{F8FB}\u{F8FC}\u{F8FD}\u{F8FE}ÿ";
const DINGBATS: &str = " ✁✂✃✄☎✆✇✈✉☛☞✌✍✎✏✐✑✒✓✔✕✖✗✘✙✚✛✜✝✞✟✠✡✢✣✤✥✦✧★✩✪✫✬✭✮✯✰✱✲✳✴✵✶✷✸✹✺✻✼✽✾✿❀❁❂❃❄❅❆❇❈❉❊❋●❍■❏❐❑❒▲▼◆❖◗❘❙❚❛❜❝❞\0❨❩❪❫❬❭❮❯❰❱❲❳❴❵\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\u{A0}❡❢❣❤❥❦❧♣♦♥♠①②③④⑤⑥⑦⑧⑨⑩❶❷❸❹❺❻❼❽❾❿➀➁➂➃➄➅➆➇➈➉➊➋➌➍➎➏➐➑➒➓➔→↔↕➘➙➚➛➜➝➞➟➠➡➢➣➤➥➦➧➨➩➪➫➬➭➮➯ð➱➲➳➴➵➶➷➸➹➺➻➼➽➾ÿ";

/// The Adobe Glyph List as Adobe gives it out, sorted by name.
const LIST: &str = include_str!("../../../third_party/adobe-glyph-list/glyphlist.txt");

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Base { Standard, Win, Mac, /** Codes that are characters of the fonts Symbol and ZapfDingbats. */ Symbol, Dingbats }

/// The name of name number `n` of CFF, for the first 391.
pub fn cff(n: usize) -> Option<&'static str> { CFF.split(' ').nth(n) }
/// The number of a name of CFF.
pub fn cff_number(name: &str) -> Option<usize> { CFF.split(' ').position(|one| one == name) }

/// What a code is called in an encoding; none in those of the two fonts, which have characters instead.
pub fn named(base: Base, code: u8) -> Option<&'static str> {
    let nth = (code as usize).checked_sub(32)?;
    let name = match base {
        Base::Win => WIN.split(' ').nth(nth)?,
        Base::Mac => MAC.split(' ').nth(nth)?,
        Base::Standard => cff(mind::cff::standard(code as usize) as usize)?,
        _ => return None,
    };
    (!matches!(name, ".notdef" | "DEL")).then_some(name)
}

/// The character a code stands for by an encoding alone.
pub fn character(base: Base, code: u8) -> Option<char> {
    let nth = (code as usize).checked_sub(32)?;
    match base { Base::Symbol => SYMBOL, Base::Dingbats => DINGBATS, _ => return of_name(named(base, code)?) }.chars().nth(nth).filter(|&c| c != '\0')
}

/// The character that a glyph's name means: by the list, by a number in it (`uni0416`, `u1F600`), without what follows a
/// dot (`a.swash`). Of a name of several only the first.
pub fn of_name(name: &str) -> Option<char> {
    let name = name.split(['.', '_']).next().filter(|name| !name.is_empty())?;
    let hexadecimal = |digits: &str| if digits.len() >= 4 && digits.bytes().all(|b| b.is_ascii_hexdigit()) { u32::from_str_radix(digits.get(..4.max(digits.len().min(6)))?, 16).ok().and_then(char::from_u32) } else { None };
    listed(name).or_else(|| name.strip_prefix("uni").and_then(|digits| hexadecimal(digits.get(..4)?))).or_else(|| name.strip_prefix('u').and_then(hexadecimal))
}

fn listed(name: &str) -> Option<char> {
    // The line around the middle of what is left tells where to go on.
    let (mut low, mut high) = (0, LIST.len());
    while low < high {
        let middle = (low + high) / 2;
        let from = LIST.as_bytes()[..middle].iter().rposition(|&b| b == b'\n').map_or(0, |at| at + 1).max(low);
        let to = LIST.as_bytes()[from..].iter().position(|&b| b == b'\n').map_or(LIST.len(), |at| from + at);
        let line = &LIST[from..to];
        let own = if line.starts_with('#') { None } else { line.split_once(';') };
        match own.map(|own| (own.0.cmp(name), own.1)) {
            Some((core::cmp::Ordering::Equal, code)) => return u32::from_str_radix(code.get(..4)?, 16).ok().and_then(char::from_u32),
            Some((core::cmp::Ordering::Greater, _)) => high = from,
            Some(_) => low = to + 1,
            // Remarks are at the beginning, and one is at the end.
            None => if from > LIST.len() / 2 { high = from; } else { low = to + 1; },
        }
    }
    None
}
