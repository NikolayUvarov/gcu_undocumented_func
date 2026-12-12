// UTF-8 span-tracking lexer for Marain M0 surface syntax.

use crate::span::{Diagnostic, Span};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TokenKind {
    // Keywords
    Module,
    Import,
    As,
    Type,
    Record,
    Enum,
    Resource,
    Effect,
    Handler,
    For,
    Contract,
    State,
    Rec,
    Fn,
    Let,
    If,
    Else,
    Match,
    Return,
    Perform,
    Handle,
    With,
    Move,
    Borrow,
    Freeze,
    Drop,
    Trap,
    True,
    False,
    Underscore,

    // Identifiers and literals
    Ident(String),
    Int(u64),
    Str(String),
    Bytes(Vec<u8>),

    // Punctuation and operators
    LParen,
    RParen,
    LBrace,
    RBrace,
    Comma,
    Semi,
    Colon,
    Dot,
    Pipe,
    OrOr,
    AndAnd,
    Arrow,
    FatArrow,
    Eq,
    EqEq,
    Bang,
    BangEq,
    Lt,
    Le,
    Gt,
    Ge,
    Plus,
    Minus,
    Star,
    Slash,
    Percent,
    Eof,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Token {
    pub kind: TokenKind,
    pub span: Span,
}

pub fn lex(source: &str) -> Result<Vec<Token>, Diagnostic> {
    let bytes = source.as_bytes();
    let mut tokens = Vec::new();
    let mut i = 0usize;
    let mut line = 1u32;
    let mut col = 1u32;

    while i < bytes.len() {
        let b = bytes[i];
        match b {
            b' ' | b'\t' | b'\r' => {
                i += 1;
                col += 1;
            }
            b'\n' => {
                i += 1;
                line += 1;
                col = 1;
            }
            b'/' if i + 1 < bytes.len() && bytes[i + 1] == b'/' => {
                while i < bytes.len() && bytes[i] != b'\n' {
                    let ch = source[i..].chars().next().unwrap();
                    i += ch.len_utf8();
                    col += 1;
                }
            }
            b'b' if i + 1 < bytes.len() && bytes[i + 1] == b'"' => {
                let start = i;
                let start_col = col;
                i += 2;
                col += 2;
                let mut buf = Vec::new();
                let mut closed = false;
                while i < bytes.len() {
                    let c = bytes[i];
                    if c == b'"' {
                        i += 1;
                        col += 1;
                        closed = true;
                        break;
                    }
                    if c == b'\n' {
                        return Err(Diagnostic::new(
                            "lex",
                            "UNTERMINATED_BYTES",
                            "unterminated byte string literal",
                            Some(Span::new(start, i, line, start_col)),
                        ));
                    }
                    if c == b'\\' {
                        let (esc, consumed) = parse_escape(bytes, i, line, col)?;
                        buf.push(esc);
                        i += consumed;
                        col += consumed as u32;
                    } else if c.is_ascii() {
                        buf.push(c);
                        i += 1;
                        col += 1;
                    } else {
                        return Err(Diagnostic::new(
                            "lex",
                            "NON_ASCII_BYTES",
                            "byte literal must contain ASCII bytes or \\xHH escapes",
                            Some(Span::new(i, i + 1, line, col)),
                        ));
                    }
                }
                if !closed {
                    return Err(Diagnostic::new(
                        "lex",
                        "UNTERMINATED_BYTES",
                        "unterminated byte string literal",
                        Some(Span::new(start, i, line, start_col)),
                    ));
                }
                tokens.push(Token {
                    kind: TokenKind::Bytes(buf),
                    span: Span::new(start, i, line, start_col),
                });
            }
            b'"' => {
                let start = i;
                let start_col = col;
                i += 1;
                col += 1;
                let mut s = String::new();
                let mut closed = false;
                while i < bytes.len() {
                    let c = bytes[i];
                    if c == b'"' {
                        i += 1;
                        col += 1;
                        closed = true;
                        break;
                    }
                    if c == b'\n' {
                        return Err(Diagnostic::new(
                            "lex",
                            "UNTERMINATED_STRING",
                            "unterminated string literal",
                            Some(Span::new(start, i, line, start_col)),
                        ));
                    }
                    if c == b'\\' {
                        let (esc, consumed) = parse_escape(bytes, i, line, col)?;
                        if esc > 0x7f {
                            return Err(Diagnostic::new(
                                "lex",
                                "NON_UTF8_ESCAPE",
                                "\\xHH escape in String literal must be valid ASCII; use Bytes literal b\"...\" for raw bytes",
                                Some(Span::new(i, i + consumed, line, col)),
                            ));
                        }
                        s.push(esc as char);
                        i += consumed;
                        col += consumed as u32;
                    } else {
                        let ch = source[i..].chars().next().unwrap();
                        s.push(ch);
                        i += ch.len_utf8();
                        col += 1;
                    }
                }
                if !closed {
                    return Err(Diagnostic::new(
                        "lex",
                        "UNTERMINATED_STRING",
                        "unterminated string literal",
                        Some(Span::new(start, i, line, start_col)),
                    ));
                }
                tokens.push(Token {
                    kind: TokenKind::Str(s),
                    span: Span::new(start, i, line, start_col),
                });
            }
            b'0'..=b'9' => {
                let start = i;
                let start_col = col;
                let val = if b == b'0' && i + 1 < bytes.len() && (bytes[i + 1] == b'x' || bytes[i + 1] == b'X') {
                    i += 2;
                    col += 2;
                    let hex_start = i;
                    while i < bytes.len() && (bytes[i].is_ascii_hexdigit() || bytes[i] == b'_') {
                        i += 1;
                        col += 1;
                    }
                    let cleaned: String = source[hex_start..i].chars().filter(|&c| c != '_').collect();
                    if cleaned.is_empty() {
                        return Err(Diagnostic::new(
                            "lex",
                            "INVALID_INT",
                            "empty hexadecimal integer literal",
                            Some(Span::new(start, i, line, start_col)),
                        ));
                    }
                    u64::from_str_radix(&cleaned, 16).map_err(|_| {
                        Diagnostic::new(
                            "lex",
                            "INT_OVERFLOW",
                            "hexadecimal integer literal exceeds 64-bit unsigned range",
                            Some(Span::new(start, i, line, start_col)),
                        )
                    })?
                } else {
                    while i < bytes.len() && (bytes[i].is_ascii_digit() || bytes[i] == b'_') {
                        i += 1;
                        col += 1;
                    }
                    let cleaned: String = source[start..i].chars().filter(|&c| c != '_').collect();
                    cleaned.parse::<u64>().map_err(|_| {
                        Diagnostic::new(
                            "lex",
                            "INT_OVERFLOW",
                            "decimal integer literal exceeds 64-bit unsigned range",
                            Some(Span::new(start, i, line, start_col)),
                        )
                    })?
                };
                tokens.push(Token {
                    kind: TokenKind::Int(val),
                    span: Span::new(start, i, line, start_col),
                });
            }
            b'A'..=b'Z' | b'a'..=b'z' | b'_' => {
                let start = i;
                let start_col = col;
                while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                    i += 1;
                    col += 1;
                }
                let word = &source[start..i];
                let kind = match word {
                    "_" => TokenKind::Underscore,
                    "module" => TokenKind::Module,
                    "import" => TokenKind::Import,
                    "as" => TokenKind::As,
                    "type" => TokenKind::Type,
                    "record" => TokenKind::Record,
                    "enum" => TokenKind::Enum,
                    "resource" => TokenKind::Resource,
                    "effect" => TokenKind::Effect,
                    "handler" => TokenKind::Handler,
                    "for" => TokenKind::For,
                    "contract" => TokenKind::Contract,
                    "state" => TokenKind::State,
                    "rec" => TokenKind::Rec,
                    "fn" => TokenKind::Fn,
                    "let" => TokenKind::Let,
                    "if" => TokenKind::If,
                    "else" => TokenKind::Else,
                    "match" => TokenKind::Match,
                    "return" => TokenKind::Return,
                    "perform" => TokenKind::Perform,
                    "handle" => TokenKind::Handle,
                    "with" => TokenKind::With,
                    "move" => TokenKind::Move,
                    "borrow" => TokenKind::Borrow,
                    "freeze" => TokenKind::Freeze,
                    "drop" => TokenKind::Drop,
                    "trap" => TokenKind::Trap,
                    "true" => TokenKind::True,
                    "false" => TokenKind::False,
                    _ => TokenKind::Ident(word.to_string()),
                };
                tokens.push(Token {
                    kind,
                    span: Span::new(start, i, line, start_col),
                });
            }
            _ => {
                let start = i;
                let start_col = col;
                let (kind, len) = match (b, bytes.get(i + 1).copied()) {
                    (b'-', Some(b'>')) => (TokenKind::Arrow, 2),
                    (b'=', Some(b'>')) => (TokenKind::FatArrow, 2),
                    (b'=', Some(b'=')) => (TokenKind::EqEq, 2),
                    (b'!', Some(b'=')) => (TokenKind::BangEq, 2),
                    (b'<', Some(b'=')) => (TokenKind::Le, 2),
                    (b'>', Some(b'=')) => (TokenKind::Ge, 2),
                    (b'|', Some(b'|')) => (TokenKind::OrOr, 2),
                    (b'&', Some(b'&')) => (TokenKind::AndAnd, 2),
                    (b'(', _) => (TokenKind::LParen, 1),
                    (b')', _) => (TokenKind::RParen, 1),
                    (b'{', _) => (TokenKind::LBrace, 1),
                    (b'}', _) => (TokenKind::RBrace, 1),
                    (b',', _) => (TokenKind::Comma, 1),
                    (b';', _) => (TokenKind::Semi, 1),
                    (b':', _) => (TokenKind::Colon, 1),
                    (b'.', _) => (TokenKind::Dot, 1),
                    (b'|', _) => (TokenKind::Pipe, 1),
                    (b'=', _) => (TokenKind::Eq, 1),
                    (b'!', _) => (TokenKind::Bang, 1),
                    (b'<', _) => (TokenKind::Lt, 1),
                    (b'>', _) => (TokenKind::Gt, 1),
                    (b'+', _) => (TokenKind::Plus, 1),
                    (b'-', _) => (TokenKind::Minus, 1),
                    (b'*', _) => (TokenKind::Star, 1),
                    (b'/', _) => (TokenKind::Slash, 1),
                    (b'%', _) => (TokenKind::Percent, 1),
                    _ => {
                        let ch = source[i..].chars().next().unwrap();
                        return Err(Diagnostic::new(
                            "lex",
                            "UNEXPECTED_CHAR",
                            format!("unexpected character {:?}", ch),
                            Some(Span::new(start, start + ch.len_utf8(), line, start_col)),
                        ));
                    }
                };
                i += len;
                col += len as u32;
                tokens.push(Token {
                    kind,
                    span: Span::new(start, i, line, start_col),
                });
            }
        }
    }

    tokens.push(Token {
        kind: TokenKind::Eof,
        span: Span::new(i, i, line, col),
    });
    Ok(tokens)
}

fn parse_escape(bytes: &[u8], pos: usize, line: u32, col: u32) -> Result<(u8, usize), Diagnostic> {
    if pos + 1 >= bytes.len() {
        return Err(Diagnostic::new(
            "lex",
            "INVALID_ESCAPE",
            "incomplete escape sequence",
            Some(Span::new(pos, pos + 1, line, col)),
        ));
    }
    match bytes[pos + 1] {
        b'\\' => Ok((b'\\', 2)),
        b'"' => Ok((b'"', 2)),
        b'n' => Ok((b'\n', 2)),
        b'r' => Ok((b'\r', 2)),
        b't' => Ok((b'\t', 2)),
        b'0' => Ok((0, 2)),
        b'x' => {
            if pos + 3 >= bytes.len() {
                return Err(Diagnostic::new(
                    "lex",
                    "INVALID_HEX_ESCAPE",
                    "incomplete \\xHH escape sequence",
                    Some(Span::new(pos, bytes.len(), line, col)),
                ));
            }
            let hi = (bytes[pos + 2] as char).to_digit(16);
            let lo = (bytes[pos + 3] as char).to_digit(16);
            match (hi, lo) {
                (Some(h), Some(l)) => Ok((((h << 4) | l) as u8, 4)),
                _ => Err(Diagnostic::new(
                    "lex",
                    "INVALID_HEX_ESCAPE",
                    "expected two hexadecimal digits after \\x",
                    Some(Span::new(pos, pos + 4, line, col)),
                )),
            }
        }
        other => Err(Diagnostic::new(
            "lex",
            "INVALID_ESCAPE",
            format!("unknown escape sequence \\{}", other as char),
            Some(Span::new(pos, pos + 2, line, col)),
        )),
    }
}
