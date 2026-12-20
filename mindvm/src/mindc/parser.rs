//! Recursive-descent and Pratt parser for `MindApp` (`.ma`), including multi-file `import "<module>.ma"` resolution.

use alloc::boxed::Box;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;

use crate::cap::sanitize_rel_path;

use super::ast::*;
use super::lexer::{tokenize, TokKind, Token};
use super::{MindcError, SourceLoader};

pub fn load_and_parse_program<L: SourceLoader>(
    entry_path: &str,
    loader: &mut L,
) -> Result<Vec<ParsedFile>, MindcError> {
    let mut loaded: Vec<ParsedFile> = Vec::new();
    let mut stack: Vec<String> = Vec::new();
    load_recursive(entry_path, None, loader, &mut loaded, &mut stack)?;
    Ok(loaded)
}

fn resolve_relative_import(from_file: &str, rel_import: &str, span: Span) -> Result<String, MindcError> {
    if sanitize_rel_path(rel_import, false).is_err() || !rel_import.ends_with(".ma") {
        return Err(MindcError::new(
            from_file,
            span,
            format!(
                "invalid import path `{}` (expected relative `<module>.ma` without `..` traversal)",
                rel_import
            ),
        ));
    }
    if let Some((dir, _)) = from_file.rsplit_once('/') {
        if !dir.is_empty() {
            if dir.ends_with(':') {
                return Ok(format!("{}{}", dir, rel_import));
            }
            return Ok(format!("{}/{}", dir, rel_import));
        }
    } else if let Some((vol, _)) = from_file.split_once(':') {
        return Ok(format!("{}:{}", vol, rel_import));
    }
    Ok(rel_import.to_string())
}

fn load_recursive<L: SourceLoader>(
    path: &str,
    imported_from: Option<(&str, Span)>,
    loader: &mut L,
    loaded: &mut Vec<ParsedFile>,
    visiting: &mut Vec<String>,
) -> Result<(), MindcError> {
    if visiting.iter().any(|p| p == path) {
        let (f, sp) = imported_from.unwrap_or((path, Span::default()));
        return Err(MindcError::new(
            f,
            sp,
            format!("cyclic module import involving `{}`", path),
        ));
    }
    if loaded.iter().any(|f| f.path == path) {
        return Ok(());
    }
    let src = loader.load_source(path).map_err(|why| {
        let (f, sp) = imported_from.unwrap_or((path, Span { file_idx: 0, line: 1, col: 1 }));
        MindcError::new(f, sp, format!("cannot load `{}`: {}", path, why))
    })?;
    let file_idx = loaded.len();
    let tokens = tokenize(file_idx, path, &src)?;
    let mut parser = Parser {
        file_name: path,
        file_idx,
        tokens,
        pos: 0,
    };
    let parsed = parser.parse_file(imported_from.is_none())?;
    let imports = parsed.imports.clone();
    loaded.push(parsed);

    visiting.push(path.to_string());
    for (imp_rel, imp_span) in imports {
        let resolved = resolve_relative_import(path, &imp_rel, imp_span)?;
        load_recursive(&resolved, Some((path, imp_span)), loader, loaded, visiting)?;
    }
    visiting.pop();
    Ok(())
}

struct Parser<'a> {
    file_name: &'a str,
    file_idx: usize,
    tokens: Vec<Token>,
    pos: usize,
}

impl<'a> Parser<'a> {
    fn peek(&self) -> &Token {
        &self.tokens[self.pos.min(self.tokens.len() - 1)]
    }

    fn peek_kind(&self) -> &TokKind {
        &self.peek().kind
    }

    fn peek_n(&self, n: usize) -> &TokKind {
        &self.tokens[(self.pos + n).min(self.tokens.len() - 1)].kind
    }

    fn advance(&mut self) -> Token {
        let t = self.peek().clone();
        if self.pos + 1 < self.tokens.len() {
            self.pos += 1;
        }
        t
    }

    fn eat_semi(&mut self) {
        while *self.peek_kind() == TokKind::Semi {
            self.advance();
        }
    }

    fn err(&self, span: Span, msg: impl Into<String>) -> MindcError {
        MindcError::new(self.file_name, span, msg.into())
    }

    fn expect(&mut self, expected: &TokKind, label: &str) -> Result<Span, MindcError> {
        let t = self.peek().clone();
        if &t.kind == expected {
            self.advance();
            Ok(t.span)
        } else {
            Err(self.err(t.span, format!("expected {}, found {:?}", label, t.kind)))
        }
    }

    fn expect_ident(&mut self, what: &str) -> Result<(String, Span), MindcError> {
        let t = self.peek().clone();
        match t.kind {
            TokKind::Ident(s) => {
                self.advance();
                Ok((s, t.span))
            }
            _ => Err(self.err(t.span, format!("expected {}, found {:?}", what, t.kind))),
        }
    }

    fn expect_str(&mut self, what: &str) -> Result<(String, Span), MindcError> {
        let t = self.peek().clone();
        match t.kind {
            TokKind::Str(s) => {
                self.advance();
                Ok((s, t.span))
            }
            _ => Err(self.err(t.span, format!("expected {}, found {:?}", what, t.kind))),
        }
    }

    fn parse_file(&mut self, is_entry: bool) -> Result<ParsedFile, MindcError> {
        let mut header: Option<AppHeader> = None;
        let mut imports = Vec::new();
        let mut requires = Vec::new();
        let mut consts = Vec::new();
        let mut structs = Vec::new();
        let mut funcs = Vec::new();

        while *self.peek_kind() != TokKind::Eof {
            self.eat_semi();
            if *self.peek_kind() == TokKind::Eof {
                break;
            }
            let sp = self.peek().span;
            match self.peek_kind() {
                TokKind::App => {
                    if header.is_some() {
                        return Err(self.err(sp, "duplicate `app` declaration"));
                    }
                    self.advance();
                    let (app_id, _) = self.expect_str("app name string `\"<name>\"`")?;
                    self.expect(&TokKind::Version, "`version` after app name")?;
                    let ver_tok = self.advance();
                    let version = match ver_tok.kind {
                        TokKind::Int(v, _) if v >= 1 => format!("{}.0", v),
                        TokKind::Str(s) if !s.is_empty() => s,
                        _ => {
                            return Err(self.err(
                                ver_tok.span,
                                "expected positive version integer or string after `version`",
                            ))
                        }
                    };
                    header = Some(AppHeader {
                        app_id,
                        version,
                        title: None,
                        fuel_limit: None,
                        max_memory_pages: None,
                        raw_state_schema: None,
                        span: sp,
                    });
                    self.eat_semi();
                }
                TokKind::Title => {
                    self.advance();
                    let (t, _) = self.expect_str("title string")?;
                    let Some(h) = header.as_mut() else {
                        return Err(self.err(sp, "`title` must appear after `app \"...\" version <n>`"));
                    };
                    h.title = Some(t);
                    self.eat_semi();
                }
                TokKind::Fuel => {
                    self.advance();
                    let tok = self.advance();
                    let TokKind::Int(v, _) = tok.kind else {
                        return Err(self.err(tok.span, "expected positive integer fuel budget"));
                    };
                    if v <= 0 {
                        return Err(self.err(tok.span, "fuel budget must be >= 1"));
                    }
                    let Some(h) = header.as_mut() else {
                        return Err(self.err(sp, "`fuel` must appear after `app \"...\" version <n>`"));
                    };
                    h.fuel_limit = Some(v as u64);
                    self.eat_semi();
                }
                TokKind::MemoryPages => {
                    self.advance();
                    let tok = self.advance();
                    let TokKind::Int(v, _) = tok.kind else {
                        return Err(self.err(tok.span, "expected integer memory_pages ceiling (1..=1024)"));
                    };
                    if !(1..=1024).contains(&v) {
                        return Err(self.err(tok.span, "memory_pages must be in 1..=1024 (MC-5.1)"));
                    }
                    let Some(h) = header.as_mut() else {
                        return Err(self.err(sp, "`memory_pages` must appear after `app \"...\" version <n>`"));
                    };
                    h.max_memory_pages = Some(v as u32);
                    self.eat_semi();
                }
                TokKind::StateSchema => {
                    self.advance();
                    let (sid, _) = self.expect_str("state_schema ID `\"mapp1:...\"`")?;
                    self.expect(&TokKind::Version, "`version` after state_schema ID")?;
                    let tok = self.advance();
                    let TokKind::Int(v, _) = tok.kind else {
                        return Err(self.err(tok.span, "expected positive schema version integer"));
                    };
                    if !(1..=65535).contains(&v) {
                        return Err(self.err(tok.span, "schema version must be 1..=65535"));
                    }
                    let Some(h) = header.as_mut() else {
                        return Err(self.err(sp, "`state_schema` must appear after `app`"));
                    };
                    h.raw_state_schema = Some((v as u16, sid));
                    self.eat_semi();
                }
                TokKind::Import => {
                    self.advance();
                    let (imp, isp) = self.expect_str("imported `.ma` relative path")?;
                    imports.push((imp, isp));
                    self.eat_semi();
                }
                TokKind::Require => {
                    requires.push(self.parse_require()?);
                    self.eat_semi();
                }
                TokKind::Static | TokKind::VarKw => {
                    return Err(self.err(
                        sp,
                        "mutable module-level globals (`static` / `var`) are prohibited in MindApp (MC-3.1); use `const` or `@state struct`",
                    ));
                }
                TokKind::Const => {
                    consts.push(self.parse_const()?);
                    self.eat_semi();
                }
                TokKind::At => {
                    structs.push(self.parse_annotated_struct()?);
                }
                TokKind::Struct => {
                    structs.push(self.parse_struct(None)?);
                }
                TokKind::Pub => {
                    self.advance();
                    match self.peek_kind() {
                        TokKind::Fn => funcs.push(self.parse_fn()?),
                        TokKind::Struct => structs.push(self.parse_struct(None)?),
                        TokKind::Const => {
                            consts.push(self.parse_const()?);
                            self.eat_semi();
                        }
                        _ => return Err(self.err(sp, "expected `fn`, `struct`, or `const` after `pub`")),
                    }
                }
                TokKind::Fn => {
                    funcs.push(self.parse_fn()?);
                }
                _ => {
                    return Err(self.err(
                        sp,
                        format!("unexpected top-level token {:?}", self.peek_kind()),
                    ));
                }
            }
        }

        if is_entry && header.is_none() {
            return Err(MindcError::new(
                self.file_name,
                Span {
                    file_idx: self.file_idx,
                    line: 1,
                    col: 1,
                },
                "entry `.ma` module must begin with `app \"<name>\" version <n>`".to_string(),
            ));
        }

        Ok(ParsedFile {
            path: self.file_name.to_string(),
            header,
            imports,
            requires,
            consts,
            structs,
            funcs,
        })
    }

    fn parse_require(&mut self) -> Result<RequireDecl, MindcError> {
        let span = self.expect(&TokKind::Require, "`require`")?;
        let (cap_word, csp) = self.expect_ident("capability name (`files`, `ui`, `store`, `net`, `console`, `clock`)")?;
        let category = match cap_word.as_str() {
            "console" => CapCategory::Console,
            "files" | "fs" => CapCategory::Files,
            "ui" => CapCategory::Ui,
            "store" | "ckp" => CapCategory::Store,
            "net" => CapCategory::Net,
            "clock" => CapCategory::Clock,
            other => {
                return Err(self.err(
                    csp,
                    format!(
                        "unknown capability `{}` in `require` (expected `console`, `files`, `ui`, `store`, `net`, or `clock`)",
                        other
                    ),
                ))
            }
        };
        let mut alias = None;
        let mut writable = false;
        let mut degrade = false;

        if let TokKind::Str(s) = self.peek_kind().clone() {
            self.advance();
            alias = Some(s);
        }
        if *self.peek_kind() == TokKind::Ro {
            self.advance();
            writable = false;
        } else if *self.peek_kind() == TokKind::Rw {
            self.advance();
            writable = true;
        }
        if matches!(self.peek_kind(), TokKind::Degrade | TokKind::Optional) {
            self.advance();
            degrade = true;
        }

        Ok(RequireDecl {
            category,
            alias,
            writable,
            degrade,
            span,
        })
    }

    fn parse_const(&mut self) -> Result<ConstDecl, MindcError> {
        let span = self.expect(&TokKind::Const, "`const`")?;
        let (name, _) = self.expect_ident("constant identifier")?;
        self.expect(&TokKind::Colon, "`:` type annotation on `const`")?;
        let ty = self.parse_type()?;
        self.expect(&TokKind::Assign, "`=` in `const` declaration")?;
        let init = self.parse_expr()?;
        Ok(ConstDecl {
            name,
            ty,
            init,
            span,
        })
    }

    fn parse_annotated_struct(&mut self) -> Result<StructDecl, MindcError> {
        let at_span = self.expect(&TokKind::At, "`@`")?;
        let (attr, _) = self.expect_ident("attribute name (`state`)")?;
        if attr != "state" {
            return Err(self.err(at_span, format!("unsupported attribute `@{}` (expected `@state`)", attr)));
        }
        let mut ver: u16 = 1;
        let mut custom_id: Option<String> = None;
        if *self.peek_kind() == TokKind::LParen {
            self.advance();
            while *self.peek_kind() != TokKind::RParen {
                match self.peek_kind() {
                    TokKind::Version => {
                        self.advance();
                        self.expect(&TokKind::Assign, "`=` after `version`")?;
                        let t = self.advance();
                        let TokKind::Int(v, _) = t.kind else {
                            return Err(self.err(t.span, "expected integer version in `@state(version = <n>)`"));
                        };
                        if !(1..=65535).contains(&v) {
                            return Err(self.err(t.span, "schema version must be 1..=65535"));
                        }
                        ver = v as u16;
                    }
                    TokKind::Ident(k) if k == "id" => {
                        self.advance();
                        self.expect(&TokKind::Assign, "`=` after `id`")?;
                        let (s, _) = self.expect_str("SchemaID string")?;
                        custom_id = Some(s);
                    }
                    _ => {
                        return Err(self.err(
                            self.peek().span,
                            "expected `version = <n>` or `id = \"mapp1:...\"` inside `@state(...)`",
                        ));
                    }
                }
                if *self.peek_kind() == TokKind::Comma {
                    self.advance();
                } else {
                    break;
                }
            }
            self.expect(&TokKind::RParen, "`)` after `@state(...)`")?;
        }
        if *self.peek_kind() == TokKind::Pub {
            self.advance();
        }
        self.parse_struct(Some((ver, custom_id)))
    }

    fn parse_struct(&mut self, state_meta: Option<(u16, Option<String>)>) -> Result<StructDecl, MindcError> {
        let span = self.expect(&TokKind::Struct, "`struct`")?;
        let (name, _) = self.expect_ident("struct name")?;
        self.expect(&TokKind::LBrace, "`{` opening struct body")?;
        let mut fields = Vec::new();
        while *self.peek_kind() != TokKind::RBrace {
            if *self.peek_kind() == TokKind::Eof {
                return Err(self.err(span, "unclosed `struct` body"));
            }
            let (fname, fsp) = self.expect_ident("field name")?;
            self.expect(&TokKind::Colon, "`:` after field name")?;
            let fty = self.parse_type()?;
            fields.push((fname, fty, fsp));
            if *self.peek_kind() == TokKind::Comma || *self.peek_kind() == TokKind::Semi {
                self.advance();
            } else {
                break;
            }
        }
        self.expect(&TokKind::RBrace, "`}` closing struct body")?;
        Ok(StructDecl {
            name,
            fields,
            state_meta,
            span,
        })
    }

    fn parse_fn(&mut self) -> Result<FnDecl, MindcError> {
        let span = self.expect(&TokKind::Fn, "`fn`")?;
        let (name, _) = self.expect_ident("function name")?;
        self.expect(&TokKind::LParen, "`(` parameter list")?;
        let mut params = Vec::new();
        while *self.peek_kind() != TokKind::RParen {
            let (pname, psp) = self.expect_ident("parameter name")?;
            self.expect(&TokKind::Colon, "`:` parameter type")?;
            let pty = self.parse_type()?;
            params.push((pname, pty, psp));
            if *self.peek_kind() == TokKind::Comma {
                self.advance();
            } else {
                break;
            }
        }
        self.expect(&TokKind::RParen, "`)` after parameters")?;
        let ret_ty = if *self.peek_kind() == TokKind::Arrow {
            self.advance();
            self.parse_type()?
        } else {
            TypeSyntax::Unit
        };
        let body = self.parse_block()?;
        Ok(FnDecl {
            name,
            params,
            ret_ty,
            body,
            span,
        })
    }

    fn parse_type(&mut self) -> Result<TypeSyntax, MindcError> {
        let t = self.peek().clone();
        match t.kind {
            TokKind::LParen => {
                self.advance();
                self.expect(&TokKind::RParen, "`)` for unit type `()`")?;
                Ok(TypeSyntax::Unit)
            }
            TokKind::LBracket => {
                self.advance();
                let (elem, esp) = self.expect_ident("`u8` in `[u8; N]` byte buffer type")?;
                if elem != "u8" {
                    return Err(self.err(esp, "only `[u8; N]` fixed byte buffers are supported"));
                }
                self.expect(&TokKind::Semi, "`;` in `[u8; N]`")?;
                let len_expr = self.parse_expr()?;
                self.expect(&TokKind::RBracket, "`]` closing `[u8; N]`")?;
                Ok(TypeSyntax::ByteBuf(Box::new(len_expr)))
            }
            TokKind::Ident(s) => {
                self.advance();
                Ok(match s.as_str() {
                    "unit" | "Unit" => TypeSyntax::Unit,
                    "bool" | "Bool" => TypeSyntax::Bool,
                    "i32" | "I32" => TypeSyntax::I32,
                    "i64" | "I64" => TypeSyntax::I64,
                    "f32" | "F32" => TypeSyntax::F32,
                    "f64" | "F64" => TypeSyntax::F64,
                    "str" | "String" => TypeSyntax::Str,
                    "bytes" | "Bytes" => TypeSyntax::Bytes,
                    _ => TypeSyntax::Named(s),
                })
            }
            _ => Err(self.err(t.span, format!("expected type name, found {:?}", t.kind))),
        }
    }

    fn parse_block(&mut self) -> Result<Vec<Stmt>, MindcError> {
        let open_sp = self.expect(&TokKind::LBrace, "`{`")?;
        let mut stmts = Vec::new();
        while *self.peek_kind() != TokKind::RBrace {
            self.eat_semi();
            if *self.peek_kind() == TokKind::RBrace {
                break;
            }
            if *self.peek_kind() == TokKind::Eof {
                return Err(self.err(open_sp, "unclosed `{` block"));
            }
            stmts.push(self.parse_stmt()?);
            self.eat_semi();
        }
        self.expect(&TokKind::RBrace, "`}`")?;
        Ok(stmts)
    }

    fn parse_stmt(&mut self) -> Result<Stmt, MindcError> {
        let sp = self.peek().span;
        match self.peek_kind() {
            TokKind::Let => {
                self.advance();
                let mutable = if *self.peek_kind() == TokKind::Mut {
                    self.advance();
                    true
                } else {
                    false
                };
                let (name, _) = self.expect_ident("local variable name")?;
                let ty = if *self.peek_kind() == TokKind::Colon {
                    self.advance();
                    Some(self.parse_type()?)
                } else {
                    None
                };
                self.expect(&TokKind::Assign, "`=` initializer in `let`")?;
                let init = self.parse_expr()?;
                Ok(Stmt::Let {
                    name,
                    mutable,
                    ty,
                    init,
                    span: sp,
                })
            }
            TokKind::VarKw => Err(self.err(
                sp,
                "use `let mut <name> = ...` for mutable locals in MindApp",
            )),
            TokKind::If => self.parse_if(),
            TokKind::While => {
                self.advance();
                let cond = self.parse_expr_no_struct_lit()?;
                let body = self.parse_block()?;
                Ok(Stmt::While {
                    cond,
                    body,
                    span: sp,
                })
            }
            TokKind::For => {
                self.advance();
                let (var, _) = self.expect_ident("loop variable in `for <var> in <start>..<end>`")?;
                self.expect(&TokKind::In, "`in` in `for` loop")?;
                let start = self.parse_expr_no_struct_lit()?;
                self.expect(&TokKind::DotDot, "`..` range in `for` loop")?;
                let end = self.parse_expr_no_struct_lit()?;
                let body = self.parse_block()?;
                Ok(Stmt::For {
                    var,
                    start,
                    end,
                    body,
                    span: sp,
                })
            }
            TokKind::Break => {
                self.advance();
                Ok(Stmt::Break { span: sp })
            }
            TokKind::Continue => {
                self.advance();
                Ok(Stmt::Continue { span: sp })
            }
            TokKind::Return => {
                self.advance();
                if matches!(self.peek_kind(), TokKind::Semi | TokKind::RBrace | TokKind::Eof) {
                    Ok(Stmt::Return {
                        value: None,
                        span: sp,
                    })
                } else {
                    let v = self.parse_expr()?;
                    Ok(Stmt::Return {
                        value: Some(v),
                        span: sp,
                    })
                }
            }
            _ => {
                let expr = self.parse_expr()?;
                if let Some(op) = match self.peek_kind() {
                    TokKind::Assign => Some(AssignOp::Set),
                    TokKind::PlusEq => Some(AssignOp::AddAssign),
                    TokKind::MinusEq => Some(AssignOp::SubAssign),
                    TokKind::StarEq => Some(AssignOp::MulAssign),
                    TokKind::SlashEq => Some(AssignOp::DivAssign),
                    _ => None,
                } {
                    self.advance();
                    let target = expr_to_assign_target(expr, self.file_name)?;
                    let value = self.parse_expr()?;
                    return Ok(Stmt::Assign {
                        target,
                        op,
                        value,
                        span: sp,
                    });
                }
                Ok(Stmt::ExprStmt { expr, span: sp })
            }
        }
    }

    fn parse_if(&mut self) -> Result<Stmt, MindcError> {
        let sp = self.expect(&TokKind::If, "`if`")?;
        let cond = self.parse_expr_no_struct_lit()?;
        let then_body = self.parse_block()?;
        let else_body = if *self.peek_kind() == TokKind::Else {
            self.advance();
            if *self.peek_kind() == TokKind::If {
                vec![self.parse_if()?]
            } else {
                self.parse_block()?
            }
        } else {
            Vec::new()
        };
        Ok(Stmt::If {
            cond,
            then_body,
            else_body,
            span: sp,
        })
    }

    fn parse_expr(&mut self) -> Result<Expr, MindcError> {
        self.parse_prec(1, true)
    }

    fn parse_expr_no_struct_lit(&mut self) -> Result<Expr, MindcError> {
        self.parse_prec(1, false)
    }

    fn parse_prec(&mut self, min_prec: u8, allow_struct_lit: bool) -> Result<Expr, MindcError> {
        let mut lhs = self.parse_unary(allow_struct_lit)?;

        loop {
            // Postfix `as <Type>` binds tighter than binary ops (prec 11)
            if *self.peek_kind() == TokKind::As && min_prec <= 11 {
                let sp = self.advance().span;
                let target = self.parse_type()?;
                lhs = Expr {
                    kind: ExprKind::Cast {
                        expr: Box::new(lhs),
                        target,
                    },
                    span: sp,
                };
                continue;
            }

            let Some((op, prec)) = binop_prec(self.peek_kind()) else {
                break;
            };
            if prec < min_prec {
                break;
            }
            let sp = self.advance().span;
            let rhs = self.parse_prec(prec + 1, allow_struct_lit)?;
            lhs = Expr {
                kind: ExprKind::Binary {
                    op,
                    lhs: Box::new(lhs),
                    rhs: Box::new(rhs),
                },
                span: sp,
            };
        }
        Ok(lhs)
    }

    fn parse_unary(&mut self, allow_struct_lit: bool) -> Result<Expr, MindcError> {
        let sp = self.peek().span;
        match self.peek_kind() {
            TokKind::Minus => {
                self.advance();
                let e = self.parse_unary(allow_struct_lit)?;
                Ok(Expr {
                    kind: ExprKind::Unary {
                        op: UnaryOp::Neg,
                        expr: Box::new(e),
                    },
                    span: sp,
                })
            }
            TokKind::Bang => {
                self.advance();
                let e = self.parse_unary(allow_struct_lit)?;
                Ok(Expr {
                    kind: ExprKind::Unary {
                        op: UnaryOp::Not,
                        expr: Box::new(e),
                    },
                    span: sp,
                })
            }
            _ => {
                let mut expr = self.parse_primary(allow_struct_lit)?;
                loop {
                    match self.peek_kind() {
                        TokKind::Dot => {
                            let dsp = self.advance().span;
                            let (name, _) = self.expect_ident("field or method name after `.`")?;
                            if *self.peek_kind() == TokKind::LParen {
                                let args = self.parse_call_args()?;
                                expr = Expr {
                                    kind: ExprKind::MethodCall {
                                        receiver: Box::new(expr),
                                        method: name,
                                        args,
                                    },
                                    span: dsp,
                                };
                            } else {
                                expr = Expr {
                                    kind: ExprKind::Field {
                                        base: Box::new(expr),
                                        field: name,
                                    },
                                    span: dsp,
                                };
                            }
                        }
                        TokKind::LBracket => {
                            let bsp = self.advance().span;
                            let idx = self.parse_expr()?;
                            self.expect(&TokKind::RBracket, "`]`")?;
                            expr = Expr {
                                kind: ExprKind::Index {
                                    base: Box::new(expr),
                                    index: Box::new(idx),
                                },
                                span: bsp,
                            };
                        }
                        _ => break,
                    }
                }
                Ok(expr)
            }
        }
    }

    fn parse_primary(&mut self, allow_struct_lit: bool) -> Result<Expr, MindcError> {
        let tok = self.peek().clone();
        match tok.kind {
            TokKind::Int(v, suf) => {
                self.advance();
                Ok(Expr {
                    kind: ExprKind::IntLit(v, suf),
                    span: tok.span,
                })
            }
            TokKind::Float(v, suf) => {
                self.advance();
                Ok(Expr {
                    kind: ExprKind::FloatLit(v, suf),
                    span: tok.span,
                })
            }
            TokKind::True => {
                self.advance();
                Ok(Expr {
                    kind: ExprKind::BoolLit(true),
                    span: tok.span,
                })
            }
            TokKind::False => {
                self.advance();
                Ok(Expr {
                    kind: ExprKind::BoolLit(false),
                    span: tok.span,
                })
            }
            TokKind::Str(s) => {
                self.advance();
                Ok(Expr {
                    kind: ExprKind::StrLit(s),
                    span: tok.span,
                })
            }
            TokKind::Bytes(b) => {
                self.advance();
                Ok(Expr {
                    kind: ExprKind::BytesLit(b),
                    span: tok.span,
                })
            }
            TokKind::LParen => {
                self.advance();
                let inner = self.parse_expr()?;
                self.expect(&TokKind::RParen, "`)`")?;
                Ok(inner)
            }
            TokKind::LBracket => {
                self.advance();
                let byte = self.parse_expr()?;
                self.expect(&TokKind::Semi, "`;` in `[val; len]` byte buffer initializer")?;
                let len = self.parse_expr()?;
                self.expect(&TokKind::RBracket, "`]`")?;
                Ok(Expr {
                    kind: ExprKind::ByteArrayRepeat {
                        byte: Box::new(byte),
                        len: Box::new(len),
                    },
                    span: tok.span,
                })
            }
            TokKind::Ident(first) => {
                self.advance();
                let mut path = vec![first];
                while *self.peek_kind() == TokKind::ColonColon {
                    self.advance();
                    // Allow keywords like `open` / `in` or idents in `std::...` paths
                    let (seg, _) = self.expect_ident("path segment after `::`")?;
                    path.push(seg);
                }
                if *self.peek_kind() == TokKind::LParen {
                    let args = self.parse_call_args()?;
                    return Ok(Expr {
                        kind: ExprKind::Call { path, args },
                        span: tok.span,
                    });
                }
                if path.len() == 1
                    && allow_struct_lit
                    && *self.peek_kind() == TokKind::LBrace
                    && self.looks_like_struct_literal()
                {
                    let name = path.pop().unwrap();
                    self.advance(); // `{`
                    let mut fields = Vec::new();
                    while *self.peek_kind() != TokKind::RBrace {
                        let (fname, fsp) = self.expect_ident("struct field name")?;
                        self.expect(&TokKind::Colon, "`:` in struct literal")?;
                        let fval = self.parse_expr()?;
                        fields.push((fname, fval, fsp));
                        if *self.peek_kind() == TokKind::Comma {
                            self.advance();
                        } else {
                            break;
                        }
                    }
                    self.expect(&TokKind::RBrace, "`}` closing struct literal")?;
                    return Ok(Expr {
                        kind: ExprKind::StructLit { name, fields },
                        span: tok.span,
                    });
                }
                if path.len() == 1 {
                    Ok(Expr {
                        kind: ExprKind::Var(path.pop().unwrap()),
                        span: tok.span,
                    })
                } else {
                    Err(self.err(tok.span, "expected `(...)` call arguments after `::` path"))
                }
            }
            _ => Err(self.err(tok.span, format!("expected expression, found {:?}", tok.kind))),
        }
    }

    fn looks_like_struct_literal(&self) -> bool {
        // `{}` or `{ ident : ... }`
        matches!(self.peek_n(1), TokKind::RBrace)
            || (matches!(self.peek_n(1), TokKind::Ident(_))
                && matches!(self.peek_n(2), TokKind::Colon))
    }

    fn parse_call_args(&mut self) -> Result<Vec<Expr>, MindcError> {
        self.expect(&TokKind::LParen, "`(`")?;
        let mut args = Vec::new();
        while *self.peek_kind() != TokKind::RParen {
            args.push(self.parse_expr()?);
            if *self.peek_kind() == TokKind::Comma {
                self.advance();
            } else {
                break;
            }
        }
        self.expect(&TokKind::RParen, "`)`")?;
        Ok(args)
    }
}

fn binop_prec(k: &TokKind) -> Option<(BinOp, u8)> {
    match k {
        TokKind::PipePipe => Some((BinOp::LogOr, 1)),
        TokKind::AmpAmp => Some((BinOp::LogAnd, 2)),
        TokKind::EqEq => Some((BinOp::Eq, 3)),
        TokKind::BangEq => Some((BinOp::Ne, 3)),
        TokKind::Lt => Some((BinOp::Lt, 4)),
        TokKind::Le => Some((BinOp::Le, 4)),
        TokKind::Gt => Some((BinOp::Gt, 4)),
        TokKind::Ge => Some((BinOp::Ge, 4)),
        TokKind::Pipe => Some((BinOp::BitOr, 5)),
        TokKind::Caret => Some((BinOp::BitXor, 6)),
        TokKind::Amp => Some((BinOp::BitAnd, 7)),
        TokKind::Shl => Some((BinOp::Shl, 8)),
        TokKind::Shr => Some((BinOp::Shr, 8)),
        TokKind::Plus => Some((BinOp::Add, 9)),
        TokKind::Minus => Some((BinOp::Sub, 9)),
        TokKind::Star => Some((BinOp::Mul, 10)),
        TokKind::Slash => Some((BinOp::Div, 10)),
        TokKind::Percent => Some((BinOp::Rem, 10)),
        _ => None,
    }
}

fn expr_to_assign_target(expr: Expr, file_name: &str) -> Result<AssignTarget, MindcError> {
    let sp = expr.span;
    match expr.kind {
        ExprKind::Var(v) => Ok(AssignTarget::Var(v)),
        ExprKind::Index { base, index } => {
            let mut fields = Vec::new();
            let mut cur = *base;
            loop {
                match cur.kind {
                    ExprKind::Var(v) => {
                        fields.reverse();
                        return Ok(AssignTarget::Index {
                            base: v,
                            fields,
                            index: *index,
                        });
                    }
                    ExprKind::Field {
                        base: inner,
                        field: f,
                    } => {
                        fields.push(f);
                        cur = *inner;
                    }
                    _ => {
                        return Err(MindcError::new(
                            file_name,
                            sp,
                            "indexed assignment target must be a local byte buffer or struct byte-buffer field".to_string(),
                        ))
                    }
                }
            }
        }
        ExprKind::Field { base, field } => {
            let mut fields = vec![field];
            let mut cur = *base;
            loop {
                match cur.kind {
                    ExprKind::Var(v) => {
                        fields.reverse();
                        return Ok(AssignTarget::Field { base: v, fields });
                    }
                    ExprKind::Field {
                        base: inner,
                        field: f,
                    } => {
                        fields.push(f);
                        cur = *inner;
                    }
                    _ => {
                        return Err(MindcError::new(
                            file_name,
                            sp,
                            "field assignment target must be rooted in a mutable local struct variable".to_string(),
                        ))
                    }
                }
            }
        }
        _ => Err(MindcError::new(
            file_name,
            sp,
            "invalid assignment left-hand side".to_string(),
        )),
    }
}
