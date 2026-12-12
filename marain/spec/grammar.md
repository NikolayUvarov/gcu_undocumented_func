# Marain M0 Lexical and Surface Grammar

This document resolves the open question of RFC 001 §16 (*"M0: grammar and diagnostic examples without ambiguity"*) for the M0–M2 Core profile. Every construct in RFC 001 §3.2 and §12 is valid verbatim under this grammar.

## 1. Lexical structure

1. **Encoding:** Source files MUST be valid UTF-8 (`RFC 001 §3.1`). Invalid UTF-8 is rejected before lexing. No implicit Unicode normalization is performed.
2. **Whitespace and comments:** ASCII space (`0x20`), horizontal tab (`0x09`), carriage return (`0x0D`), and line feed (`0x0A`) separate tokens. Line comments begin with `//` and run to the end of the line. Neither whitespace nor comments enter the Core IR or `CodeID`.
3. **Line tracking for postfix disambiguation:** Each token records its byte `Span { start, end }` and 1-based `(line, col)`. A postfix call `f(args)` requires `(` to appear on the same line as the end of `f`, so newline-separated statements inside `{ ... }` never collide with parenthesized expressions or the unit literal `()` on the following line.
4. **Keywords (reserved):**
   `module`, `import`, `as`, `type`, `record`, `enum`, `resource`, `effect`, `handler`, `for`, `contract`, `state`, `rec`, `fn`, `let`, `if`, `else`, `match`, `return`, `perform`, `handle`, `with`, `move`, `borrow`, `freeze`, `drop`, `trap`, `true`, `false`.
5. **Identifiers:**
   - `Ident := [A-Za-z_][A-Za-z0-9_]*` excluding reserved keywords, except `_` alone which is the wildcard token `Underscore`.
   - Conventionally, type/effect/variant/contract names begin with `[A-Z]` and value/effect-row variables begin with `[a-z_]`; name resolution binds declarations by namespace rather than relying on capitalization heuristics, except inside `{ ... }` effect rows where an unbound lowercase identifier in tail position or standalone `{e}` denotes an in-scope effect row parameter.
6. **Literals:**
   - `UnitLit`: `()`
   - `BoolLit`: `true` | `false`
   - `IntLit`: decimal `[0-9][0-9_]*` or hexadecimal `0x[0-9A-Fa-f][0-9A-Fa-f_]*` (parsed as unsigned 64-bit integer magnitude; unary `-` forms signed negative values on signed integer types `I32`, `I64`).
   - `StringLit`: `"..."` with escape sequences `\\`, `\"`, `\n`, `\r`, `\t`, `\0`, `\xHH`.
   - `BytesLit`: `b"..."` with ASCII bytes and the same byte escapes `\xHH`, `\\`, `\"`, `\n`, `\r`, `\t`, `\0`.

## 2. EBNF surface grammar

```ebnf
Module        := ModuleHeader? ImportDecl* TopDecl* EOF ;
ModuleHeader  := "module" Path ";"? ;
Path          := Ident ( "." Ident )* ;

ImportDecl    := "import" Ident "=" StringLit ";"? ;
                 (* StringLit must be a canonical CodeID "mrn1:<64-hex>" *)

TopDecl       := RecordDecl
               | EnumDecl
               | ResourceDecl
               | EffectDecl
               | HandlerDecl
               | ContractDecl
               | RecGroupDecl
               | FnDecl ;

TypeParams    := "<" GenericParam ( "," GenericParam )* ","? ">" ;
GenericParam  := "effect" Ident | Ident ;

RecordDecl    := "record" Ident TypeParams? "{" FieldDeclList? "}" ;
FieldDeclList := FieldDecl ( "," FieldDecl )* ","? ;
FieldDecl     := Ident ":" Type ;

EnumDecl      := "enum" Ident TypeParams? "{" VariantList? "}" ;
VariantList   := VariantDecl ( "," VariantDecl )* ","? ;
VariantDecl   := Ident ( "(" TypeList? ")" )? ;

ResourceDecl  := "resource" Ident ";"? ;

EffectDecl    := "effect" Ident "{" EffectOpDecl* "}" ;
EffectOpDecl  := "fn" Ident "(" ParamList? ")" "->" Type ";"? ;

HandlerDecl   := "handler" Ident ( "(" ParamList? ")" )? "for" Ident "{"
                   HandlerClause ( ","? HandlerClause )* ","?
                 "}" ;
HandlerClause := "return" "(" Ident ")" "=>" Expr
               | Ident "(" IdentList ")" "=>" Expr ;
                 (* Last parameter of an operation clause is the single-shot continuation `resume` *)

ContractDecl  := "contract" Ident "{"
                   ContractProp*
                   StateDecl*
                 "}" ;
ContractProp  := Ident ":" ( IntLit | BoolLit | Ident ) ","? ;
StateDecl     := "state" Ident "{" Transition* "}" ;
Transition    := "send" Ident "(" Type ")" "->" Ident ","?
               | "close" "->" Ident ","? ;

RecGroupDecl  := "rec" "{" FnDecl+ "}"
               | "rec" FnDecl ;

FnDecl        := "fn" Ident TypeParams? "(" ParamList? ")" "->" EffectRow? Type Block ;
ParamList     := Param ( "," Param )* ","? ;
Param         := Ident ":" Type ;
TypeList      := Type ( "," Type )* ","? ;
IdentList     := Ident ( "," Ident )* ","? ;

EffectRow     := "{" "}"
               | "{" Ident ( "," Ident )* ( "|" Ident )? "}" ;

Type          := "Unit" | "Bool"
               | "U8" | "U16" | "U32" | "U64" | "I32" | "I64"
               | "Bytes" | "String" | "Cid"
               | "iso" "<" Type ">"
               | "val" "<" Type ">"
               | "ref" "<" Type ">"
               | "linear" "<" Type ">"
               | "Cap" "<" Ident ">"
               | "MemoryObject" "<" Ident ">"
               | "Endpoint" "<" Ident "," Ident ">"
               | "Receiver" "<" Ident ">"
               | "fn" "(" TypeList? ")" "->" EffectRow? Type
               | Ident ( "<" TypeArgList ">" )? ;
TypeArgList   := TypeOrRowArg ( "," TypeOrRowArg )* ;
TypeOrRowArg  := EffectRow | Type ;

Block         := "{" Stmt* Expr? "}" ;
Stmt          := "let" Ident ( ":" Type )? "=" Expr ";"?
               | Expr ";"
               | Expr ;   (* non-final expression in Block; final Expr without `;` is the block value *)

Expr          := ReturnExpr
               | IfExpr
               | MatchExpr
               | HandleExpr
               | PerformExpr
               | MoveExpr
               | BorrowExpr
               | FreezeExpr
               | DropExpr
               | TrapExpr
               | LambdaExpr
               | OrExpr ;

ReturnExpr    := "return" Expr ;
IfExpr        := "if" Expr Block ( "else" ( IfExpr | Block ) )? ;
MatchExpr     := "match" Expr "{" MatchArm ( ","? MatchArm )* ","? "}" ;
MatchArm      := Pattern "=>" ( Block | Expr ) ;

HandleExpr    := "handle" Expr "with" HandlerTarget ;
HandlerTarget := Ident ( "(" ArgList? ")" )?
               | Ident "{" HandlerClause ( ","? HandlerClause )* ","? "}" ;

PerformExpr   := "perform" Ident "." Ident "(" ArgList? ")" ;
MoveExpr      := "move" Expr ;
BorrowExpr    := "borrow" "(" Expr ")" ;
FreezeExpr    := "freeze" "(" Expr ")" ;
DropExpr      := "drop" "(" Expr ")" ;
TrapExpr      := "trap" "(" StringLit ")" ;
LambdaExpr    := "|" ParamList? "|" ( "->" EffectRow? Type )? Block ;

OrExpr        := AndExpr ( "||" AndExpr )* ;
AndExpr       := EqExpr ( "&&" EqExpr )* ;
EqExpr        := CmpExpr ( ( "==" | "!=" ) CmpExpr )? ;
CmpExpr       := AddExpr ( ( "<" | "<=" | ">" | ">=" ) AddExpr )? ;
AddExpr       := MulExpr ( ( "+" | "-" ) MulExpr )* ;
MulExpr       := UnaryExpr ( ( "*" | "/" | "%" ) UnaryExpr )* ;
UnaryExpr     := ( "!" | "-" ) UnaryExpr | PostfixExpr ;

PostfixExpr   := PrimaryExpr ( "." Ident ( "(" ArgList? ")" )? | SameLine "(" ArgList? ")" )* ;
PrimaryExpr   := "()"
               | IntLit | BoolLit | StringLit | BytesLit
               | "(" Expr ")"
               | Block
               | Ident ( "{" FieldInitList? "}" )? ;

FieldInitList := FieldInit ( "," FieldInit )* ","? ;
FieldInit     := Ident ":" Expr ;
ArgList       := Expr ( "," Expr )* ","? ;

Pattern       := "_"
               | "()"
               | BoolLit | IntLit | StringLit | BytesLit
               | Ident "." Ident ( "(" PatternList? ")" )?
               | Ident "(" PatternList? ")"
               | Ident ;
PatternList   := Pattern ( "," Pattern )* ","? ;
```

## 3. Evaluation order and block normal form

1. **Strict left-to-right order (`RFC 001 §3.1`):** Function arguments, record field initializers (in source order, normalized to record declaration field order after evaluation or required to match declaration order), binary operands (`&&` and `||` short-circuit left-to-right), and sequenced block statements evaluate strictly left-to-right.
2. **Block lowering to Core IR:**
   - An empty block `{}` lowers to `CoreExpr::Lit(CoreLit::Unit)`.
   - A block ending with `Expr ;` appends a trailing `CoreExpr::Lit(CoreLit::Unit)`.
   - `let x = e1; rest` lowers to `CoreExpr::Let { ty, value: e1, body: rest }`, introducing one De Bruijn binder (`index 0` inside `rest`).
   - A non-binding sequenced expression `e1; rest` lowers to `CoreExpr::Seq(e1, rest)` (without shifting De Bruijn indices).
3. **De Bruijn binder normalization:**
   - Every value binder (`fn` parameter, `let` binding, `match` pattern variable, `handler` operation parameter + `resume` parameter, `return(v)` parameter, and closure parameter) pushes onto the lexical value environment stack.
   - Local variable lookup `CoreExpr::Local(idx)` encodes `idx = 0` for the innermost enclosing binder, `idx = 1` for the next outer binder, and so on.
   - Generic type parameters map to `CoreType::TypeVar(0..k)` and effect row parameters map to `EffectVar(0..m)` in declaration order.
   - External import aliases (`import Alias = "mrn1:..."`) are erased during name resolution into `ExtRef { dep_code_id, symbol }`.
