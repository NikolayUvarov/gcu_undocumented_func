// Source byte spans and line/column diagnostic formatting.

use std::fmt;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub struct Span {
    pub start: usize,
    pub end: usize,
    pub line: u32,
    pub col: u32,
}

impl Span {
    pub fn new(start: usize, end: usize, line: u32, col: u32) -> Self {
        Self { start, end, line, col }
    }

    pub fn merge(self, other: Span) -> Span {
        if self.start <= other.start {
            Span {
                start: self.start,
                end: self.end.max(other.end),
                line: self.line,
                col: self.col,
            }
        } else {
            Span {
                start: other.start,
                end: self.end.max(other.end),
                line: other.line,
                col: other.col,
            }
        }
    }
}

impl fmt::Display for Span {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}", self.line, self.col)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Diagnostic {
    pub phase: &'static str,
    pub code: &'static str,
    pub message: String,
    pub span: Option<Span>,
    pub note: Option<(String, Option<Span>)>,
}

impl Diagnostic {
    pub fn new(phase: &'static str, code: &'static str, message: impl Into<String>, span: Option<Span>) -> Self {
        Self {
            phase,
            code,
            message: message.into(),
            span,
            note: None,
        }
    }

    pub fn with_note(mut self, text: impl Into<String>, span: Option<Span>) -> Self {
        self.note = Some((text.into(), span));
        self
    }

    pub fn render(&self, file_name: &str, source: &str) -> String {
        let mut out = String::new();
        match self.span {
            Some(sp) => {
                out.push_str(&format!(
                    "error[{}::{}]: {}\n  --> {}:{}:{}\n",
                    self.phase, self.code, self.message, file_name, sp.line, sp.col
                ));
                if let Some(line_str) = source.lines().nth(sp.line.saturating_sub(1) as usize) {
                    out.push_str(&format!("   |\n{:>3} | {}\n", sp.line, line_str));
                    let caret_col = (sp.col.saturating_sub(1)) as usize;
                    let width = sp.end.saturating_sub(sp.start).max(1).min(line_str.len().saturating_sub(caret_col).max(1));
                    out.push_str(&format!("   | {}{}\n", " ".repeat(caret_col), "^".repeat(width)));
                }
            }
            None => {
                out.push_str(&format!(
                    "error[{}::{}]: {} ({})\n",
                    self.phase, self.code, self.message, file_name
                ));
            }
        }
        if let Some((ref text, note_span)) = self.note {
            match note_span {
                Some(nsp) => out.push_str(&format!("   = note: {} (at {}:{}:{})\n", text, file_name, nsp.line, nsp.col)),
                None => out.push_str(&format!("   = note: {}\n", text)),
            }
        }
        out
    }
}

impl fmt::Display for Diagnostic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.span {
            Some(sp) => write!(f, "[{}::{}] at {}: {}", self.phase, self.code, sp, self.message),
            None => write!(f, "[{}::{}] {}", self.phase, self.code, self.message),
        }
    }
}
