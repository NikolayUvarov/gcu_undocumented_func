// Recursive-descent and Pratt parser for the mrc Rust-subset compiler (650-DEV-0022).

use alloc::boxed::Box;
use alloc::format;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;
use super::ast::*;
use super::lexer::{Token, TokenKind};

pub struct Parser<'a> {
    file_name: &'a str,
    tokens: &'a [Token],
    pos: usize,
}

impl<'a> Parser<'a> {
    pub fn new(file_name: &'a str, tokens: &'a [Token]) -> Self {
        Self { file_name, tokens, pos: 0 }
    }

    fn peek(&self) -> &Token {
        &self.tokens[self.pos.min(self.tokens.len() - 1)]
    }

    fn peek_kind(&self) -> &TokenKind {
        &self.peek().kind
    }

    fn peek_n(&self, offset: usize) -> &TokenKind {
        &self.tokens[(self.pos + offset).min(self.tokens.len() - 1)].kind
    }

    fn span(&self) -> Span {
        self.peek().span
    }

    fn bump(&mut self) -> &Token {
        let tok = &self.tokens[self.pos.min(self.tokens.len() - 1)];
        if self.pos + 1 < self.tokens.len() {
            self.pos += 1;
        }
        tok
    }

    fn err(&self, span: Span, msg: impl Into<String>) -> CompileError {
        CompileError {
            file: String::from(self.file_name),
            line: span.line,
            col: span.col,
            message: msg.into(),
        }
    }

    fn expect(&mut self, expected: &TokenKind, label: &str) -> Result<Span, CompileError> {
        let tok = self.peek();
        if &tok.kind == expected {
            let sp = tok.span;
            self.bump();
            Ok(sp)
        } else {
            Err(self.err(tok.span, format!("expected {}", label)))
        }
    }

    fn eat(&mut self, expected: &TokenKind) -> bool {
        if self.peek_kind() == expected {
            self.bump();
            true
        } else {
            false
        }
    }

    fn expect_ident(&mut self) -> Result<(String, Span), CompileError> {
        let tok = self.peek().clone();
        match tok.kind {
            TokenKind::Ident(name) => {
                self.bump();
                Ok((name, tok.span))
            }
            _ => Err(self.err(tok.span, "expected identifier")),
        }
    }

    pub fn parse_module(&mut self) -> Result<ModuleAst, CompileError> {
        self.skip_inner_attrs()?;
        let mut items = Vec::new();
        while self.peek_kind() != &TokenKind::Eof {
            items.push(self.parse_item()?);
        }
        Ok(ModuleAst { items })
    }

    fn parse_inline_module_body(&mut self) -> Result<ModuleAst, CompileError> {
        self.skip_inner_attrs()?;
        let mut items = Vec::new();
        while self.peek_kind() != &TokenKind::RBrace && self.peek_kind() != &TokenKind::Eof {
            items.push(self.parse_item()?);
        }
        self.expect(&TokenKind::RBrace, "`}` closing module")?;
        Ok(ModuleAst { items })
    }

    fn skip_inner_attrs(&mut self) -> Result<(), CompileError> {
        while self.peek_kind() == &TokenKind::Hash && self.peek_n(1) == &TokenKind::Bang {
            let sp = self.span();
            self.bump();
            self.bump();
            self.expect(&TokenKind::LBracket, "`[` in inner attribute")?;
            let (attr, _) = self.expect_ident()?;
            match attr.as_str() {
                "no_std" | "no_main" => {}
                "allow" => {
                    if self.eat(&TokenKind::LParen) {
                        let mut depth = 1usize;
                        while depth > 0 && self.peek_kind() != &TokenKind::Eof {
                            match self.peek_kind() {
                                TokenKind::LParen => depth += 1,
                                TokenKind::RParen => depth -= 1,
                                _ => {}
                            }
                            self.bump();
                        }
                    }
                }
                _ => return Err(self.err(sp, format!("unsupported crate attribute `#![{}]`", attr))),
            }
            self.expect(&TokenKind::RBracket, "`]` closing inner attribute")?;
        }
        Ok(())
    }

    fn skip_outer_attrs(&mut self) -> Result<(), CompileError> {
        while self.peek_kind() == &TokenKind::Hash && self.peek_n(1) == &TokenKind::LBracket {
            let sp = self.span();
            self.bump();
            self.bump();
            let (attr, _) = self.expect_ident()?;
            if attr != "allow" && attr != "inline" {
                return Err(self.err(sp, format!("unsupported attribute `#[{}]`", attr)));
            }
            if self.eat(&TokenKind::LParen) {
                let mut depth = 1usize;
                while depth > 0 && self.peek_kind() != &TokenKind::Eof {
                    match self.peek_kind() {
                        TokenKind::LParen => depth += 1,
                        TokenKind::RParen => depth -= 1,
                        _ => {}
                    }
                    self.bump();
                }
            }
            self.expect(&TokenKind::RBracket, "`]` closing attribute")?;
        }
        Ok(())
    }

    fn parse_item(&mut self) -> Result<Item, CompileError> {
        self.skip_outer_attrs()?;
        let _is_pub = self.eat(&TokenKind::KwPub);
        let sp = self.span();
        match self.peek_kind() {
            TokenKind::KwMod => {
                self.bump();
                let (name, _) = self.expect_ident()?;
                if self.eat(&TokenKind::Semi) {
                    Ok(Item::ModDecl { name, span: sp })
                } else {
                    self.expect(&TokenKind::LBrace, "`{` or `;` after `mod <name>`")?;
                    let body = self.parse_inline_module_body()?;
                    Ok(Item::ModInline { name, body, span: sp })
                }
            }
            TokenKind::KwUse => {
                self.bump();
                let mut path = Vec::new();
                let (first, _) = self.expect_ident()?;
                path.push(first);
                let mut glob = false;
                while self.eat(&TokenKind::ColonColon) {
                    if self.eat(&TokenKind::Star) {
                        glob = true;
                        break;
                    }
                    let (seg, _) = self.expect_ident()?;
                    path.push(seg);
                }
                let alias = if !glob && self.eat(&TokenKind::KwAs) {
                    Some(self.expect_ident()?.0)
                } else {
                    None
                };
                self.expect(&TokenKind::Semi, "`;` after `use`")?;
                Ok(Item::Use { path, glob, alias, span: sp })
            }
            TokenKind::KwConst => {
                self.bump();
                let (name, _) = self.expect_ident()?;
                self.expect(&TokenKind::Colon, "`:` in `const` declaration")?;
                let ty = self.parse_type()?;
                self.expect(&TokenKind::Eq, "`=` in `const` declaration")?;
                let value = self.parse_expr()?;
                self.expect(&TokenKind::Semi, "`;` after `const` value")?;
                Ok(Item::Const { name, ty, value, span: sp })
            }
            TokenKind::KwStruct => {
                self.bump();
                let (name, _) = self.expect_ident()?;
                self.expect(&TokenKind::LBrace, "`{` in `struct` definition")?;
                let mut fields = Vec::new();
                while self.peek_kind() != &TokenKind::RBrace && self.peek_kind() != &TokenKind::Eof {
                    let _ = self.eat(&TokenKind::KwPub);
                    let (fname, fsp) = self.expect_ident()?;
                    self.expect(&TokenKind::Colon, "`:` after struct field name")?;
                    let fty = self.parse_type()?;
                    fields.push((fname, fty, fsp));
                    if !self.eat(&TokenKind::Comma) {
                        break;
                    }
                }
                self.expect(&TokenKind::RBrace, "`}` closing `struct`")?;
                Ok(Item::Struct { name, fields, span: sp })
            }
            TokenKind::KwFn => {
                self.bump();
                let (name, _) = self.expect_ident()?;
                self.expect(&TokenKind::LParen, "`(` after function name")?;
                let mut params = Vec::new();
                while self.peek_kind() != &TokenKind::RParen && self.peek_kind() != &TokenKind::Eof {
                    let psp = self.span();
                    let mutable = self.eat(&TokenKind::KwMut);
                    let (pname, _) = self.expect_ident()?;
                    self.expect(&TokenKind::Colon, "`:` after parameter name")?;
                    let pty = self.parse_type()?;
                    params.push(Param { name: pname, mutable, ty: pty, span: psp });
                    if !self.eat(&TokenKind::Comma) {
                        break;
                    }
                }
                self.expect(&TokenKind::RParen, "`)` closing parameter list")?;
                let ret = if self.eat(&TokenKind::Arrow) {
                    self.parse_type()?
                } else {
                    TypeExpr::Unit
                };
                let body = self.parse_block()?;
                Ok(Item::Fn { name, params, ret, body, span: sp })
            }
            TokenKind::Ident(_) => {
                // Top-level macro items: `mind::request!(...)`, `mind::about!(...)`, `mind::entry!(main);`
                let path = self.parse_path()?;
                self.expect(&TokenKind::Bang, "`!` in top-level macro invocation")?;
                self.expect(&TokenKind::LParen, "`(` in macro invocation")?;
                let last = path.last().map(String::as_str).unwrap_or("");
                match last {
                    "request" => {
                        let flags = self.parse_expr()?;
                        let mut memory_mib = None;
                        if self.eat(&TokenKind::Comma) && self.peek_kind() != &TokenKind::RParen {
                            let (kw, kw_sp) = self.expect_ident()?;
                            if kw != "memory" {
                                return Err(self.err(kw_sp, format!("unsupported request! key `{}`", kw)));
                            }
                            self.expect(&TokenKind::Colon, "`:` after `memory`")?;
                            memory_mib = Some(self.parse_expr()?);
                            let _ = self.eat(&TokenKind::Comma);
                        }
                        self.expect(&TokenKind::RParen, "`)` closing `request!`")?;
                        let _ = self.eat(&TokenKind::Semi);
                        Ok(Item::RequestMacro { flags, memory_mib, span: sp })
                    }
                    "about" => {
                        let tok = self.peek().clone();
                        let text = match tok.kind {
                            TokenKind::Str(s) => {
                                self.bump();
                                s
                            }
                            _ => return Err(self.err(tok.span, "`about!` expects a string literal")),
                        };
                        self.expect(&TokenKind::RParen, "`)` closing `about!`")?;
                        let _ = self.eat(&TokenKind::Semi);
                        Ok(Item::AboutMacro { text, span: sp })
                    }
                    "entry" => {
                        let (entry_fn, entry_sp) = self.expect_ident()?;
                        if entry_fn != "main" {
                            return Err(self.err(entry_sp, "`mind::entry!` in mrc must name `main`"));
                        }
                        self.expect(&TokenKind::RParen, "`)` closing `entry!`")?;
                        let _ = self.eat(&TokenKind::Semi);
                        // Represent as empty inline module so `mind::entry!(main);` is accepted cleanly.
                        Ok(Item::AboutMacro { text: String::new(), span: sp })
                    }
                    _ => Err(self.err(sp, format!("unsupported top-level macro `{}`", last))),
                }
            }
            _ => Err(self.err(sp, "expected item (`fn`, `struct`, `const`, `mod`, `use`, or `mind::request!`)")),
        }
    }

    fn parse_path(&mut self) -> Result<Vec<String>, CompileError> {
        let mut path = Vec::new();
        let (first, _) = self.expect_ident()?;
        path.push(first);
        while self.eat(&TokenKind::ColonColon) {
            let (seg, _) = self.expect_ident()?;
            path.push(seg);
        }
        Ok(path)
    }

    pub fn parse_type(&mut self) -> Result<TypeExpr, CompileError> {
        let sp = self.span();
        match self.peek_kind() {
            TokenKind::LParen => {
                self.bump();
                self.expect(&TokenKind::RParen, "`)` for unit type `()`")?;
                Ok(TypeExpr::Unit)
            }
            TokenKind::Amp => {
                self.bump();
                let mutable = self.eat(&TokenKind::KwMut);
                if self.eat(&TokenKind::LBracket) {
                    let elem = self.parse_type()?;
                    self.expect(&TokenKind::RBracket, "`]` closing slice type")?;
                    if elem != TypeExpr::U8 {
                        return Err(self.err(sp, "slices in mrc subset currently support `&[u8]` and `&mut [u8]`"));
                    }
                    return Ok(TypeExpr::ByteSlice { mutable });
                }
                if !mutable {
                    if let TokenKind::Ident(name) = self.peek_kind() {
                        if name == "str" {
                            self.bump();
                            return Ok(TypeExpr::StrRef);
                        }
                    }
                }
                let inner = self.parse_type()?;
                Ok(TypeExpr::Ref { mutable, inner: Box::new(inner) })
            }
            TokenKind::LBracket => {
                self.bump();
                let elem = self.parse_type()?;
                self.expect(&TokenKind::Semi, "`;` in fixed array type `[T; N]`")?;
                let len = self.parse_expr()?;
                self.expect(&TokenKind::RBracket, "`]` closing array type")?;
                Ok(TypeExpr::Array { elem: Box::new(elem), len })
            }
            TokenKind::Ident(_) => {
                let path = self.parse_path()?;
                if path.len() == 1 {
                    match path[0].as_str() {
                        "bool" => return Ok(TypeExpr::Bool),
                        "u8" => return Ok(TypeExpr::U8),
                        "u16" => return Ok(TypeExpr::U16),
                        "u32" => return Ok(TypeExpr::U32),
                        "u64" => return Ok(TypeExpr::U64),
                        "usize" => return Ok(TypeExpr::Usize),
                        "i32" => return Ok(TypeExpr::I32),
                        "i64" => return Ok(TypeExpr::I64),
                        "isize" => return Ok(TypeExpr::Isize),
                        _ => {}
                    }
                }
                Ok(TypeExpr::Named(path))
            }
            _ => Err(self.err(sp, "expected type")),
        }
    }

    fn parse_block(&mut self) -> Result<Block, CompileError> {
        let sp = self.expect(&TokenKind::LBrace, "`{`")?;
        let mut stmts = Vec::new();
        let mut tail = None;
        while self.peek_kind() != &TokenKind::RBrace && self.peek_kind() != &TokenKind::Eof {
            if self.eat(&TokenKind::Semi) {
                continue;
            }
            match self.peek_kind() {
                TokenKind::KwLet => {
                    stmts.push(self.parse_let_stmt()?);
                }
                TokenKind::KwReturn => {
                    let rsp = self.span();
                    self.bump();
                    let val = if self.peek_kind() == &TokenKind::Semi || self.peek_kind() == &TokenKind::RBrace {
                        None
                    } else {
                        Some(self.parse_expr()?)
                    };
                    let _ = self.eat(&TokenKind::Semi);
                    stmts.push(Stmt::Return { value: val, span: rsp });
                }
                TokenKind::KwBreak => {
                    let bsp = self.span();
                    self.bump();
                    let _ = self.eat(&TokenKind::Semi);
                    stmts.push(Stmt::Break { span: bsp });
                }
                TokenKind::KwContinue => {
                    let csp = self.span();
                    self.bump();
                    let _ = self.eat(&TokenKind::Semi);
                    stmts.push(Stmt::Continue { span: csp });
                }
                TokenKind::KwWhile => {
                    let wsp = self.span();
                    self.bump();
                    let cond = self.parse_expr_with_structs(false)?;
                    let body = self.parse_block()?;
                    stmts.push(Stmt::While { cond, body, span: wsp });
                }
                TokenKind::KwLoop => {
                    let lsp = self.span();
                    self.bump();
                    let body = self.parse_block()?;
                    stmts.push(Stmt::Loop { body, span: lsp });
                }
                TokenKind::KwIf => {
                    let if_stmt = self.parse_if_stmt_or_tail(&mut tail)?;
                    if let Some(s) = if_stmt {
                        stmts.push(s);
                    }
                }
                _ => {
                    // Check for `mind::about!("...");` inside `main`
                    if let Some(about_stmt) = self.try_parse_stmt_macro()? {
                        stmts.push(about_stmt);
                        continue;
                    }
                    let expr = self.parse_expr()?;
                    if let Some(op) = self.eat_assign_op() {
                        let asp = expr.span;
                        let rhs = self.parse_expr()?;
                        self.expect(&TokenKind::Semi, "`;` after assignment")?;
                        stmts.push(Stmt::Assign { target: expr, op, value: rhs, span: asp });
                    } else if self.eat(&TokenKind::Semi) {
                        stmts.push(Stmt::Expr(expr));
                    } else if self.peek_kind() == &TokenKind::RBrace {
                        tail = Some(Box::new(expr));
                    } else if matches!(expr.kind, ExprKind::BlockExpr { .. } | ExprKind::IfExpr { .. }) {
                        stmts.push(Stmt::Expr(expr));
                    } else {
                        return Err(self.err(self.span(), "expected `;` after statement"));
                    }
                }
            }
        }
        self.expect(&TokenKind::RBrace, "`}`")?;
        Ok(Block { stmts, tail, span: sp })
    }

    fn try_parse_stmt_macro(&mut self) -> Result<Option<Stmt>, CompileError> {
        let save = self.pos;
        if let TokenKind::Ident(_) = self.peek_kind() {
            if let Ok(path) = self.parse_path() {
                if self.eat(&TokenKind::Bang) {
                    let sp = self.span();
                    let last = path.last().map(String::as_str).unwrap_or("");
                    if last == "about" {
                        self.expect(&TokenKind::LParen, "`(` after `about!`")?;
                        let tok = self.peek().clone();
                        let text = match tok.kind {
                            TokenKind::Str(s) => {
                                self.bump();
                                s
                            }
                            _ => return Err(self.err(tok.span, "`about!` expects a string literal")),
                        };
                        self.expect(&TokenKind::RParen, "`)` closing `about!`")?;
                        let _ = self.eat(&TokenKind::Semi);
                        return Ok(Some(Stmt::About { text, span: sp }));
                    }
                    return Err(self.err(sp, format!("unsupported macro `{}` in function body", last)));
                }
            }
        }
        self.pos = save;
        Ok(None)
    }

    fn parse_if_stmt_or_tail(&mut self, tail: &mut Option<Box<Expr>>) -> Result<Option<Stmt>, CompileError> {
        let sp = self.span();
        let expr = self.parse_if_expr()?;
        if self.eat(&TokenKind::Semi) {
            Ok(Some(Stmt::Expr(expr)))
        } else if self.peek_kind() == &TokenKind::RBrace {
            *tail = Some(Box::new(expr));
            Ok(None)
        } else {
            Ok(Some(self.if_expr_to_stmt(expr, sp)))
        }
    }

    fn if_expr_to_stmt(&self, expr: Expr, sp: Span) -> Stmt {
        match expr.kind {
            ExprKind::IfExpr { cond, then_expr, else_expr } => {
                let then_block = expr_to_block(*then_expr);
                let else_branch = else_expr.map(|e| {
                    if matches!(e.kind, ExprKind::IfExpr { .. }) {
                        let esp = e.span;
                        Box::new(self.if_expr_to_stmt(*e, esp))
                    } else {
                        let b = expr_to_block(*e);
                        let bsp = b.span;
                        Box::new(Stmt::If {
                            cond: Expr { kind: ExprKind::BoolLit(true), span: bsp },
                            then_block: b,
                            else_branch: None,
                            span: bsp,
                        })
                    }
                });
                Stmt::If { cond: *cond, then_block, else_branch, span: sp }
            }
            _ => Stmt::Expr(expr),
        }
    }

    fn parse_let_stmt(&mut self) -> Result<Stmt, CompileError> {
        let sp = self.expect(&TokenKind::KwLet, "`let`")?;
        let mutable = self.eat(&TokenKind::KwMut);
        let (name, _) = self.expect_ident()?;
        if name == "_" {
            if self.eat(&TokenKind::Colon) {
                let _ = self.parse_type()?;
            }
            self.expect(&TokenKind::Eq, "`=` in `let _ = ...`")?;
            let init = self.parse_expr()?;
            self.expect(&TokenKind::Semi, "`;` after `let`")?;
            return Ok(Stmt::DiscardLet { init, span: sp });
        }
        let ty = if self.eat(&TokenKind::Colon) {
            Some(self.parse_type()?)
        } else {
            None
        };
        self.expect(&TokenKind::Eq, "`=` in `let` statement")?;
        let init = self.parse_expr()?;
        self.expect(&TokenKind::Semi, "`;` after `let` statement")?;
        Ok(Stmt::Let { name, mutable, ty, init, span: sp })
    }

    fn eat_assign_op(&mut self) -> Option<AssignOp> {
        let op = match self.peek_kind() {
            TokenKind::Eq => AssignOp::Assign,
            TokenKind::PlusEq => AssignOp::AddAssign,
            TokenKind::MinusEq => AssignOp::SubAssign,
            TokenKind::StarEq => AssignOp::MulAssign,
            TokenKind::SlashEq => AssignOp::DivAssign,
            TokenKind::PercentEq => AssignOp::RemAssign,
            TokenKind::PipeEq => AssignOp::BitOrAssign,
            TokenKind::AmpEq => AssignOp::BitAndAssign,
            TokenKind::CaretEq => AssignOp::BitXorAssign,
            TokenKind::ShlEq => AssignOp::ShlAssign,
            TokenKind::ShrEq => AssignOp::ShrAssign,
            _ => return None,
        };
        self.bump();
        Some(op)
    }

    pub fn parse_expr(&mut self) -> Result<Expr, CompileError> {
        self.parse_expr_with_structs(true)
    }

    fn parse_expr_with_structs(&mut self, allow_struct_lit: bool) -> Result<Expr, CompileError> {
        self.parse_prec(1, allow_struct_lit)
    }

    fn parse_prec(&mut self, min_prec: u8, allow_struct_lit: bool) -> Result<Expr, CompileError> {
        let mut lhs = self.parse_unary(allow_struct_lit)?;
        loop {
            if self.peek_kind() == &TokenKind::KwAs && 11 >= min_prec {
                let sp = lhs.span;
                self.bump();
                let ty = self.parse_type()?;
                lhs = Expr {
                    kind: ExprKind::Cast { expr: Box::new(lhs), ty: Box::new(ty) },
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
            let sp = lhs.span;
            self.bump();
            let rhs = self.parse_prec(prec + 1, allow_struct_lit)?;
            lhs = Expr {
                kind: ExprKind::Binary { op, lhs: Box::new(lhs), rhs: Box::new(rhs) },
                span: sp,
            };
        }
        Ok(lhs)
    }

    fn parse_unary(&mut self, allow_struct_lit: bool) -> Result<Expr, CompileError> {
        let sp = self.span();
        match self.peek_kind() {
            TokenKind::Minus => {
                self.bump();
                let expr = self.parse_unary(allow_struct_lit)?;
                Ok(Expr { kind: ExprKind::Unary { op: UnOp::Neg, expr: Box::new(expr) }, span: sp })
            }
            TokenKind::Bang => {
                self.bump();
                let expr = self.parse_unary(allow_struct_lit)?;
                Ok(Expr { kind: ExprKind::Unary { op: UnOp::Not, expr: Box::new(expr) }, span: sp })
            }
            TokenKind::Star => {
                self.bump();
                let expr = self.parse_unary(allow_struct_lit)?;
                Ok(Expr { kind: ExprKind::Deref(Box::new(expr)), span: sp })
            }
            TokenKind::Amp => {
                self.bump();
                let mutable = self.eat(&TokenKind::KwMut);
                let inner = self.parse_unary(allow_struct_lit)?;
                // Recognize `&base[start..end]` as a slice expression directly!
                if let ExprKind::Slice { mutable: _, base, start, end } = inner.kind {
                    return Ok(Expr {
                        kind: ExprKind::Slice { mutable, base, start, end },
                        span: sp,
                    });
                }
                Ok(Expr { kind: ExprKind::Borrow { mutable, expr: Box::new(inner) }, span: sp })
            }
            _ => self.parse_postfix(allow_struct_lit),
        }
    }

    fn parse_postfix(&mut self, allow_struct_lit: bool) -> Result<Expr, CompileError> {
        let mut expr = self.parse_primary(allow_struct_lit)?;
        loop {
            match self.peek_kind() {
                TokenKind::Dot => {
                    let sp = expr.span;
                    self.bump();
                    let (name, _) = self.expect_ident()?;
                    if self.eat(&TokenKind::LParen) {
                        let args = self.parse_arg_list()?;
                        expr = Expr {
                            kind: ExprKind::MethodCall { receiver: Box::new(expr), method: name, args },
                            span: sp,
                        };
                    } else {
                        expr = Expr {
                            kind: ExprKind::Field { base: Box::new(expr), field: name },
                            span: sp,
                        };
                    }
                }
                TokenKind::LBracket => {
                    let sp = expr.span;
                    self.bump();
                    let first = self.parse_expr()?;
                    if self.eat(&TokenKind::DotDot) {
                        let second = self.parse_expr()?;
                        self.expect(&TokenKind::RBracket, "`]` closing slice range")?;
                        expr = Expr {
                            kind: ExprKind::Slice {
                                mutable: false,
                                base: Box::new(expr),
                                start: Box::new(first),
                                end: Box::new(second),
                            },
                            span: sp,
                        };
                    } else {
                        self.expect(&TokenKind::RBracket, "`]` closing index")?;
                        expr = Expr {
                            kind: ExprKind::Index { base: Box::new(expr), index: Box::new(first) },
                            span: sp,
                        };
                    }
                }
                _ => break,
            }
        }
        Ok(expr)
    }

    fn parse_primary(&mut self, allow_struct_lit: bool) -> Result<Expr, CompileError> {
        let tok = self.peek().clone();
        match tok.kind {
            TokenKind::Int(v, suf) => {
                self.bump();
                Ok(Expr { kind: ExprKind::IntLit(v, suf), span: tok.span })
            }
            TokenKind::KwTrue => {
                self.bump();
                Ok(Expr { kind: ExprKind::BoolLit(true), span: tok.span })
            }
            TokenKind::KwFalse => {
                self.bump();
                Ok(Expr { kind: ExprKind::BoolLit(false), span: tok.span })
            }
            TokenKind::Str(s) => {
                self.bump();
                Ok(Expr { kind: ExprKind::StrLit(s), span: tok.span })
            }
            TokenKind::ByteStr(b) => {
                self.bump();
                Ok(Expr { kind: ExprKind::ByteStrLit(b), span: tok.span })
            }
            TokenKind::LParen => {
                self.bump();
                if self.eat(&TokenKind::RParen) {
                    return Ok(Expr {
                        kind: ExprKind::BlockExpr { stmts: Vec::new(), tail: None },
                        span: tok.span,
                    });
                }
                let inner = self.parse_expr()?;
                self.expect(&TokenKind::RParen, "`)`")?;
                Ok(inner)
            }
            TokenKind::LBracket => {
                self.bump();
                if self.eat(&TokenKind::RBracket) {
                    return Ok(Expr { kind: ExprKind::ArrayList(Vec::new()), span: tok.span });
                }
                let first = self.parse_expr()?;
                if self.eat(&TokenKind::Semi) {
                    let count = self.parse_expr()?;
                    self.expect(&TokenKind::RBracket, "`]` closing `[val; N]`")?;
                    Ok(Expr {
                        kind: ExprKind::ArrayRepeat { value: Box::new(first), count: Box::new(count) },
                        span: tok.span,
                    })
                } else {
                    let mut items = vec![first];
                    while self.eat(&TokenKind::Comma) {
                        if self.peek_kind() == &TokenKind::RBracket {
                            break;
                        }
                        items.push(self.parse_expr()?);
                    }
                    self.expect(&TokenKind::RBracket, "`]` closing array literal")?;
                    Ok(Expr { kind: ExprKind::ArrayList(items), span: tok.span })
                }
            }
            TokenKind::LBrace => {
                let block = self.parse_block()?;
                Ok(block_to_expr(block))
            }
            TokenKind::KwIf => self.parse_if_expr(),
            TokenKind::Ident(_) => {
                let path = self.parse_path()?;
                if self.eat(&TokenKind::LParen) {
                    let args = self.parse_arg_list()?;
                    return Ok(Expr { kind: ExprKind::Call { callee: path, args }, span: tok.span });
                }
                if allow_struct_lit
                    && self.peek_kind() == &TokenKind::LBrace
                    && path.last().is_some_and(|n| n.bytes().next().is_some_and(|c| c.is_ascii_uppercase()))
                {
                    self.bump();
                    let mut fields = Vec::new();
                    while self.peek_kind() != &TokenKind::RBrace && self.peek_kind() != &TokenKind::Eof {
                        let (fname, fsp) = self.expect_ident()?;
                        let fval = if self.eat(&TokenKind::Colon) {
                            self.parse_expr()?
                        } else {
                            Expr { kind: ExprKind::Path(vec![fname.clone()]), span: fsp }
                        };
                        fields.push((fname, fval, fsp));
                        if !self.eat(&TokenKind::Comma) {
                            break;
                        }
                    }
                    self.expect(&TokenKind::RBrace, "`}` closing struct literal")?;
                    return Ok(Expr { kind: ExprKind::StructLit { path, fields }, span: tok.span });
                }
                Ok(Expr { kind: ExprKind::Path(path), span: tok.span })
            }
            _ => Err(self.err(tok.span, "expected expression")),
        }
    }

    fn parse_if_expr(&mut self) -> Result<Expr, CompileError> {
        let sp = self.expect(&TokenKind::KwIf, "`if`")?;
        let cond = self.parse_expr_with_structs(false)?;
        let then_block = self.parse_block()?;
        let then_expr = block_to_expr(then_block);
        let else_expr = if self.eat(&TokenKind::KwElse) {
            if self.peek_kind() == &TokenKind::KwIf {
                Some(Box::new(self.parse_if_expr()?))
            } else {
                let eb = self.parse_block()?;
                Some(Box::new(block_to_expr(eb)))
            }
        } else {
            None
        };
        Ok(Expr {
            kind: ExprKind::IfExpr {
                cond: Box::new(cond),
                then_expr: Box::new(then_expr),
                else_expr,
            },
            span: sp,
        })
    }

    fn parse_arg_list(&mut self) -> Result<Vec<Expr>, CompileError> {
        let mut args = Vec::new();
        while self.peek_kind() != &TokenKind::RParen && self.peek_kind() != &TokenKind::Eof {
            args.push(self.parse_expr()?);
            if !self.eat(&TokenKind::Comma) {
                break;
            }
        }
        self.expect(&TokenKind::RParen, "`)` closing arguments")?;
        Ok(args)
    }
}

fn binop_prec(tok: &TokenKind) -> Option<(BinOp, u8)> {
    match tok {
        TokenKind::PipePipe => Some((BinOp::Or, 1)),
        TokenKind::AmpAmp => Some((BinOp::And, 2)),
        TokenKind::EqEq => Some((BinOp::Eq, 3)),
        TokenKind::BangEq => Some((BinOp::Ne, 3)),
        TokenKind::Lt => Some((BinOp::Lt, 4)),
        TokenKind::Le => Some((BinOp::Le, 4)),
        TokenKind::Gt => Some((BinOp::Gt, 4)),
        TokenKind::Ge => Some((BinOp::Ge, 4)),
        TokenKind::Pipe => Some((BinOp::BitOr, 5)),
        TokenKind::Caret => Some((BinOp::BitXor, 6)),
        TokenKind::Amp => Some((BinOp::BitAnd, 7)),
        TokenKind::Shl => Some((BinOp::Shl, 8)),
        TokenKind::Shr => Some((BinOp::Shr, 8)),
        TokenKind::Plus => Some((BinOp::Add, 9)),
        TokenKind::Minus => Some((BinOp::Sub, 9)),
        TokenKind::Star => Some((BinOp::Mul, 10)),
        TokenKind::Slash => Some((BinOp::Div, 10)),
        TokenKind::Percent => Some((BinOp::Rem, 10)),
        _ => None,
    }
}

fn block_to_expr(block: Block) -> Expr {
    let sp = block.span;
    Expr {
        kind: ExprKind::BlockExpr {
            stmts: block.stmts.into_iter().map(|s| StmtEq(Box::new(s))).collect(),
            tail: block.tail,
        },
        span: sp,
    }
}

fn expr_to_block(expr: Expr) -> Block {
    let sp = expr.span;
    match expr.kind {
        ExprKind::BlockExpr { stmts, tail } => Block {
            stmts: stmts.into_iter().map(|s| *s.0).collect(),
            tail,
            span: sp,
        },
        _ => Block {
            stmts: Vec::new(),
            tail: Some(Box::new(expr)),
            span: sp,
        },
    }
}
