// Deterministic Rust-subset lexer with file/line/column spans (650-DEV-0022).

use alloc::string::String;
use alloc::vec::Vec;
use super::ast::{CompileError, IntSuffix, Span};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TokenKind {
    Ident(String),
    Int(u64, IntSuffix),
    Str(String),
    ByteStr(Vec<u8>),
    KwFn,
    KwPub,
    KwMod,
    KwUse,
    KwConst,
    KwStruct,
    KwLet,
    KwMut,
    KwIf,
    KwElse,
    KwWhile,
    KwLoop,
    KwBreak,
    KwContinue,
    KwReturn,
    KwTrue,
    KwFalse,
    KwAs,
    LParen,
    RParen,
    LBrace,
    RBrace,
    LBracket,
    RBracket,
    Semi,
    Colon,
    ColonColon,
    Comma,
    Dot,
    DotDot,
    Arrow,
    Hash,
    Bang,
    Star,
    Slash,
    Percent,
    Plus,
    Minus,
    Amp,
    AmpAmp,
    Pipe,
    PipePipe,
    Caret,
    Shl,
    Shr,
    Eq,
    EqEq,
    BangEq,
    Lt,
    Le,
    Gt,
    Ge,
    PlusEq,
    MinusEq,
    StarEq,
    SlashEq,
    PercentEq,
    PipeEq,
    AmpEq,
    CaretEq,
    ShlEq,
    ShrEq,
    Eof,
}

#[derive(Clone, Debug)]
pub struct Token {
    pub kind: TokenKind,
    pub span: Span,
}

pub fn tokenize(file_idx: usize, file_name: &str, src: &str) -> Result<Vec<Token>, CompileError> {
    let bytes = src.as_bytes();
    let mut pos = 0usize;
    let mut line = 1u32;
    let mut col = 1u32;
    let mut out = Vec::new();

    let err = |ln: u32, cl: u32, msg: &str| CompileError {
        file: String::from(file_name),
        line: ln,
        col: cl,
        message: String::from(msg),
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
        if b == b'/' && pos + 1 < bytes.len() && bytes[pos + 1] == b'/' {
            while pos < bytes.len() && bytes[pos] != b'\n' {
                pos += 1;
            }
            continue;
        }
        if b == b'/' && pos + 1 < bytes.len() && bytes[pos + 1] == b'*' {
            let (start_ln, start_cl) = (line, col);
            pos += 2;
            col += 2;
            let mut depth = 1usize;
            while pos < bytes.len() && depth > 0 {
                if pos + 1 < bytes.len() && bytes[pos] == b'/' && bytes[pos + 1] == b'*' {
                    depth += 1;
                    pos += 2;
                    col += 2;
                } else if pos + 1 < bytes.len() && bytes[pos] == b'*' && bytes[pos + 1] == b'/' {
                    depth -= 1;
                    pos += 2;
                    col += 2;
                } else if bytes[pos] == b'\n' {
                    pos += 1;
                    line += 1;
                    col = 1;
                } else {
                    pos += 1;
                    col += 1;
                }
            }
            if depth != 0 {
                return Err(err(start_ln, start_cl, "unterminated block comment"));
            }
            continue;
        }

        let span = Span { file_idx, line, col };

        // Byte string `b"..."` or byte literal `b'x'`
        if b == b'b' && pos + 1 < bytes.len() && (bytes[pos + 1] == b'"' || bytes[pos + 1] == b'\'') {
            let quote = bytes[pos + 1];
            pos += 2;
            col += 2;
            if quote == b'\'' {
                if pos >= bytes.len() {
                    return Err(err(span.line, span.col, "unterminated byte literal"));
                }
                let val = if bytes[pos] == b'\\' {
                    pos += 1;
                    col += 1;
                    let (escaped, adv) = parse_escape(bytes, pos, file_name, span.line, col)?;
                    pos += adv;
                    col += adv as u32;
                    escaped
                } else {
                    let ch = bytes[pos];
                    pos += 1;
                    col += 1;
                    ch
                };
                if pos >= bytes.len() || bytes[pos] != b'\'' {
                    return Err(err(span.line, span.col, "unclosed byte literal"));
                }
                pos += 1;
                col += 1;
                out.push(Token { kind: TokenKind::Int(val as u64, IntSuffix::U8), span });
                continue;
            } else {
                let mut raw = Vec::new();
                let mut closed = false;
                while pos < bytes.len() {
                    let c = bytes[pos];
                    if c == b'"' {
                        pos += 1;
                        col += 1;
                        closed = true;
                        break;
                    } else if c == b'\\' {
                        pos += 1;
                        col += 1;
                        let (escaped, adv) = parse_escape(bytes, pos, file_name, line, col)?;
                        pos += adv;
                        col += adv as u32;
                        raw.push(escaped);
                    } else if c == b'\n' {
                        raw.push(b'\n');
                        pos += 1;
                        line += 1;
                        col = 1;
                    } else {
                        raw.push(c);
                        pos += 1;
                        col += 1;
                    }
                }
                if !closed {
                    return Err(err(span.line, span.col, "unterminated byte string literal"));
                }
                out.push(Token { kind: TokenKind::ByteStr(raw), span });
                continue;
            }
        }

        // String literal `"..."`
        if b == b'"' {
            pos += 1;
            col += 1;
            let mut raw = Vec::new();
            let mut closed = false;
            while pos < bytes.len() {
                let c = bytes[pos];
                if c == b'"' {
                    pos += 1;
                    col += 1;
                    closed = true;
                    break;
                } else if c == b'\\' {
                    pos += 1;
                    col += 1;
                    let (escaped, adv) = parse_escape(bytes, pos, file_name, line, col)?;
                    pos += adv;
                    col += adv as u32;
                    raw.push(escaped);
                } else if c == b'\n' {
                    raw.push(b'\n');
                    pos += 1;
                    line += 1;
                    col = 1;
                } else {
                    raw.push(c);
                    pos += 1;
                    col += 1;
                }
            }
            if !closed {
                return Err(err(span.line, span.col, "unterminated string literal"));
            }
            let s = String::from_utf8(raw)
                .map_err(|_| err(span.line, span.col, "string literal is not valid UTF-8"))?;
            out.push(Token { kind: TokenKind::Str(s), span });
            continue;
        }

        // Integer literal
        if b.is_ascii_digit() {
            let start = pos;
            let mut radix = 10u32;
            if b == b'0' && pos + 1 < bytes.len() {
                match bytes[pos + 1] {
                    b'x' | b'X' => {
                        radix = 16;
                        pos += 2;
                        col += 2;
                    }
                    b'b' | b'B' => {
                        radix = 2;
                        pos += 2;
                        col += 2;
                    }
                    b'o' | b'O' => {
                        radix = 8;
                        pos += 2;
                        col += 2;
                    }
                    _ => {}
                }
            }
            let digits_start = pos;
            let mut val = 0u64;
            let mut saw_digit = false;
            while pos < bytes.len() {
                let c = bytes[pos];
                if c == b'_' {
                    pos += 1;
                    col += 1;
                    continue;
                }
                let d = match c {
                    b'0'..=b'9' => (c - b'0') as u32,
                    b'a'..=b'f' if radix == 16 => (c - b'a' + 10) as u32,
                    b'A'..=b'F' if radix == 16 => (c - b'A' + 10) as u32,
                    _ => break,
                };
                if d >= radix {
                    return Err(err(span.line, span.col, "invalid digit for integer radix"));
                }
                saw_digit = true;
                val = val
                    .checked_mul(radix as u64)
                    .and_then(|v| v.checked_add(d as u64))
                    .ok_or_else(|| err(span.line, span.col, "integer literal overflow"))?;
                pos += 1;
                col += 1;
            }
            if !saw_digit && digits_start != start {
                return Err(err(span.line, span.col, "expected digits after integer base prefix"));
            }
            let mut suffix = IntSuffix::None;
            if pos < bytes.len() && bytes[pos].is_ascii_alphabetic() {
                let suf_start = pos;
                while pos < bytes.len() && (bytes[pos].is_ascii_alphanumeric() || bytes[pos] == b'_') {
                    pos += 1;
                    col += 1;
                }
                let suf = &src[suf_start..pos];
                suffix = match suf {
                    "u8" => IntSuffix::U8,
                    "u16" => IntSuffix::U16,
                    "u32" => IntSuffix::U32,
                    "u64" => IntSuffix::U64,
                    "usize" => IntSuffix::Usize,
                    "i32" => IntSuffix::I32,
                    "i64" => IntSuffix::I64,
                    "isize" => IntSuffix::Isize,
                    _ => return Err(err(span.line, span.col, "unsupported integer literal suffix")),
                };
            }
            out.push(Token { kind: TokenKind::Int(val, suffix), span });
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
                "fn" => TokenKind::KwFn,
                "pub" => TokenKind::KwPub,
                "mod" => TokenKind::KwMod,
                "use" => TokenKind::KwUse,
                "const" => TokenKind::KwConst,
                "struct" => TokenKind::KwStruct,
                "let" => TokenKind::KwLet,
                "mut" => TokenKind::KwMut,
                "if" => TokenKind::KwIf,
                "else" => TokenKind::KwElse,
                "while" => TokenKind::KwWhile,
                "loop" => TokenKind::KwLoop,
                "break" => TokenKind::KwBreak,
                "continue" => TokenKind::KwContinue,
                "return" => TokenKind::KwReturn,
                "true" => TokenKind::KwTrue,
                "false" => TokenKind::KwFalse,
                "as" => TokenKind::KwAs,
                _ => TokenKind::Ident(String::from(word)),
            };
            out.push(Token { kind, span });
            continue;
        }

        // Three-character operators
        if pos + 2 < bytes.len() {
            let tri = &bytes[pos..pos + 3];
            let kind = match tri {
                b"<<=" => Some(TokenKind::ShlEq),
                b">>=" => Some(TokenKind::ShrEq),
                _ => None,
            };
            if let Some(kind) = kind {
                pos += 3;
                col += 3;
                out.push(Token { kind, span });
                continue;
            }
        }

        // Two-character operators
        if pos + 1 < bytes.len() {
            let duo = &bytes[pos..pos + 2];
            let kind = match duo {
                b"::" => Some(TokenKind::ColonColon),
                b".." => Some(TokenKind::DotDot),
                b"->" => Some(TokenKind::Arrow),
                b"&&" => Some(TokenKind::AmpAmp),
                b"||" => Some(TokenKind::PipePipe),
                b"<<" => Some(TokenKind::Shl),
                b">>" => Some(TokenKind::Shr),
                b"==" => Some(TokenKind::EqEq),
                b"!=" => Some(TokenKind::BangEq),
                b"<=" => Some(TokenKind::Le),
                b">=" => Some(TokenKind::Ge),
                b"+=" => Some(TokenKind::PlusEq),
                b"-=" => Some(TokenKind::MinusEq),
                b"*=" => Some(TokenKind::StarEq),
                b"/=" => Some(TokenKind::SlashEq),
                b"%=" => Some(TokenKind::PercentEq),
                b"|=" => Some(TokenKind::PipeEq),
                b"&=" => Some(TokenKind::AmpEq),
                b"^=" => Some(TokenKind::CaretEq),
                _ => None,
            };
            if let Some(kind) = kind {
                pos += 2;
                col += 2;
                out.push(Token { kind, span });
                continue;
            }
        }

        // Single-character punctuation
        let single = match b {
            b'(' => Some(TokenKind::LParen),
            b')' => Some(TokenKind::RParen),
            b'{' => Some(TokenKind::LBrace),
            b'}' => Some(TokenKind::RBrace),
            b'[' => Some(TokenKind::LBracket),
            b']' => Some(TokenKind::RBracket),
            b';' => Some(TokenKind::Semi),
            b':' => Some(TokenKind::Colon),
            b',' => Some(TokenKind::Comma),
            b'.' => Some(TokenKind::Dot),
            b'#' => Some(TokenKind::Hash),
            b'!' => Some(TokenKind::Bang),
            b'*' => Some(TokenKind::Star),
            b'/' => Some(TokenKind::Slash),
            b'%' => Some(TokenKind::Percent),
            b'+' => Some(TokenKind::Plus),
            b'-' => Some(TokenKind::Minus),
            b'&' => Some(TokenKind::Amp),
            b'|' => Some(TokenKind::Pipe),
            b'^' => Some(TokenKind::Caret),
            b'=' => Some(TokenKind::Eq),
            b'<' => Some(TokenKind::Lt),
            b'>' => Some(TokenKind::Gt),
            _ => None,
        };
        if let Some(kind) = single {
            pos += 1;
            col += 1;
            out.push(Token { kind, span });
            continue;
        }

        return Err(err(span.line, span.col, "unexpected character in source"));
    }

    out.push(Token {
        kind: TokenKind::Eof,
        span: Span { file_idx, line, col },
    });
    Ok(out)
}

fn parse_escape(
    bytes: &[u8],
    pos: usize,
    file_name: &str,
    line: u32,
    col: u32,
) -> Result<(u8, usize), CompileError> {
    if pos >= bytes.len() {
        return Err(CompileError {
            file: String::from(file_name),
            line,
            col,
            message: String::from("incomplete escape sequence"),
        });
    }
    match bytes[pos] {
        b'n' => Ok((b'\n', 1)),
        b'r' => Ok((b'\r', 1)),
        b't' => Ok((b'\t', 1)),
        b'0' => Ok((0, 1)),
        b'\\' => Ok((b'\\', 1)),
        b'"' => Ok((b'"', 1)),
        b'\'' => Ok((b'\'', 1)),
        b'x' => {
            if pos + 2 >= bytes.len() {
                return Err(CompileError {
                    file: String::from(file_name),
                    line,
                    col,
                    message: String::from("incomplete \\xHH hex escape"),
                });
            }
            let hi = hex_nibble(bytes[pos + 1]).ok_or_else(|| CompileError {
                file: String::from(file_name),
                line,
                col,
                message: String::from("invalid hex escape digit"),
            })?;
            let lo = hex_nibble(bytes[pos + 2]).ok_or_else(|| CompileError {
                file: String::from(file_name),
                line,
                col,
                message: String::from("invalid hex escape digit"),
            })?;
            Ok(((hi << 4) | lo, 3))
        }
        _ => Err(CompileError {
            file: String::from(file_name),
            line,
            col,
            message: String::from("unsupported escape sequence"),
        }),
    }
}

fn hex_nibble(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}
