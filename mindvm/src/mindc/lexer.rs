//! Deterministic `#![no_std]` lexer for `MindApp` (`.ma`) with `file:line:col` span tracking.

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

use super::ast::{FloatSuffix, IntSuffix, Span};
use super::MindcError;

#[derive(Clone, Debug, PartialEq)]
pub enum TokKind {
    // Keywords
    App,
    Version,
    Title,
    Fuel,
    MemoryPages,
    StateSchema,
    Require,
    Import,
    Pub,
    Const,
    Static,
    VarKw,
    Struct,
    Fn,
    Let,
    Mut,
    If,
    Else,
    While,
    For,
    In,
    Break,
    Continue,
    Return,
    As,
    True,
    False,
    Ro,
    Rw,
    Degrade,
    Optional,

    // Identifiers and literals
    Ident(String),
    Int(i64, Option<IntSuffix>),
    Float(f64, Option<FloatSuffix>),
    Str(String),
    Bytes(Vec<u8>),

    // Punctuation & operators
    At,         // @
    LParen,     // (
    RParen,     // )
    LBrace,     // {
    RBrace,     // }
    LBracket,   // [
    RBracket,   // ]
    Comma,      // ,
    Semi,       // ;
    Colon,      // :
    ColonColon, // ::
    Arrow,      // ->
    Dot,        // .
    DotDot,     // ..
    Assign,     // =
    PlusEq,     // +=
    MinusEq,    // -=
    StarEq,     // *=
    SlashEq,    // /=
    EqEq,       // ==
    BangEq,     // !=
    Lt,         // <
    Le,         // <=
    Gt,         // >
    Ge,         // >=
    Plus,       // +
    Minus,      // -
    Star,       // *
    Slash,      // /
    Percent,    // %
    Amp,        // &
    AmpAmp,     // &&
    Pipe,       // |
    PipePipe,   // ||
    Caret,      // ^
    Shl,        // <<
    Shr,        // >>
    Bang,       // !
    Eof,
}

#[derive(Clone, Debug)]
pub struct Token {
    pub kind: TokKind,
    pub span: Span,
}

pub fn tokenize(file_idx: usize, file_name: &str, src: &str) -> Result<Vec<Token>, MindcError> {
    let bytes = src.as_bytes();
    let mut pos = 0usize;
    let mut line = 1u32;
    let mut col = 1u32;
    let mut out = Vec::new();

    let err = |ln: u32, cl: u32, msg: String| -> MindcError {
        MindcError::new(file_name, Span { file_idx, line: ln, col: cl }, msg)
    };

    while pos < bytes.len() {
        let b = bytes[pos];
        if b == b' ' || b == b'\t' || b == b'\r' {
            pos += 1;
            col += 1;
            continue;
        }
        if b == b'\n' {
            pos += 1;
            line += 1;
            col = 1;
            continue;
        }
        // Line comment `// ...`
        if b == b'/' && pos + 1 < bytes.len() && bytes[pos + 1] == b'/' {
            pos += 2;
            col += 2;
            while pos < bytes.len() && bytes[pos] != b'\n' {
                pos += 1;
                col += 1;
            }
            continue;
        }
        // Block comment `/* ... */`
        if b == b'/' && pos + 1 < bytes.len() && bytes[pos + 1] == b'*' {
            let start_line = line;
            let start_col = col;
            pos += 2;
            col += 2;
            let mut closed = false;
            while pos + 1 < bytes.len() {
                if bytes[pos] == b'*' && bytes[pos + 1] == b'/' {
                    pos += 2;
                    col += 2;
                    closed = true;
                    break;
                }
                if bytes[pos] == b'\n' {
                    line += 1;
                    col = 1;
                } else {
                    col += 1;
                }
                pos += 1;
            }
            if !closed {
                return Err(err(start_line, start_col, "unterminated block comment `/*`".to_string()));
            }
            continue;
        }

        let span = Span {
            file_idx,
            line,
            col,
        };

        // Byte string literal `b"..."`
        if b == b'b' && pos + 1 < bytes.len() && bytes[pos + 1] == b'"' {
            pos += 2;
            col += 2;
            let raw = lex_escaped_bytes(bytes, &mut pos, &mut line, &mut col, file_name, file_idx, span)?;
            out.push(Token {
                kind: TokKind::Bytes(raw),
                span,
            });
            continue;
        }

        // String literal `"..."`
        if b == b'"' {
            pos += 1;
            col += 1;
            let raw = lex_escaped_bytes(bytes, &mut pos, &mut line, &mut col, file_name, file_idx, span)?;
            let s = core::str::from_utf8(&raw).map_err(|_| {
                err(span.line, span.col, "string literal is not valid UTF-8 (use b\"...\" for raw bytes)".to_string())
            })?;
            out.push(Token {
                kind: TokKind::Str(s.to_string()),
                span,
            });
            continue;
        }

        // Number literal (integer or float)
        if b.is_ascii_digit() {
            let tok = lex_number(src, bytes, &mut pos, &mut col, file_name, span)?;
            out.push(tok);
            continue;
        }

        // Identifier or keyword
        if b.is_ascii_alphabetic() || b == b'_' {
            let start = pos;
            while pos < bytes.len() && (bytes[pos].is_ascii_alphanumeric() || bytes[pos] == b'_') {
                pos += 1;
                col += 1;
            }
            let word = &src[start..pos];
            let kind = match word {
                "app" => TokKind::App,
                "version" => TokKind::Version,
                "title" => TokKind::Title,
                "fuel" => TokKind::Fuel,
                "memory_pages" => TokKind::MemoryPages,
                "state_schema" => TokKind::StateSchema,
                "require" => TokKind::Require,
                "import" => TokKind::Import,
                "pub" => TokKind::Pub,
                "const" => TokKind::Const,
                "static" => TokKind::Static,
                "var" => TokKind::VarKw,
                "struct" => TokKind::Struct,
                "fn" => TokKind::Fn,
                "let" => TokKind::Let,
                "mut" => TokKind::Mut,
                "if" => TokKind::If,
                "else" => TokKind::Else,
                "while" => TokKind::While,
                "for" => TokKind::For,
                "in" => TokKind::In,
                "break" => TokKind::Break,
                "continue" => TokKind::Continue,
                "return" => TokKind::Return,
                "as" => TokKind::As,
                "true" => TokKind::True,
                "false" => TokKind::False,
                "ro" => TokKind::Ro,
                "rw" => TokKind::Rw,
                "degrade" => TokKind::Degrade,
                "optional" => TokKind::Optional,
                _ => TokKind::Ident(word.to_string()),
            };
            out.push(Token { kind, span });
            continue;
        }

        // Multi-character operators
        let next = bytes.get(pos + 1).copied().unwrap_or(0);
        let two = match (b, next) {
            (b':', b':') => Some(TokKind::ColonColon),
            (b'-', b'>') => Some(TokKind::Arrow),
            (b'.', b'.') => Some(TokKind::DotDot),
            (b'=', b'=') => Some(TokKind::EqEq),
            (b'!', b'=') => Some(TokKind::BangEq),
            (b'<', b'=') => Some(TokKind::Le),
            (b'>', b'=') => Some(TokKind::Ge),
            (b'<', b'<') => Some(TokKind::Shl),
            (b'>', b'>') => Some(TokKind::Shr),
            (b'&', b'&') => Some(TokKind::AmpAmp),
            (b'|', b'|') => Some(TokKind::PipePipe),
            (b'+', b'=') => Some(TokKind::PlusEq),
            (b'-', b'=') => Some(TokKind::MinusEq),
            (b'*', b'=') => Some(TokKind::StarEq),
            (b'/', b'=') => Some(TokKind::SlashEq),
            _ => None,
        };
        if let Some(kind) = two {
            pos += 2;
            col += 2;
            out.push(Token { kind, span });
            continue;
        }

        let one = match b {
            b'@' => Some(TokKind::At),
            b'(' => Some(TokKind::LParen),
            b')' => Some(TokKind::RParen),
            b'{' => Some(TokKind::LBrace),
            b'}' => Some(TokKind::RBrace),
            b'[' => Some(TokKind::LBracket),
            b']' => Some(TokKind::RBracket),
            b',' => Some(TokKind::Comma),
            b';' => Some(TokKind::Semi),
            b':' => Some(TokKind::Colon),
            b'.' => Some(TokKind::Dot),
            b'=' => Some(TokKind::Assign),
            b'<' => Some(TokKind::Lt),
            b'>' => Some(TokKind::Gt),
            b'+' => Some(TokKind::Plus),
            b'-' => Some(TokKind::Minus),
            b'*' => Some(TokKind::Star),
            b'/' => Some(TokKind::Slash),
            b'%' => Some(TokKind::Percent),
            b'&' => Some(TokKind::Amp),
            b'|' => Some(TokKind::Pipe),
            b'^' => Some(TokKind::Caret),
            b'!' => Some(TokKind::Bang),
            _ => None,
        };
        if let Some(kind) = one {
            pos += 1;
            col += 1;
            out.push(Token { kind, span });
            continue;
        }

        return Err(err(
            span.line,
            span.col,
            format!("unexpected character 0x{:02x}", b),
        ));
    }

    out.push(Token {
        kind: TokKind::Eof,
        span: Span {
            file_idx,
            line,
            col,
        },
    });
    Ok(out)
}

fn lex_escaped_bytes(
    bytes: &[u8],
    pos: &mut usize,
    line: &mut u32,
    col: &mut u32,
    file_name: &str,
    file_idx: usize,
    start_span: Span,
) -> Result<Vec<u8>, MindcError> {
    let mut raw = Vec::new();
    while *pos < bytes.len() {
        let c = bytes[*pos];
        if c == b'"' {
            *pos += 1;
            *col += 1;
            return Ok(raw);
        }
        if c == b'\n' {
            return Err(MindcError::new(
                file_name,
                start_span,
                "unterminated string literal".to_string(),
            ));
        }
        if c == b'\\' {
            *pos += 1;
            *col += 1;
            if *pos >= bytes.len() {
                return Err(MindcError::new(
                    file_name,
                    start_span,
                    "unterminated escape sequence in string literal".to_string(),
                ));
            }
            let esc = bytes[*pos];
            *pos += 1;
            *col += 1;
            match esc {
                b'n' => raw.push(b'\n'),
                b'r' => raw.push(b'\r'),
                b't' => raw.push(b'\t'),
                b'0' => raw.push(0),
                b'\\' => raw.push(b'\\'),
                b'"' => raw.push(b'"'),
                b'x' => {
                    if *pos + 2 > bytes.len() {
                        return Err(MindcError::new(
                            file_name,
                            Span { file_idx, line: *line, col: *col },
                            "truncated \\xHH hex escape".to_string(),
                        ));
                    }
                    let hi = hex_digit(bytes[*pos]).ok_or_else(|| {
                        MindcError::new(
                            file_name,
                            Span { file_idx, line: *line, col: *col },
                            "invalid hex digit in \\xHH escape".to_string(),
                        )
                    })?;
                    let lo = hex_digit(bytes[*pos + 1]).ok_or_else(|| {
                        MindcError::new(
                            file_name,
                            Span { file_idx, line: *line, col: *col + 1 },
                            "invalid hex digit in \\xHH escape".to_string(),
                        )
                    })?;
                    *pos += 2;
                    *col += 2;
                    raw.push((hi << 4) | lo);
                }
                other => {
                    return Err(MindcError::new(
                        file_name,
                        Span { file_idx, line: *line, col: *col },
                        format!("unknown string escape `\\{}`", other as char),
                    ));
                }
            }
        } else {
            raw.push(c);
            *pos += 1;
            *col += 1;
        }
    }
    let _ = line;
    Err(MindcError::new(
        file_name,
        start_span,
        "unterminated string literal".to_string(),
    ))
}

fn hex_digit(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

fn lex_number(
    src: &str,
    bytes: &[u8],
    pos: &mut usize,
    col: &mut u32,
    file_name: &str,
    span: Span,
) -> Result<Token, MindcError> {
    let start = *pos;
    let is_hex = bytes[*pos] == b'0'
        && *pos + 1 < bytes.len()
        && (bytes[*pos + 1] == b'x' || bytes[*pos + 1] == b'X');
    if is_hex {
        *pos += 2;
        *col += 2;
        let hex_start = *pos;
        while *pos < bytes.len() && (bytes[*pos].is_ascii_hexdigit() || bytes[*pos] == b'_') {
            *pos += 1;
            *col += 1;
        }
        let hex_clean: String = src[hex_start..*pos].chars().filter(|&c| c != '_').collect();
        if hex_clean.is_empty() {
            return Err(MindcError::new(file_name, span, "empty hex integer literal".to_string()));
        }
        let suffix = lex_int_suffix(src, bytes, pos, col)?;
        let val_u64 = u64::from_str_radix(&hex_clean, 16)
            .map_err(|_| MindcError::new(file_name, span, "hex literal overflows 64 bits".to_string()))?;
        return Ok(Token {
            kind: TokKind::Int(val_u64 as i64, suffix),
            span,
        });
    }

    let mut is_float = false;
    while *pos < bytes.len() && (bytes[*pos].is_ascii_digit() || bytes[*pos] == b'_') {
        *pos += 1;
        *col += 1;
    }
    // Fractional `.digits` (careful not to eat `..` range or `.method`!)
    if *pos + 1 < bytes.len() && bytes[*pos] == b'.' && bytes[*pos + 1].is_ascii_digit() {
        is_float = true;
        *pos += 1;
        *col += 1;
        while *pos < bytes.len() && (bytes[*pos].is_ascii_digit() || bytes[*pos] == b'_') {
            *pos += 1;
            *col += 1;
        }
    }
    if *pos < bytes.len() && (bytes[*pos] == b'e' || bytes[*pos] == b'E') {
        is_float = true;
        *pos += 1;
        *col += 1;
        if *pos < bytes.len() && (bytes[*pos] == b'+' || bytes[*pos] == b'-') {
            *pos += 1;
            *col += 1;
        }
        while *pos < bytes.len() && (bytes[*pos].is_ascii_digit() || bytes[*pos] == b'_') {
            *pos += 1;
            *col += 1;
        }
    }

    let num_clean: String = src[start..*pos].chars().filter(|&c| c != '_').collect();
    // Check optional type suffix (`i32`, `i64`, `f32`, `f64`)
    if *pos < bytes.len() && bytes[*pos].is_ascii_alphabetic() {
        let suf_start = *pos;
        while *pos < bytes.len() && bytes[*pos].is_ascii_alphanumeric() {
            *pos += 1;
            *col += 1;
        }
        let suf = &src[suf_start..*pos];
        match suf {
            "f32" => {
                let v: f64 = num_clean.parse().map_err(|_| {
                    MindcError::new(file_name, span, format!("invalid float literal `{}`", num_clean))
                })?;
                return Ok(Token {
                    kind: TokKind::Float(v, Some(FloatSuffix::F32)),
                    span,
                });
            }
            "f64" => {
                let v: f64 = num_clean.parse().map_err(|_| {
                    MindcError::new(file_name, span, format!("invalid float literal `{}`", num_clean))
                })?;
                return Ok(Token {
                    kind: TokKind::Float(v, Some(FloatSuffix::F64)),
                    span,
                });
            }
            "i32" if !is_float => {
                let v: i64 = num_clean.parse().map_err(|_| {
                    MindcError::new(file_name, span, format!("invalid i32 literal `{}`", num_clean))
                })?;
                return Ok(Token {
                    kind: TokKind::Int(v, Some(IntSuffix::I32)),
                    span,
                });
            }
            "i64" if !is_float => {
                let v: i64 = num_clean.parse().map_err(|_| {
                    MindcError::new(file_name, span, format!("invalid i64 literal `{}`", num_clean))
                })?;
                return Ok(Token {
                    kind: TokKind::Int(v, Some(IntSuffix::I64)),
                    span,
                });
            }
            other => {
                return Err(MindcError::new(
                    file_name,
                    span,
                    format!("unsupported numeric literal suffix `{}`", other),
                ));
            }
        }
    }

    if is_float {
        let v: f64 = num_clean.parse().map_err(|_| {
            MindcError::new(file_name, span, format!("invalid float literal `{}`", num_clean))
        })?;
        Ok(Token {
            kind: TokKind::Float(v, None),
            span,
        })
    } else {
        let v: i64 = num_clean.parse().map_err(|_| {
            MindcError::new(file_name, span, format!("integer literal `{}` out of i64 range", num_clean))
        })?;
        Ok(Token {
            kind: TokKind::Int(v, None),
            span,
        })
    }
}

fn lex_int_suffix(
    src: &str,
    bytes: &[u8],
    pos: &mut usize,
    col: &mut u32,
) -> Result<Option<IntSuffix>, MindcError> {
    if *pos < bytes.len() && bytes[*pos].is_ascii_alphabetic() {
        let s = *pos;
        while *pos < bytes.len() && bytes[*pos].is_ascii_alphanumeric() {
            *pos += 1;
            *col += 1;
        }
        return match &src[s..*pos] {
            "i32" => Ok(Some(IntSuffix::I32)),
            "i64" => Ok(Some(IntSuffix::I64)),
            _ => Ok(None),
        };
    }
    Ok(None)
}
