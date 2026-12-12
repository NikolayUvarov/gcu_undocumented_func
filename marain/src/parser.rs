// Recursive-descent parser for the Marain M0 surface grammar.

use crate::ast::*;
use crate::lexer::{lex, Token, TokenKind};
use crate::span::{Diagnostic, Span};

pub fn parse_module(source: &str) -> Result<Module, Diagnostic> {
    let tokens = lex(source)?;
    let mut parser = Parser { tokens, pos: 0 };
    parser.parse_module()
}

struct Parser {
    tokens: Vec<Token>,
    pos: usize,
}

impl Parser {
    fn peek(&self) -> &Token {
        &self.tokens[self.pos]
    }

    fn peek_kind(&self) -> &TokenKind {
        &self.tokens[self.pos].kind
    }

    fn prev_span(&self) -> Span {
        if self.pos == 0 {
            self.tokens[0].span
        } else {
            self.tokens[self.pos - 1].span
        }
    }

    fn advance(&mut self) -> Token {
        let tok = self.tokens[self.pos].clone();
        if self.pos + 1 < self.tokens.len() {
            self.pos += 1;
        }
        tok
    }

    fn eat(&mut self, expected: &TokenKind) -> bool {
        if self.peek_kind() == expected {
            self.advance();
            true
        } else {
            false
        }
    }

    fn expect(&mut self, expected: &TokenKind, label: &str) -> Result<Span, Diagnostic> {
        if self.peek_kind() == expected {
            Ok(self.advance().span)
        } else {
            Err(Diagnostic::new(
                "parse",
                "EXPECTED_TOKEN",
                format!("expected {}, found {:?}", label, self.peek_kind()),
                Some(self.peek().span),
            ))
        }
    }

    fn expect_ident(&mut self, what: &str) -> Result<(String, Span), Diagnostic> {
        match self.peek_kind() {
            TokenKind::Ident(_) => {
                let tok = self.advance();
                if let TokenKind::Ident(s) = tok.kind {
                    Ok((s, tok.span))
                } else {
                    unreachable!()
                }
            }
            TokenKind::Underscore => {
                let tok = self.advance();
                Ok(("_".to_string(), tok.span))
            }
            _ => Err(Diagnostic::new(
                "parse",
                "EXPECTED_IDENT",
                format!("expected {}, found {:?}", what, self.peek_kind()),
                Some(self.peek().span),
            )),
        }
    }

    fn expect_named_ident(&mut self, what: &str) -> Result<(String, Span), Diagnostic> {
        let (name, sp) = self.expect_ident(what)?;
        if name == "_" {
            return Err(Diagnostic::new(
                "parse",
                "WILDCARD_NOT_ALLOWED",
                format!("`_` is not a valid {}", what),
                Some(sp),
            ));
        }
        Ok((name, sp))
    }

    fn parse_module(&mut self) -> Result<Module, Diagnostic> {
        let name = if self.eat(&TokenKind::Module) {
            let mut path = Vec::new();
            let (first, _) = self.expect_named_ident("module path segment")?;
            path.push(first);
            while self.eat(&TokenKind::Dot) {
                let (seg, _) = self.expect_named_ident("module path segment")?;
                path.push(seg);
            }
            self.eat(&TokenKind::Semi);
            Some(path)
        } else {
            None
        };

        let mut imports = Vec::new();
        while self.peek_kind() == &TokenKind::Import {
            let start = self.advance().span;
            let (alias, _) = self.expect_named_ident("import alias")?;
            self.expect(&TokenKind::Eq, "`=`")?;
            let (cid, end) = match self.peek_kind() {
                TokenKind::Str(_) => {
                    let tok = self.advance();
                    if let TokenKind::Str(s) = tok.kind {
                        (s, tok.span)
                    } else {
                        unreachable!()
                    }
                }
                _ => {
                    return Err(Diagnostic::new(
                        "parse",
                        "EXPECTED_CODE_ID",
                        "expected string CodeID `\"mrn1:...\"` after `=` in import",
                        Some(self.peek().span),
                    ))
                }
            };
            self.eat(&TokenKind::Semi);
            imports.push(ImportDecl {
                alias,
                code_id: cid,
                span: start.merge(end),
            });
        }

        let mut decls = Vec::new();
        while self.peek_kind() != &TokenKind::Eof {
            decls.push(self.parse_top_decl()?);
        }

        Ok(Module { name, imports, decls })
    }

    fn parse_top_decl(&mut self) -> Result<TopDecl, Diagnostic> {
        match self.peek_kind() {
            TokenKind::Record => Ok(TopDecl::Record(self.parse_record_decl()?)),
            TokenKind::Enum => Ok(TopDecl::Enum(self.parse_enum_decl()?)),
            TokenKind::Resource => Ok(TopDecl::Resource(self.parse_resource_decl()?)),
            TokenKind::Effect => Ok(TopDecl::Effect(self.parse_effect_decl()?)),
            TokenKind::Handler => Ok(TopDecl::Handler(self.parse_handler_decl()?)),
            TokenKind::Contract => Ok(TopDecl::Contract(self.parse_contract_decl()?)),
            TokenKind::Rec => Ok(TopDecl::RecGroup(self.parse_rec_group_decl()?)),
            TokenKind::Fn => Ok(TopDecl::Fn(self.parse_fn_decl()?)),
            _ => Err(Diagnostic::new(
                "parse",
                "UNEXPECTED_TOP_DECL",
                format!(
                    "expected top-level declaration (`record`, `enum`, `resource`, `effect`, `handler`, `contract`, `rec`, `fn`), found {:?}",
                    self.peek_kind()
                ),
                Some(self.peek().span),
            )),
        }
    }

    fn parse_generic_params(&mut self) -> Result<Vec<GenericParam>, Diagnostic> {
        if !self.eat(&TokenKind::Lt) {
            return Ok(Vec::new());
        }
        let mut params = Vec::new();
        while self.peek_kind() != &TokenKind::Gt {
            if self.eat(&TokenKind::Effect) {
                let (name, sp) = self.expect_named_ident("effect row parameter")?;
                params.push(GenericParam::Effect(name, sp));
            } else {
                let (name, sp) = self.expect_named_ident("type or effect parameter")?;
                if name.chars().next().map(|c| c.is_ascii_lowercase()).unwrap_or(false) {
                    params.push(GenericParam::Effect(name, sp));
                } else {
                    params.push(GenericParam::Type(name, sp));
                }
            }
            if !self.eat(&TokenKind::Comma) {
                break;
            }
        }
        self.expect(&TokenKind::Gt, "`>`")?;
        Ok(params)
    }

    fn parse_record_decl(&mut self) -> Result<RecordDecl, Diagnostic> {
        let start = self.expect(&TokenKind::Record, "`record`")?;
        let (name, _) = self.expect_named_ident("record name")?;
        let params = self.parse_generic_params()?;
        self.expect(&TokenKind::LBrace, "`{`")?;
        let mut fields = Vec::new();
        while self.peek_kind() != &TokenKind::RBrace {
            let (fname, fsp) = self.expect_named_ident("field name")?;
            self.expect(&TokenKind::Colon, "`:`")?;
            let fty = self.parse_type()?;
            let sp = fsp.merge(fty.span());
            fields.push((fname, fty, sp));
            if !self.eat(&TokenKind::Comma) {
                break;
            }
        }
        let end = self.expect(&TokenKind::RBrace, "`}`")?;
        Ok(RecordDecl {
            name,
            params,
            fields,
            span: start.merge(end),
        })
    }

    fn parse_enum_decl(&mut self) -> Result<EnumDecl, Diagnostic> {
        let start = self.expect(&TokenKind::Enum, "`enum`")?;
        let (name, _) = self.expect_named_ident("enum name")?;
        let params = self.parse_generic_params()?;
        self.expect(&TokenKind::LBrace, "`{`")?;
        let mut variants = Vec::new();
        while self.peek_kind() != &TokenKind::RBrace {
            let (vname, vstart) = self.expect_named_ident("variant name")?;
            let mut payloads = Vec::new();
            let mut vend = vstart;
            if self.eat(&TokenKind::LParen) {
                while self.peek_kind() != &TokenKind::RParen {
                    payloads.push(self.parse_type()?);
                    if !self.eat(&TokenKind::Comma) {
                        break;
                    }
                }
                vend = self.expect(&TokenKind::RParen, "`)`")?;
            }
            variants.push(VariantDecl {
                name: vname,
                payloads,
                span: vstart.merge(vend),
            });
            if !self.eat(&TokenKind::Comma) {
                break;
            }
        }
        let end = self.expect(&TokenKind::RBrace, "`}`")?;
        Ok(EnumDecl {
            name,
            params,
            variants,
            span: start.merge(end),
        })
    }

    fn parse_resource_decl(&mut self) -> Result<ResourceDecl, Diagnostic> {
        let start = self.expect(&TokenKind::Resource, "`resource`")?;
        let (name, end) = self.expect_named_ident("resource name")?;
        self.eat(&TokenKind::Semi);
        Ok(ResourceDecl {
            name,
            span: start.merge(end),
        })
    }

    fn parse_effect_decl(&mut self) -> Result<EffectDecl, Diagnostic> {
        let start = self.expect(&TokenKind::Effect, "`effect`")?;
        let (name, _) = self.expect_named_ident("effect name")?;
        self.expect(&TokenKind::LBrace, "`{`")?;
        let mut ops = Vec::new();
        while self.peek_kind() != &TokenKind::RBrace {
            let op_start = self.expect(&TokenKind::Fn, "`fn` in effect declaration")?;
            let (op_name, _) = self.expect_named_ident("effect operation name")?;
            let params = self.parse_value_params()?;
            self.expect(&TokenKind::Arrow, "`->`")?;
            let ret = self.parse_type()?;
            let op_end = ret.span();
            self.eat(&TokenKind::Semi);
            self.eat(&TokenKind::Comma);
            ops.push(EffectOpDecl {
                name: op_name,
                params,
                ret,
                span: op_start.merge(op_end),
            });
        }
        let end = self.expect(&TokenKind::RBrace, "`}`")?;
        Ok(EffectDecl {
            name,
            ops,
            span: start.merge(end),
        })
    }

    fn parse_handler_decl(&mut self) -> Result<HandlerDecl, Diagnostic> {
        let start = self.expect(&TokenKind::Handler, "`handler`")?;
        let (name, _) = self.expect_named_ident("handler name")?;
        let params = if self.peek_kind() == &TokenKind::LParen {
            self.parse_value_params()?
        } else {
            Vec::new()
        };
        self.expect(&TokenKind::For, "`for`")?;
        let (effect_name, _) = self.expect_named_ident("effect name")?;
        let (return_clause, op_clauses, end) = self.parse_handler_clauses_block()?;
        Ok(HandlerDecl {
            name,
            params,
            effect_name,
            return_clause,
            op_clauses,
            span: start.merge(end),
        })
    }

    fn parse_handler_clauses_block(
        &mut self,
    ) -> Result<(Option<(String, Expr, Span)>, Vec<HandlerOpClause>, Span), Diagnostic> {
        self.expect(&TokenKind::LBrace, "`{`")?;
        let mut return_clause = None;
        let mut op_clauses = Vec::new();
        while self.peek_kind() != &TokenKind::RBrace {
            if self.peek_kind() == &TokenKind::Return {
                let rstart = self.advance().span;
                self.expect(&TokenKind::LParen, "`(`")?;
                let (vname, _) = self.expect_ident("return value binder")?;
                self.expect(&TokenKind::RParen, "`)`")?;
                self.expect(&TokenKind::FatArrow, "`=>`")?;
                let body = self.parse_expr()?;
                let sp = rstart.merge(body.span());
                if return_clause.is_some() {
                    return Err(Diagnostic::new(
                        "parse",
                        "DUPLICATE_RETURN_CLAUSE",
                        "handler cannot define more than one `return` clause",
                        Some(sp),
                    ));
                }
                return_clause = Some((vname, body, sp));
            } else {
                let (op_name, cstart) = self.expect_named_ident("handler operation name")?;
                self.expect(&TokenKind::LParen, "`(`")?;
                let mut names = Vec::new();
                while self.peek_kind() != &TokenKind::RParen {
                    let (p, _) = self.expect_ident("handler clause parameter")?;
                    names.push(p);
                    if !self.eat(&TokenKind::Comma) {
                        break;
                    }
                }
                let rparen = self.expect(&TokenKind::RParen, "`)`")?;
                if names.is_empty() {
                    return Err(Diagnostic::new(
                        "parse",
                        "MISSING_RESUME_PARAM",
                        "handler operation clause must list operation parameters followed by `resume`",
                        Some(cstart.merge(rparen)),
                    ));
                }
                let resume_param = names.pop().unwrap();
                self.expect(&TokenKind::FatArrow, "`=>`")?;
                let body = self.parse_expr()?;
                let cend = body.span();
                op_clauses.push(HandlerOpClause {
                    op_name,
                    params: names,
                    resume_param,
                    body,
                    span: cstart.merge(cend),
                });
            }
            self.eat(&TokenKind::Comma);
        }
        let end = self.expect(&TokenKind::RBrace, "`}`")?;
        Ok((return_clause, op_clauses, end))
    }

    fn parse_contract_decl(&mut self) -> Result<ContractDecl, Diagnostic> {
        let start = self.expect(&TokenKind::Contract, "`contract`")?;
        let (name, _) = self.expect_named_ident("contract name")?;
        self.expect(&TokenKind::LBrace, "`{`")?;
        let mut capacity: Option<u64> = None;
        let mut max_bytes: Option<u64> = None;
        let mut allow_caps = false;
        let mut initial_state: Option<String> = None;
        let mut terminal_state: Option<String> = None;
        let mut states = Vec::new();

        while self.peek_kind() != &TokenKind::RBrace {
            if self.peek_kind() == &TokenKind::State {
                let sstart = self.advance().span;
                let (sname, _) = self.expect_named_ident("state name")?;
                self.expect(&TokenKind::LBrace, "`{`")?;
                let mut transitions = Vec::new();
                let mut close_target = None;
                while self.peek_kind() != &TokenKind::RBrace {
                    let (kw, kw_sp) = self.expect_named_ident("`send` or `close`")?;
                    if kw == "send" {
                        let (tag, _) = self.expect_named_ident("message tag")?;
                        self.expect(&TokenKind::LParen, "`(`")?;
                        let payload = self.parse_type()?;
                        self.expect(&TokenKind::RParen, "`)`")?;
                        self.expect(&TokenKind::Arrow, "`->`")?;
                        let (next_state, nsp) = self.expect_named_ident("target state")?;
                        transitions.push(ContractTransition {
                            tag,
                            payload,
                            next_state,
                            span: kw_sp.merge(nsp),
                        });
                    } else if kw == "close" {
                        self.expect(&TokenKind::Arrow, "`->`")?;
                        let (target, _) = self.expect_named_ident("terminal state")?;
                        close_target = Some(target);
                    } else {
                        return Err(Diagnostic::new(
                            "parse",
                            "INVALID_TRANSITION",
                            format!("expected `send` or `close` inside contract state, found `{}`", kw),
                            Some(kw_sp),
                        ));
                    }
                    self.eat(&TokenKind::Comma);
                }
                let send_end = self.expect(&TokenKind::RBrace, "`}`")?;
                self.eat(&TokenKind::Comma);
                states.push(StateDecl {
                    name: sname,
                    transitions,
                    close_target,
                    span: sstart.merge(send_end),
                });
            } else {
                let (prop, psp) = self.expect_named_ident("contract property")?;
                self.expect(&TokenKind::Colon, "`:`")?;
                match prop.as_str() {
                    "capacity" => match self.peek_kind() {
                        TokenKind::Int(v) => {
                            let val = *v;
                            self.advance();
                            capacity = Some(val);
                        }
                        _ => {
                            return Err(Diagnostic::new(
                                "parse",
                                "EXPECTED_INT",
                                "`capacity` must be an integer",
                                Some(self.peek().span),
                            ))
                        }
                    },
                    "max_bytes" => match self.peek_kind() {
                        TokenKind::Int(v) => {
                            let val = *v;
                            self.advance();
                            max_bytes = Some(val);
                        }
                        _ => {
                            return Err(Diagnostic::new(
                                "parse",
                                "EXPECTED_INT",
                                "`max_bytes` must be an integer",
                                Some(self.peek().span),
                            ))
                        }
                    },
                    "allow_caps" => match self.peek_kind() {
                        TokenKind::True => {
                            self.advance();
                            allow_caps = true;
                        }
                        TokenKind::False => {
                            self.advance();
                            allow_caps = false;
                        }
                        _ => {
                            return Err(Diagnostic::new(
                                "parse",
                                "EXPECTED_BOOL",
                                "`allow_caps` must be `true` or `false`",
                                Some(self.peek().span),
                            ))
                        }
                    },
                    "initial" => {
                        let (st, _) = self.expect_named_ident("initial state name")?;
                        initial_state = Some(st);
                    }
                    "terminal" => {
                        let (st, _) = self.expect_named_ident("terminal state name")?;
                        terminal_state = Some(st);
                    }
                    _ => {
                        return Err(Diagnostic::new(
                            "parse",
                            "UNKNOWN_CONTRACT_PROP",
                            format!("unknown contract property `{}`", prop),
                            Some(psp),
                        ))
                    }
                }
                self.eat(&TokenKind::Comma);
            }
        }
        let end = self.expect(&TokenKind::RBrace, "`}`")?;
        let sp = start.merge(end);
        Ok(ContractDecl {
            name,
            capacity: capacity.unwrap_or(1),
            max_bytes: max_bytes.unwrap_or(4096),
            allow_caps,
            initial_state: initial_state.ok_or_else(|| {
                Diagnostic::new("parse", "MISSING_INITIAL_STATE", "contract requires `initial: <State>`", Some(sp))
            })?,
            terminal_state: terminal_state.ok_or_else(|| {
                Diagnostic::new("parse", "MISSING_TERMINAL_STATE", "contract requires `terminal: <State>`", Some(sp))
            })?,
            states,
            span: sp,
        })
    }

    fn parse_rec_group_decl(&mut self) -> Result<RecGroupDecl, Diagnostic> {
        let start = self.expect(&TokenKind::Rec, "`rec`")?;
        let mut funcs = Vec::new();
        let end = if self.eat(&TokenKind::LBrace) {
            while self.peek_kind() != &TokenKind::RBrace {
                funcs.push(self.parse_fn_decl()?);
            }
            let r = self.expect(&TokenKind::RBrace, "`}`")?;
            if funcs.is_empty() {
                return Err(Diagnostic::new(
                    "parse",
                    "EMPTY_REC_GROUP",
                    "`rec { ... }` must contain at least one `fn`",
                    Some(start.merge(r)),
                ));
            }
            r
        } else {
            let f = self.parse_fn_decl()?;
            let e = f.span;
            funcs.push(f);
            e
        };
        Ok(RecGroupDecl {
            funcs,
            span: start.merge(end),
        })
    }

    fn parse_fn_decl(&mut self) -> Result<FnDecl, Diagnostic> {
        let start = self.expect(&TokenKind::Fn, "`fn`")?;
        let (name, _) = self.expect_named_ident("function name")?;
        let generic_params = self.parse_generic_params()?;
        let params = self.parse_value_params()?;
        self.expect(&TokenKind::Arrow, "`->`")?;
        let effects = if self.peek_kind() == &TokenKind::LBrace {
            self.parse_effect_row()?
        } else {
            EffectRowExpr::pure_at(self.peek().span)
        };
        let ret = self.parse_type()?;
        let body = self.parse_block()?;
        let end = body.span;
        Ok(FnDecl {
            name,
            generic_params,
            params,
            effects,
            ret,
            body,
            span: start.merge(end),
        })
    }

    fn parse_value_params(&mut self) -> Result<Vec<(String, TypeExpr)>, Diagnostic> {
        self.expect(&TokenKind::LParen, "`(`")?;
        let mut params = Vec::new();
        while self.peek_kind() != &TokenKind::RParen {
            let (pname, _) = self.expect_ident("parameter name")?;
            self.expect(&TokenKind::Colon, "`:`")?;
            let pty = self.parse_type()?;
            params.push((pname, pty));
            if !self.eat(&TokenKind::Comma) {
                break;
            }
        }
        self.expect(&TokenKind::RParen, "`)`")?;
        Ok(params)
    }

    fn parse_effect_row(&mut self) -> Result<EffectRowExpr, Diagnostic> {
        let start = self.expect(&TokenKind::LBrace, "`{`")?;
        let mut effects = Vec::new();
        let mut tail = None;
        if self.peek_kind() != &TokenKind::RBrace {
            loop {
                let (name, _) = self.expect_named_ident("effect name or row variable")?;
                let is_lower = name.chars().next().map(|c| c.is_ascii_lowercase()).unwrap_or(false);
                if is_lower && effects.is_empty() && self.peek_kind() == &TokenKind::RBrace {
                    tail = Some(name);
                    break;
                }
                effects.push(name);
                if self.eat(&TokenKind::Comma) {
                    if self.peek_kind() == &TokenKind::RBrace {
                        break;
                    }
                    continue;
                }
                if self.eat(&TokenKind::Pipe) {
                    let (tvar, _) = self.expect_named_ident("effect row variable")?;
                    tail = Some(tvar);
                }
                break;
            }
        }
        let end = self.expect(&TokenKind::RBrace, "`}`")?;
        Ok(EffectRowExpr {
            effects,
            tail,
            span: start.merge(end),
        })
    }

    fn parse_type_or_row_arg(&mut self) -> Result<TypeOrRowArg, Diagnostic> {
        if self.peek_kind() == &TokenKind::LBrace {
            Ok(TypeOrRowArg::Row(self.parse_effect_row()?))
        } else {
            Ok(TypeOrRowArg::Type(self.parse_type()?))
        }
    }

    fn parse_type(&mut self) -> Result<TypeExpr, Diagnostic> {
        if self.peek_kind() == &TokenKind::Fn {
            let start = self.advance().span;
            self.expect(&TokenKind::LParen, "`(`")?;
            let mut params = Vec::new();
            while self.peek_kind() != &TokenKind::RParen {
                params.push(self.parse_type()?);
                if !self.eat(&TokenKind::Comma) {
                    break;
                }
            }
            self.expect(&TokenKind::RParen, "`)`")?;
            self.expect(&TokenKind::Arrow, "`->`")?;
            let effects = if self.peek_kind() == &TokenKind::LBrace {
                self.parse_effect_row()?
            } else {
                EffectRowExpr::pure_at(self.peek().span)
            };
            let ret = self.parse_type()?;
            let end = ret.span();
            return Ok(TypeExpr::Fn {
                params,
                effects,
                ret: Box::new(ret),
                span: start.merge(end),
            });
        }

        let (name, start) = self.expect_named_ident("type name")?;
        let mut args = Vec::new();
        let mut end = start;
        if self.eat(&TokenKind::Lt) {
            while self.peek_kind() != &TokenKind::Gt {
                args.push(self.parse_type_or_row_arg()?);
                if !self.eat(&TokenKind::Comma) {
                    break;
                }
            }
            end = self.expect(&TokenKind::Gt, "`>`")?;
        }
        Ok(TypeExpr::Named {
            name,
            args,
            span: start.merge(end),
        })
    }

    fn parse_block(&mut self) -> Result<Block, Diagnostic> {
        let start = self.expect(&TokenKind::LBrace, "`{`")?;
        let mut stmts = Vec::new();
        let mut tail = None;
        while self.peek_kind() != &TokenKind::RBrace {
            if self.peek_kind() == &TokenKind::Let {
                let lstart = self.advance().span;
                let (name, _) = self.expect_ident("`let` binding name")?;
                let ty = if self.eat(&TokenKind::Colon) {
                    Some(self.parse_type()?)
                } else {
                    None
                };
                self.expect(&TokenKind::Eq, "`=`")?;
                let value = self.parse_expr()?;
                let lend = value.span();
                self.eat(&TokenKind::Semi);
                stmts.push(Stmt::Let {
                    name,
                    ty,
                    value,
                    span: lstart.merge(lend),
                });
            } else {
                let expr = self.parse_expr()?;
                let esp = expr.span();
                if self.eat(&TokenKind::Semi) {
                    stmts.push(Stmt::Expr(expr, esp));
                } else if self.peek_kind() == &TokenKind::RBrace {
                    tail = Some(Box::new(expr));
                    break;
                } else {
                    stmts.push(Stmt::Expr(expr, esp));
                }
            }
        }
        let end = self.expect(&TokenKind::RBrace, "`}`")?;
        Ok(Block {
            stmts,
            tail,
            span: start.merge(end),
        })
    }

    fn parse_expr(&mut self) -> Result<Expr, Diagnostic> {
        match self.peek_kind() {
            TokenKind::Return => {
                let start = self.advance().span;
                let val = self.parse_expr()?;
                let end = val.span();
                Ok(Expr::Return(Box::new(val), start.merge(end)))
            }
            TokenKind::If => self.parse_if_expr(),
            TokenKind::Match => self.parse_match_expr(),
            TokenKind::Handle => self.parse_handle_expr(),
            TokenKind::Perform => self.parse_perform_expr(),
            TokenKind::Move => {
                let start = self.advance().span;
                let inner = self.parse_unary()?;
                let end = inner.span();
                Ok(Expr::Move(Box::new(inner), start.merge(end)))
            }
            TokenKind::Pipe | TokenKind::OrOr => self.parse_lambda_expr(),
            _ => self.parse_or(),
        }
    }

    fn parse_if_expr(&mut self) -> Result<Expr, Diagnostic> {
        let start = self.expect(&TokenKind::If, "`if`")?;
        let cond = self.parse_or_no_struct()?;
        let then_branch = self.parse_block()?;
        let mut end = then_branch.span;
        let else_branch = if self.eat(&TokenKind::Else) {
            if self.peek_kind() == &TokenKind::If {
                let elif = self.parse_if_expr()?;
                end = elif.span();
                Some(Box::new(elif))
            } else {
                let eb = self.parse_block()?;
                end = eb.span;
                Some(Box::new(Expr::Block(eb)))
            }
        } else {
            None
        };
        Ok(Expr::If {
            cond: Box::new(cond),
            then_branch,
            else_branch,
            span: start.merge(end),
        })
    }

    fn parse_match_expr(&mut self) -> Result<Expr, Diagnostic> {
        let start = self.expect(&TokenKind::Match, "`match`")?;
        let scrutinee = self.parse_or_no_struct()?;
        self.expect(&TokenKind::LBrace, "`{`")?;
        let mut arms = Vec::new();
        while self.peek_kind() != &TokenKind::RBrace {
            let pat = self.parse_pattern()?;
            self.expect(&TokenKind::FatArrow, "`=>`")?;
            let body = if self.peek_kind() == &TokenKind::LBrace {
                Expr::Block(self.parse_block()?)
            } else {
                self.parse_expr()?
            };
            let asp = pat.span().merge(body.span());
            arms.push(MatchArm {
                pattern: pat,
                body,
                span: asp,
            });
            self.eat(&TokenKind::Comma);
        }
        let end = self.expect(&TokenKind::RBrace, "`}`")?;
        Ok(Expr::Match {
            scrutinee: Box::new(scrutinee),
            arms,
            span: start.merge(end),
        })
    }

    fn parse_handle_expr(&mut self) -> Result<Expr, Diagnostic> {
        let start = self.expect(&TokenKind::Handle, "`handle`")?;
        let body = self.parse_expr()?;
        self.expect(&TokenKind::With, "`with`")?;
        let (hname, hstart) = self.expect_named_ident("handler or effect name")?;
        let (handler, end) = if self.peek_kind() == &TokenKind::LBrace {
            let (ret_clause, op_clauses, hend) = self.parse_handler_clauses_block()?;
            (
                HandlerTarget::Inline {
                    effect_name: hname,
                    return_clause: ret_clause.map(|(v, e, s)| (v, Box::new(e), s)),
                    op_clauses,
                    span: hstart.merge(hend),
                },
                hend,
            )
        } else if self.eat(&TokenKind::LParen) {
            let mut args = Vec::new();
            while self.peek_kind() != &TokenKind::RParen {
                args.push(self.parse_expr()?);
                if !self.eat(&TokenKind::Comma) {
                    break;
                }
            }
            let hend = self.expect(&TokenKind::RParen, "`)`")?;
            (
                HandlerTarget::Named {
                    name: hname,
                    args,
                    span: hstart.merge(hend),
                },
                hend,
            )
        } else {
            (
                HandlerTarget::Named {
                    name: hname,
                    args: Vec::new(),
                    span: hstart,
                },
                hstart,
            )
        };
        Ok(Expr::Handle {
            body: Box::new(body),
            handler,
            span: start.merge(end),
        })
    }

    fn parse_perform_expr(&mut self) -> Result<Expr, Diagnostic> {
        let start = self.expect(&TokenKind::Perform, "`perform`")?;
        let (effect_name, _) = self.expect_named_ident("effect name")?;
        self.expect(&TokenKind::Dot, "`.`")?;
        let (op_name, _) = self.expect_named_ident("effect operation name")?;
        self.expect(&TokenKind::LParen, "`(`")?;
        let mut args = Vec::new();
        while self.peek_kind() != &TokenKind::RParen {
            args.push(self.parse_expr()?);
            if !self.eat(&TokenKind::Comma) {
                break;
            }
        }
        let end = self.expect(&TokenKind::RParen, "`)`")?;
        Ok(Expr::Perform {
            effect_name,
            op_name,
            args,
            span: start.merge(end),
        })
    }

    fn parse_lambda_expr(&mut self) -> Result<Expr, Diagnostic> {
        let start = self.peek().span;
        let mut params = Vec::new();
        if self.eat(&TokenKind::OrOr) {
            // Zero-parameter closure `|| { ... }`
        } else {
            self.expect(&TokenKind::Pipe, "`|`")?;
            while self.peek_kind() != &TokenKind::Pipe {
                let (pname, _) = self.expect_ident("closure parameter")?;
                self.expect(&TokenKind::Colon, "`:`")?;
                let pty = self.parse_type()?;
                params.push((pname, pty));
                if !self.eat(&TokenKind::Comma) {
                    break;
                }
            }
            self.expect(&TokenKind::Pipe, "`|`")?;
        }
        let (effects, ret) = if self.eat(&TokenKind::Arrow) {
            let eff = if self.peek_kind() == &TokenKind::LBrace {
                Some(self.parse_effect_row()?)
            } else {
                None
            };
            let rty = self.parse_type()?;
            (eff, Some(rty))
        } else {
            (None, None)
        };
        let body = self.parse_block()?;
        let end = body.span;
        Ok(Expr::Lambda {
            params,
            effects,
            ret,
            body,
            span: start.merge(end),
        })
    }

    fn parse_or(&mut self) -> Result<Expr, Diagnostic> {
        self.parse_or_inner(true)
    }

    fn parse_or_no_struct(&mut self) -> Result<Expr, Diagnostic> {
        if self.peek_kind() == &TokenKind::Perform {
            return self.parse_perform_expr();
        }
        if self.peek_kind() == &TokenKind::Handle {
            return self.parse_handle_expr();
        }
        if self.peek_kind() == &TokenKind::Move {
            let start = self.advance().span;
            let inner = self.parse_unary_inner(false)?;
            let end = inner.span();
            return Ok(Expr::Move(Box::new(inner), start.merge(end)));
        }
        self.parse_or_inner(false)
    }

    fn parse_or_inner(&mut self, allow_struct: bool) -> Result<Expr, Diagnostic> {
        let mut lhs = self.parse_and(allow_struct)?;
        while self.eat(&TokenKind::OrOr) {
            let rhs = self.parse_and(allow_struct)?;
            let sp = lhs.span().merge(rhs.span());
            lhs = Expr::Binary {
                op: BinOp::Or,
                lhs: Box::new(lhs),
                rhs: Box::new(rhs),
                span: sp,
            };
        }
        Ok(lhs)
    }

    fn parse_and(&mut self, allow_struct: bool) -> Result<Expr, Diagnostic> {
        let mut lhs = self.parse_eq(allow_struct)?;
        while self.eat(&TokenKind::AndAnd) {
            let rhs = self.parse_eq(allow_struct)?;
            let sp = lhs.span().merge(rhs.span());
            lhs = Expr::Binary {
                op: BinOp::And,
                lhs: Box::new(lhs),
                rhs: Box::new(rhs),
                span: sp,
            };
        }
        Ok(lhs)
    }

    fn parse_eq(&mut self, allow_struct: bool) -> Result<Expr, Diagnostic> {
        let lhs = self.parse_cmp(allow_struct)?;
        let op = match self.peek_kind() {
            TokenKind::EqEq => Some(BinOp::Eq),
            TokenKind::BangEq => Some(BinOp::Ne),
            _ => None,
        };
        if let Some(op) = op {
            self.advance();
            let rhs = self.parse_cmp(allow_struct)?;
            let sp = lhs.span().merge(rhs.span());
            Ok(Expr::Binary {
                op,
                lhs: Box::new(lhs),
                rhs: Box::new(rhs),
                span: sp,
            })
        } else {
            Ok(lhs)
        }
    }

    fn parse_cmp(&mut self, allow_struct: bool) -> Result<Expr, Diagnostic> {
        let lhs = self.parse_add(allow_struct)?;
        let op = match self.peek_kind() {
            TokenKind::Lt => Some(BinOp::Lt),
            TokenKind::Le => Some(BinOp::Le),
            TokenKind::Gt => Some(BinOp::Gt),
            TokenKind::Ge => Some(BinOp::Ge),
            _ => None,
        };
        if let Some(op) = op {
            self.advance();
            let rhs = self.parse_add(allow_struct)?;
            let sp = lhs.span().merge(rhs.span());
            Ok(Expr::Binary {
                op,
                lhs: Box::new(lhs),
                rhs: Box::new(rhs),
                span: sp,
            })
        } else {
            Ok(lhs)
        }
    }

    fn parse_add(&mut self, allow_struct: bool) -> Result<Expr, Diagnostic> {
        let mut lhs = self.parse_mul(allow_struct)?;
        loop {
            let op = match self.peek_kind() {
                TokenKind::Plus => BinOp::Add,
                TokenKind::Minus => BinOp::Sub,
                _ => break,
            };
            self.advance();
            let rhs = self.parse_mul(allow_struct)?;
            let sp = lhs.span().merge(rhs.span());
            lhs = Expr::Binary {
                op,
                lhs: Box::new(lhs),
                rhs: Box::new(rhs),
                span: sp,
            };
        }
        Ok(lhs)
    }

    fn parse_mul(&mut self, allow_struct: bool) -> Result<Expr, Diagnostic> {
        let mut lhs = self.parse_unary_inner(allow_struct)?;
        loop {
            let op = match self.peek_kind() {
                TokenKind::Star => BinOp::Mul,
                TokenKind::Slash => BinOp::Div,
                TokenKind::Percent => BinOp::Rem,
                _ => break,
            };
            self.advance();
            let rhs = self.parse_unary_inner(allow_struct)?;
            let sp = lhs.span().merge(rhs.span());
            lhs = Expr::Binary {
                op,
                lhs: Box::new(lhs),
                rhs: Box::new(rhs),
                span: sp,
            };
        }
        Ok(lhs)
    }

    fn parse_unary(&mut self) -> Result<Expr, Diagnostic> {
        self.parse_unary_inner(true)
    }

    fn parse_unary_inner(&mut self, allow_struct: bool) -> Result<Expr, Diagnostic> {
        match self.peek_kind() {
            TokenKind::Bang => {
                let start = self.advance().span;
                let inner = self.parse_unary_inner(allow_struct)?;
                let end = inner.span();
                Ok(Expr::Unary {
                    op: UnaryOp::Not,
                    expr: Box::new(inner),
                    span: start.merge(end),
                })
            }
            TokenKind::Minus => {
                let start = self.advance().span;
                let inner = self.parse_unary_inner(allow_struct)?;
                let end = inner.span();
                Ok(Expr::Unary {
                    op: UnaryOp::Neg,
                    expr: Box::new(inner),
                    span: start.merge(end),
                })
            }
            TokenKind::Move => {
                let start = self.advance().span;
                let inner = self.parse_unary_inner(allow_struct)?;
                let end = inner.span();
                Ok(Expr::Move(Box::new(inner), start.merge(end)))
            }
            TokenKind::Perform => self.parse_perform_expr(),
            _ => self.parse_postfix(allow_struct),
        }
    }

    fn try_parse_generic_call_or_record_args(&mut self, allow_struct: bool) -> Option<Vec<TypeOrRowArg>> {
        if self.peek_kind() != &TokenKind::Lt {
            return None;
        }
        let saved = self.pos;
        self.advance();
        let mut args = Vec::new();
        while self.peek_kind() != &TokenKind::Gt && self.peek_kind() != &TokenKind::Eof {
            match self.parse_type_or_row_arg() {
                Ok(arg) => args.push(arg),
                Err(_) => {
                    self.pos = saved;
                    return None;
                }
            }
            if !self.eat(&TokenKind::Comma) {
                break;
            }
        }
        if !self.eat(&TokenKind::Gt) {
            self.pos = saved;
            return None;
        }
        let followed_by_call = self.peek_kind() == &TokenKind::LParen;
        let followed_by_record = allow_struct && self.peek_kind() == &TokenKind::LBrace;
        if !args.is_empty() && (followed_by_call || followed_by_record) {
            Some(args)
        } else {
            self.pos = saved;
            None
        }
    }

    fn parse_postfix(&mut self, allow_struct: bool) -> Result<Expr, Diagnostic> {
        let mut expr = self.parse_primary(allow_struct)?;
        loop {
            if self.eat(&TokenKind::Dot) {
                let (member, msp) = self.expect_named_ident("field or member name")?;
                let targs = self.try_parse_generic_call_or_record_args(false).unwrap_or_default();
                let base_expr = match expr {
                    Expr::Var(prefix, psp)
                        if prefix.chars().next().map(|c| c.is_ascii_uppercase()).unwrap_or(false) =>
                    {
                        Expr::Qualified {
                            prefix,
                            member,
                            span: psp.merge(msp),
                        }
                    }
                    base => {
                        let bsp = base.span();
                        Expr::Field {
                            base: Box::new(base),
                            field: member,
                            span: bsp.merge(msp),
                        }
                    }
                };
                if !targs.is_empty() && self.peek_kind() == &TokenKind::LParen {
                    self.advance();
                    let mut args = Vec::new();
                    while self.peek_kind() != &TokenKind::RParen {
                        args.push(self.parse_expr()?);
                        if !self.eat(&TokenKind::Comma) {
                            break;
                        }
                    }
                    let end = self.expect(&TokenKind::RParen, "`)`")?;
                    let sp = base_expr.span().merge(end);
                    expr = Expr::Call {
                        callee: Box::new(base_expr),
                        type_args: targs,
                        args,
                        span: sp,
                    };
                } else {
                    expr = base_expr;
                }
            } else if self.peek_kind() == &TokenKind::LParen && self.peek().span.line == self.prev_span().line {
                self.advance();
                let mut args = Vec::new();
                while self.peek_kind() != &TokenKind::RParen {
                    args.push(self.parse_expr()?);
                    if !self.eat(&TokenKind::Comma) {
                        break;
                    }
                }
                let end = self.expect(&TokenKind::RParen, "`)`")?;
                let sp = expr.span().merge(end);
                expr = Expr::Call {
                    callee: Box::new(expr),
                    type_args: Vec::new(),
                    args,
                    span: sp,
                };
            } else {
                break;
            }
        }
        Ok(expr)
    }

    fn parse_primary(&mut self, allow_struct: bool) -> Result<Expr, Diagnostic> {
        match self.peek_kind() {
            TokenKind::LParen => {
                let start = self.advance().span;
                if self.eat(&TokenKind::RParen) {
                    let end = self.prev_span();
                    return Ok(Expr::Lit(Literal::Unit, start.merge(end)));
                }
                let inner = self.parse_expr()?;
                self.expect(&TokenKind::RParen, "`)`")?;
                Ok(inner)
            }
            TokenKind::LBrace => Ok(Expr::Block(self.parse_block()?)),
            TokenKind::True => {
                let sp = self.advance().span;
                Ok(Expr::Lit(Literal::Bool(true), sp))
            }
            TokenKind::False => {
                let sp = self.advance().span;
                Ok(Expr::Lit(Literal::Bool(false), sp))
            }
            TokenKind::Int(_) => {
                let tok = self.advance();
                if let TokenKind::Int(v) = tok.kind {
                    Ok(Expr::Lit(Literal::Int(v), tok.span))
                } else {
                    unreachable!()
                }
            }
            TokenKind::Str(_) => {
                let tok = self.advance();
                if let TokenKind::Str(s) = tok.kind {
                    Ok(Expr::Lit(Literal::String(s), tok.span))
                } else {
                    unreachable!()
                }
            }
            TokenKind::Bytes(_) => {
                let tok = self.advance();
                if let TokenKind::Bytes(b) = tok.kind {
                    Ok(Expr::Lit(Literal::Bytes(b), tok.span))
                } else {
                    unreachable!()
                }
            }
            TokenKind::Borrow => {
                let start = self.advance().span;
                self.expect(&TokenKind::LParen, "`(` after `borrow`")?;
                let inner = self.parse_expr()?;
                let end = self.expect(&TokenKind::RParen, "`)`")?;
                Ok(Expr::Borrow(Box::new(inner), start.merge(end)))
            }
            TokenKind::Freeze => {
                let start = self.advance().span;
                self.expect(&TokenKind::LParen, "`(` after `freeze`")?;
                let inner = self.parse_expr()?;
                let end = self.expect(&TokenKind::RParen, "`)`")?;
                Ok(Expr::Freeze(Box::new(inner), start.merge(end)))
            }
            TokenKind::Drop => {
                let start = self.advance().span;
                self.expect(&TokenKind::LParen, "`(` after `drop`")?;
                let inner = self.parse_expr()?;
                let end = self.expect(&TokenKind::RParen, "`)`")?;
                Ok(Expr::Drop(Box::new(inner), start.merge(end)))
            }
            TokenKind::Trap => {
                let start = self.advance().span;
                self.expect(&TokenKind::LParen, "`(` after `trap`")?;
                let msg = match self.peek_kind() {
                    TokenKind::Str(_) => {
                        let tok = self.advance();
                        if let TokenKind::Str(s) = tok.kind {
                            s
                        } else {
                            unreachable!()
                        }
                    }
                    _ => {
                        return Err(Diagnostic::new(
                            "parse",
                            "EXPECTED_TRAP_MSG",
                            "`trap(...)` expects a string literal message",
                            Some(self.peek().span),
                        ))
                    }
                };
                let end = self.expect(&TokenKind::RParen, "`)`")?;
                Ok(Expr::Trap(msg, start.merge(end)))
            }
            TokenKind::Ident(_) => {
                let (name, start) = self.expect_named_ident("identifier")?;
                let type_args = self.try_parse_generic_call_or_record_args(allow_struct).unwrap_or_default();
                let is_type_like = name.chars().next().map(|c| c.is_ascii_uppercase()).unwrap_or(false);
                if allow_struct && is_type_like && self.peek_kind() == &TokenKind::LBrace {
                    self.advance();
                    let mut fields = Vec::new();
                    while self.peek_kind() != &TokenKind::RBrace {
                        let (fname, fstart) = self.expect_named_ident("record field name")?;
                        self.expect(&TokenKind::Colon, "`:`")?;
                        let fval = self.parse_expr()?;
                        let fsp = fstart.merge(fval.span());
                        fields.push((fname, fval, fsp));
                        if !self.eat(&TokenKind::Comma) {
                            break;
                        }
                    }
                    let end = self.expect(&TokenKind::RBrace, "`}`")?;
                    return Ok(Expr::RecordInit {
                        name,
                        type_args,
                        fields,
                        span: start.merge(end),
                    });
                }
                if !type_args.is_empty() && self.peek_kind() == &TokenKind::LParen {
                    self.advance();
                    let mut args = Vec::new();
                    while self.peek_kind() != &TokenKind::RParen {
                        args.push(self.parse_expr()?);
                        if !self.eat(&TokenKind::Comma) {
                            break;
                        }
                    }
                    let end = self.expect(&TokenKind::RParen, "`)`")?;
                    return Ok(Expr::Call {
                        callee: Box::new(Expr::Var(name, start)),
                        type_args,
                        args,
                        span: start.merge(end),
                    });
                }
                Ok(Expr::Var(name, start))
            }
            _ => Err(Diagnostic::new(
                "parse",
                "EXPECTED_EXPR",
                format!("expected expression, found {:?}", self.peek_kind()),
                Some(self.peek().span),
            )),
        }
    }

    fn parse_pattern(&mut self) -> Result<Pattern, Diagnostic> {
        match self.peek_kind() {
            TokenKind::Underscore => Ok(Pattern::Wildcard(self.advance().span)),
            TokenKind::LParen => {
                let start = self.advance().span;
                let end = self.expect(&TokenKind::RParen, "`)` in unit pattern `()`")?;
                Ok(Pattern::Lit(Literal::Unit, start.merge(end)))
            }
            TokenKind::True => Ok(Pattern::Lit(Literal::Bool(true), self.advance().span)),
            TokenKind::False => Ok(Pattern::Lit(Literal::Bool(false), self.advance().span)),
            TokenKind::Int(_) => {
                let tok = self.advance();
                if let TokenKind::Int(v) = tok.kind {
                    Ok(Pattern::Lit(Literal::Int(v), tok.span))
                } else {
                    unreachable!()
                }
            }
            TokenKind::Str(_) => {
                let tok = self.advance();
                if let TokenKind::Str(s) = tok.kind {
                    Ok(Pattern::Lit(Literal::String(s), tok.span))
                } else {
                    unreachable!()
                }
            }
            TokenKind::Bytes(_) => {
                let tok = self.advance();
                if let TokenKind::Bytes(b) = tok.kind {
                    Ok(Pattern::Lit(Literal::Bytes(b), tok.span))
                } else {
                    unreachable!()
                }
            }
            TokenKind::Ident(_) => {
                let (first, start) = self.expect_named_ident("pattern identifier")?;
                if self.eat(&TokenKind::Dot) {
                    let (variant, vsp) = self.expect_named_ident("variant name")?;
                    let mut args = Vec::new();
                    let mut end = vsp;
                    if self.eat(&TokenKind::LParen) {
                        while self.peek_kind() != &TokenKind::RParen {
                            args.push(self.parse_pattern()?);
                            if !self.eat(&TokenKind::Comma) {
                                break;
                            }
                        }
                        end = self.expect(&TokenKind::RParen, "`)`")?;
                    }
                    return Ok(Pattern::Variant {
                        enum_prefix: Some(first),
                        variant,
                        args,
                        span: start.merge(end),
                    });
                }
                let is_upper = first.chars().next().map(|c| c.is_ascii_uppercase()).unwrap_or(false);
                if self.eat(&TokenKind::LParen) {
                    let mut args = Vec::new();
                    while self.peek_kind() != &TokenKind::RParen {
                        args.push(self.parse_pattern()?);
                        if !self.eat(&TokenKind::Comma) {
                            break;
                        }
                    }
                    let end = self.expect(&TokenKind::RParen, "`)`")?;
                    return Ok(Pattern::Variant {
                        enum_prefix: None,
                        variant: first,
                        args,
                        span: start.merge(end),
                    });
                }
                if is_upper {
                    return Ok(Pattern::Variant {
                        enum_prefix: None,
                        variant: first,
                        args: Vec::new(),
                        span: start,
                    });
                }
                Ok(Pattern::Bind(first, start))
            }
            _ => Err(Diagnostic::new(
                "parse",
                "EXPECTED_PATTERN",
                format!("expected match pattern, found {:?}", self.peek_kind()),
                Some(self.peek().span),
            )),
        }
    }
}
