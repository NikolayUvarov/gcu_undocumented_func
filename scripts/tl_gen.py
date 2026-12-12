#!/usr/bin/env python3
"""Deterministic TL (Type Language) schema parser, IEEE CRC32 calculator, Python runtime codec,
and `#![no_std]` + `alloc` Rust generator for MIND Core `mtproto` (`253-COM-0015`).

Reads `mtproto/schema/mtproto.tl` and `mtproto/schema/api.tl` and writes `mtproto/src/tl_generated.rs`
(or verifies byte-for-byte identity with `--check`).
"""

from __future__ import annotations

import argparse
import dataclasses
import pathlib
import re
import struct
import sys
import zlib
from typing import Any, Dict, List, Optional, Tuple

VECTOR_ID = 0x1CB5C415
BOOL_TRUE_ID = 0x997275B5
BOOL_FALSE_ID = 0xBC799737
RPC_RESULT_ID = 0xF35C6D01
MSG_CONTAINER_ID = 0x73F1F8DC

RUST_KEYWORDS = {
    "as", "break", "const", "continue", "crate", "else", "enum", "extern", "false", "fn",
    "for", "if", "impl", "in", "let", "loop", "match", "mod", "move", "mut", "pub", "ref",
    "return", "self", "Self", "static", "struct", "super", "trait", "true", "type", "unsafe",
    "use", "where", "while", "async", "await", "dyn",
}


@dataclasses.dataclass(frozen=True)
class TlField:
    name: str
    raw_type: str
    is_flags_def: bool = False
    flag_bit: Optional[int] = None
    inner_type: str = ""


@dataclasses.dataclass(frozen=True)
class TlCombinator:
    section: str  # "types" or "functions"
    name: str
    constructor_id: int
    explicit_id: bool
    fields: Tuple[TlField, ...]
    result_type: str


@dataclasses.dataclass(frozen=True)
class TlSchema:
    layer: int
    types: Tuple[TlCombinator, ...]
    functions: Tuple[TlCombinator, ...]

    def by_name(self) -> Dict[str, TlCombinator]:
        return {c.name: c for c in (*self.types, *self.functions)}

    def by_id(self) -> Dict[int, TlCombinator]:
        return {c.constructor_id: c for c in (*self.types, *self.functions)}


def canonical_tl_line(name: str, fields: List[TlField], result_type: str) -> str:
    """Normalizes a TL combinator into Telegram's canonical string before IEEE CRC32."""
    parts = [name]
    for f in fields:
        if f.is_flags_def:
            parts.append(f"{f.name}:#")
        else:
            ty = f.raw_type
            ty = re.sub(r"\bbytes\b", "string", ty)
            m = re.match(r"^(flags\.\d+\?)?Vector<(.+)>$", ty)
            if m:
                prefix = m.group(1) or ""
                inner = re.sub(r"\bbytes\b", "string", m.group(2))
                ty = f"{prefix}Vector {inner}"
            parts.append(f"{f.name}:{ty}")
    norm_res = re.sub(r"^Vector<(.+)>$", r"Vector \1", result_type)
    parts.extend(["=", norm_res])
    return " ".join(parts)


def tl_crc32(text: str) -> int:
    return zlib.crc32(text.encode("utf-8")) & 0xFFFFFFFF


def parse_field(token: str) -> TlField:
    if ":" not in token:
        raise ValueError(f"invalid TL field token '{token}'")
    fname, ftype = token.split(":", 1)
    if ftype == "#":
        return TlField(name=fname, raw_type="#", is_flags_def=True, inner_type="u32")
    m = re.match(r"^flags\.(\d+)\?(.+)$", ftype)
    if m:
        return TlField(
            name=fname,
            raw_type=ftype,
            is_flags_def=False,
            flag_bit=int(m.group(1)),
            inner_type=m.group(2),
        )
    return TlField(name=fname, raw_type=ftype, is_flags_def=False, flag_bit=None, inner_type=ftype)


def parse_tl_files(paths: List[pathlib.Path]) -> TlSchema:
    layer = 0
    types_list: List[TlCombinator] = []
    funcs_list: List[TlCombinator] = []
    seen_ids: Dict[int, str] = {}

    for path in paths:
        section = "types"
        for lineno, raw in enumerate(path.read_text(encoding="utf-8").splitlines(), start=1):
            stripped = raw.strip()
            m_layer = re.match(r"^//\s*LAYER\s+(\d+)\b", stripped)
            if m_layer:
                layer = int(m_layer.group(1))
                continue
            line = raw.split("//", 1)[0].strip()
            if not line:
                continue
            if line == "---types---":
                section = "types"
                continue
            if line == "---functions---":
                section = "functions"
                continue
            if not line.endswith(";"):
                raise ValueError(f"{path}:{lineno}: missing trailing ';' in '{line}'")
            body = line[:-1].strip()
            if "=" not in body:
                raise ValueError(f"{path}:{lineno}: missing '=' in '{line}'")
            lhs, rhs = [p.strip() for p in body.split("=", 1)]
            tokens = lhs.split()
            head = tokens[0]
            if "#" in head:
                cname, hex_id = head.split("#", 1)
                cid = int(hex_id, 16)
                explicit = True
            else:
                cname = head
                cid = 0
                explicit = False
            fields = [parse_field(tok) for tok in tokens[1:]]
            if not explicit:
                cid = tl_crc32(canonical_tl_line(cname, fields, rhs))
            if cid in seen_ids:
                raise ValueError(
                    f"{path}:{lineno}: constructor ID {cid:#010x} of '{cname}' collides with '{seen_ids[cid]}'"
                )
            seen_ids[cid] = cname
            comb = TlCombinator(
                section=section,
                name=cname,
                constructor_id=cid,
                explicit_id=explicit,
                fields=tuple(fields),
                result_type=rhs,
            )
            if section == "types":
                types_list.append(comb)
            else:
                funcs_list.append(comb)

    if layer <= 0:
        raise ValueError("no '// LAYER <N>' header found in TL schema files")
    return TlSchema(layer=layer, types=tuple(types_list), functions=tuple(funcs_list))


# ============================================================================
# Naming & Rust Type Emission
# ============================================================================

def pascal_case(tl_name: str) -> str:
    parts = re.split(r"[._]", tl_name)
    out: List[str] = []
    for part in parts:
        if not part:
            continue
        # Split camelCase / acronyms cleanly: `resPQ` -> `Res`, `Pq`; `server_DH_Params` -> `Server`, `Dh`, `Params`
        tokens = re.findall(r"[A-Z]+(?=[A-Z][a-z]|\d|$)|[A-Z]?[a-z]+|\d+", part)
        for t in tokens:
            out.append(t[0].upper() + t[1:].lower())
    return "".join(out)


def snake_case(name: str) -> str:
    parts = re.split(r"[._]", name)
    words: List[str] = []
    for part in parts:
        tokens = re.findall(r"[A-Z]+(?=[A-Z][a-z])|[A-Z]?[a-z]+\d*|[A-Z]+\d*|\d+", part)
        words.extend(t.lower() for t in tokens if t)
    s = "_".join(words)
    if s in RUST_KEYWORDS:
        s = f"{s}_val"
    return s


def struct_name_for(comb: TlCombinator) -> str:
    prefix = "Tl" if comb.section == "types" else "Fn"
    return f"{prefix}{pascal_case(comb.name)}"


def enum_name_for(tl_type: str) -> str:
    return pascal_case(tl_type)


def variant_name_for(comb: TlCombinator, group: List[TlCombinator]) -> str:
    full = pascal_case(comb.name)
    if len(group) == 1:
        return full
    enum_p = enum_name_for(comb.result_type)
    if full.startswith(enum_p) and len(full) > len(enum_p) and not full[len(enum_p)].isdigit():
        short = full[len(enum_p):]
        if short in RUST_KEYWORDS:
            return full
        # Avoid colliding shortened variant names within the same enum.
        others = [pascal_case(other.name) for other in group if other.name != comb.name]
        other_shorts = [
            o[len(enum_p):] if (o.startswith(enum_p) and len(o) > len(enum_p)) else o for o in others
        ]
        if short not in other_shorts:
            return short
    return full


def rust_base_type(tl_type: str) -> str:
    if tl_type == "int":
        return "i32"
    if tl_type == "long":
        return "i64"
    if tl_type == "int128":
        return "[u8; 16]"
    if tl_type == "int256":
        return "[u8; 32]"
    if tl_type == "Bool":
        return "bool"
    if tl_type == "bytes":
        return "Vec<u8>"
    if tl_type == "string":
        return "String"
    m = re.match(r"^Vector<(.+)>$", tl_type)
    if m:
        return f"Vec<{rust_base_type(m.group(1))}>"
    return enum_name_for(tl_type)


def emit_encode_expr(expr: str, tl_type: str) -> str:
    if tl_type == "int":
        return f"w.write_i32({expr});"
    if tl_type == "long":
        return f"w.write_i64({expr});"
    if tl_type == "int128":
        return f"w.write_int128(&{expr});"
    if tl_type == "int256":
        return f"w.write_int256(&{expr});"
    if tl_type == "Bool":
        return f"w.write_bool({expr});"
    if tl_type == "bytes":
        return f"w.write_tl_bytes(&{expr});"
    if tl_type == "string":
        return f"w.write_tl_str(&{expr});"
    m = re.match(r"^Vector<(.+)>$", tl_type)
    if m:
        inner = m.group(1)
        item_enc = emit_encode_ref("item", inner)
        return f"w.write_u32(VECTOR_ID); w.write_u32({expr}.len() as u32); for item in &{expr} {{ {item_enc} }}"
    return f"{expr}.encode_boxed(w);"


def emit_encode_ref(ref_var: str, tl_type: str) -> str:
    if tl_type in ("int", "long", "Bool"):
        return emit_encode_expr(f"*{ref_var}", tl_type)
    if tl_type == "int128":
        return f"w.write_int128({ref_var});"
    if tl_type == "int256":
        return f"w.write_int256({ref_var});"
    if tl_type == "bytes":
        return f"w.write_tl_bytes({ref_var});"
    if tl_type == "string":
        return f"w.write_tl_str({ref_var});"
    return f"{ref_var}.encode_boxed(w);"


def emit_decode_expr(tl_type: str) -> str:
    if tl_type == "int":
        return "r.read_i32()?"
    if tl_type == "long":
        return "r.read_i64()?"
    if tl_type == "int128":
        return "r.read_int128()?"
    if tl_type == "int256":
        return "r.read_int256()?"
    if tl_type == "Bool":
        return "r.read_bool()?"
    if tl_type == "bytes":
        return "r.read_tl_bytes()?"
    if tl_type == "string":
        return "r.read_tl_string()?"
    m = re.match(r"^Vector<(.+)>$", tl_type)
    if m:
        inner = m.group(1)
        inner_ty = rust_base_type(inner)
        inner_dec = emit_decode_expr(inner)
        return f"r.read_vector::<{inner_ty}>(|r| Ok({inner_dec}))?"
    return f"{enum_name_for(tl_type)}::decode_boxed(r)?"


def emit_combinator_struct(comb: TlCombinator) -> str:
    sname = struct_name_for(comb)
    lines: List[str] = []
    lines.append(f"/// TL `{comb.name}#{comb.constructor_id:08x}` -> `{comb.result_type}`.")
    lines.append("#[derive(Clone, Debug, PartialEq, Eq)]")
    rust_fields = [f for f in comb.fields if not f.is_flags_def]
    if not rust_fields:
        lines.append(f"pub struct {sname};")
    else:
        lines.append(f"pub struct {sname} {{")
        for f in rust_fields:
            fn = snake_case(f.name)
            if f.flag_bit is not None and f.inner_type == "true":
                rty = "bool"
            elif f.flag_bit is not None:
                rty = f"Option<{rust_base_type(f.inner_type)}>"
            else:
                rty = rust_base_type(f.inner_type)
            lines.append(f"    pub {fn}: {rty},")
        lines.append("}")

    lines.append(f"impl {sname} {{")
    lines.append(f"    pub const CONSTRUCTOR_ID: u32 = 0x{comb.constructor_id:08x};")
    has_flags = any(f.is_flags_def for f in comb.fields)
    uses_flag_bits = any(f.flag_bit is not None for f in rust_fields)
    w_param = "w: &mut TlWriter" if comb.fields else "_w: &mut TlWriter"
    lines.append(f"    pub fn encode_bare(&self, {w_param}) {{")
    if has_flags:
        if uses_flag_bits:
            lines.append("        let mut flags: u32 = 0;")
        else:
            lines.append("        let flags: u32 = 0;")
        for f in rust_fields:
            if f.flag_bit is not None:
                fn = snake_case(f.name)
                if f.inner_type == "true":
                    lines.append(f"        if self.{fn} {{ flags |= 1u32 << {f.flag_bit}; }}")
                else:
                    lines.append(f"        if self.{fn}.is_some() {{ flags |= 1u32 << {f.flag_bit}; }}")
    for f in comb.fields:
        if f.is_flags_def:
            lines.append("        w.write_u32(flags);")
            continue
        fn = snake_case(f.name)
        if f.flag_bit is not None and f.inner_type == "true":
            continue
        if f.flag_bit is not None:
            enc = emit_encode_ref("val", f.inner_type)
            lines.append(f"        if let Some(ref val) = self.{fn} {{ {enc} }}")
        else:
            lines.append(f"        {emit_encode_expr(f'self.{fn}', f.inner_type)}")
    lines.append("    }")

    lines.append("    pub fn encode_boxed(&self, w: &mut TlWriter) {")
    lines.append("        w.write_u32(Self::CONSTRUCTOR_ID);")
    lines.append("        self.encode_bare(w);")
    lines.append("    }")

    lines.append("    pub fn to_bytes(&self) -> Vec<u8> {")
    lines.append("        let mut w = TlWriter::new();")
    lines.append("        self.encode_boxed(&mut w);")
    lines.append("        w.finish()")
    lines.append("    }")

    r_param = "r: &mut TlReader<'_>" if comb.fields else "_r: &mut TlReader<'_>"
    lines.append(f"    pub fn decode_bare({r_param}) -> Result<Self, TlError> {{")
    for f in comb.fields:
        if f.is_flags_def:
            if uses_flag_bits:
                lines.append("        let flags = r.read_u32()?;")
            else:
                lines.append("        let _flags = r.read_u32()?;")
            continue
        fn = snake_case(f.name)
        if f.flag_bit is not None and f.inner_type == "true":
            lines.append(f"        let {fn} = (flags & (1u32 << {f.flag_bit})) != 0;")
        elif f.flag_bit is not None:
            dec = emit_decode_expr(f.inner_type)
            lines.append(
                f"        let {fn} = if (flags & (1u32 << {f.flag_bit})) != 0 {{ Some({dec}) }} else {{ None }};"
            )
        else:
            lines.append(f"        let {fn} = {emit_decode_expr(f.inner_type)};")
    if not rust_fields:
        lines.append("        Ok(Self)")
    else:
        field_names = ", ".join(snake_case(f.name) for f in rust_fields)
        lines.append(f"        Ok(Self {{ {field_names} }})")
    lines.append("    }")

    lines.append("    pub fn decode_boxed(r: &mut TlReader<'_>) -> Result<Self, TlError> {")
    lines.append("        let id = r.read_u32()?;")
    lines.append("        if id != Self::CONSTRUCTOR_ID {")
    lines.append("            return Err(TlError::UnexpectedConstructor { expected: Self::CONSTRUCTOR_ID, found: id });")
    lines.append("        }")
    lines.append("        Self::decode_bare(r)")
    lines.append("    }")

    lines.append("    pub fn from_bytes(bytes: &[u8]) -> Result<Self, TlError> {")
    lines.append("        let mut r = TlReader::new(bytes);")
    lines.append("        let v = Self::decode_boxed(&mut r)?;")
    lines.append("        r.finish()?;")
    lines.append("        Ok(v)")
    lines.append("    }")

    if comb.section == "functions":
        ret_rust = rust_base_type(comb.result_type)
        ret_dec = emit_decode_expr(comb.result_type)
        lines.append(f"    pub fn decode_response(bytes: &[u8]) -> Result<{ret_rust}, TlError> {{")
        lines.append("        let mut reader = TlReader::new(bytes);")
        lines.append("        let r = &mut reader;")
        lines.append(f"        let v = {ret_dec};")
        lines.append("        r.finish()?;")
        lines.append("        Ok(v)")
        lines.append("    }")

    lines.append("}")
    return "\n".join(lines)


def generate_rust(schema: TlSchema) -> str:
    out: List[str] = []
    out.append("// @generated by `scripts/tl_gen.py` from `mtproto/schema/{mtproto,api}.tl` (253-COM-0015).")
    out.append("// Do not edit by hand; re-run `python3 scripts/tl_gen.py` and commit the updated file.")
    out.append("")
    out.append("use alloc::string::String;")
    out.append("use alloc::vec::Vec;")
    out.append("")
    out.append(f"/// Named Telegram TL schema layer (`issues/253-telegram-and-whatsapp-text-client.md` §2).")
    out.append(f"pub const LAYER: u32 = {schema.layer};")
    out.append(f"pub const VECTOR_ID: u32 = 0x{VECTOR_ID:08x};")
    out.append(f"pub const BOOL_TRUE_ID: u32 = 0x{BOOL_TRUE_ID:08x};")
    out.append(f"pub const BOOL_FALSE_ID: u32 = 0x{BOOL_FALSE_ID:08x};")
    out.append(f"pub const RPC_RESULT_ID: u32 = 0x{RPC_RESULT_ID:08x};")
    out.append(f"pub const MSG_CONTAINER_ID: u32 = 0x{MSG_CONTAINER_ID:08x};")
    out.append("pub const TL_MAX_VECTOR_LEN: usize = 4096;")
    out.append("pub const TL_MAX_BYTES_LEN: usize = 2 * 1024 * 1024;")
    out.append("")
    out.append(
        """#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TlError {
    UnexpectedEof,
    TrailingBytes(usize),
    InvalidBool(u32),
    InvalidVectorHeader(u32),
    VectorTooLong(usize),
    BytesTooLong(usize),
    NonZeroPadding,
    InvalidUtf8,
    UnexpectedConstructor { expected: u32, found: u32 },
    UnknownConstructor { type_name: &'static str, found: u32 },
}

pub struct TlWriter {
    buf: Vec<u8>,
}

impl Default for TlWriter {
    fn default() -> Self {
        Self::new()
    }
}

impl TlWriter {
    pub fn new() -> Self {
        Self { buf: Vec::new() }
    }

    pub fn with_capacity(cap: usize) -> Self {
        Self {
            buf: Vec::with_capacity(cap),
        }
    }

    pub fn write_u32(&mut self, v: u32) {
        self.buf.extend_from_slice(&v.to_le_bytes());
    }

    pub fn write_i32(&mut self, v: i32) {
        self.buf.extend_from_slice(&v.to_le_bytes());
    }

    pub fn write_i64(&mut self, v: i64) {
        self.buf.extend_from_slice(&v.to_le_bytes());
    }

    pub fn write_int128(&mut self, v: &[u8; 16]) {
        self.buf.extend_from_slice(v);
    }

    pub fn write_int256(&mut self, v: &[u8; 32]) {
        self.buf.extend_from_slice(v);
    }

    pub fn write_bool(&mut self, v: bool) {
        self.write_u32(if v { BOOL_TRUE_ID } else { BOOL_FALSE_ID });
    }

    pub fn write_raw(&mut self, bytes: &[u8]) {
        self.buf.extend_from_slice(bytes);
    }

    pub fn write_tl_bytes(&mut self, data: &[u8]) {
        let len = data.len();
        if len < 254 {
            self.buf.push(len as u8);
            self.buf.extend_from_slice(data);
            let pad = (4 - ((1 + len) % 4)) % 4;
            for _ in 0..pad {
                self.buf.push(0);
            }
        } else {
            self.buf.push(254);
            self.buf.push((len & 0xff) as u8);
            self.buf.push(((len >> 8) & 0xff) as u8);
            self.buf.push(((len >> 16) & 0xff) as u8);
            self.buf.extend_from_slice(data);
            let pad = (4 - (len % 4)) % 4;
            for _ in 0..pad {
                self.buf.push(0);
            }
        }
    }

    pub fn write_tl_str(&mut self, s: &str) {
        self.write_tl_bytes(s.as_bytes());
    }

    pub fn as_slice(&self) -> &[u8] {
        &self.buf
    }

    pub fn finish(self) -> Vec<u8> {
        self.buf
    }
}

pub struct TlReader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl<'a> TlReader<'a> {
    pub fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, at: 0 }
    }

    pub fn remaining(&self) -> &'a [u8] {
        &self.bytes[self.at..]
    }

    pub fn position(&self) -> usize {
        self.at
    }

    pub fn take(&mut self, n: usize) -> Result<&'a [u8], TlError> {
        let end = self.at.checked_add(n).ok_or(TlError::UnexpectedEof)?;
        let slice = self.bytes.get(self.at..end).ok_or(TlError::UnexpectedEof)?;
        self.at = end;
        Ok(slice)
    }

    pub fn peek_u32(&self) -> Result<u32, TlError> {
        let b = self.bytes.get(self.at..self.at + 4).ok_or(TlError::UnexpectedEof)?;
        Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    pub fn read_u32(&mut self) -> Result<u32, TlError> {
        let b = self.take(4)?;
        Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    pub fn read_i32(&mut self) -> Result<i32, TlError> {
        let b = self.take(4)?;
        Ok(i32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    pub fn read_i64(&mut self) -> Result<i64, TlError> {
        let b = self.take(8)?;
        Ok(i64::from_le_bytes([b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7]]))
    }

    pub fn read_int128(&mut self) -> Result<[u8; 16], TlError> {
        let b = self.take(16)?;
        let mut out = [0u8; 16];
        out.copy_from_slice(b);
        Ok(out)
    }

    pub fn read_int256(&mut self) -> Result<[u8; 32], TlError> {
        let b = self.take(32)?;
        let mut out = [0u8; 32];
        out.copy_from_slice(b);
        Ok(out)
    }

    pub fn read_bool(&mut self) -> Result<bool, TlError> {
        match self.read_u32()? {
            BOOL_TRUE_ID => Ok(true),
            BOOL_FALSE_ID => Ok(false),
            other => Err(TlError::InvalidBool(other)),
        }
    }

    pub fn read_tl_bytes(&mut self) -> Result<Vec<u8>, TlError> {
        let first = self.take(1)?[0];
        let (len, pad) = if first < 254 {
            let l = first as usize;
            (l, (4 - ((1 + l) % 4)) % 4)
        } else if first == 254 {
            let hdr = self.take(3)?;
            let l = (hdr[0] as usize) | ((hdr[1] as usize) << 8) | ((hdr[2] as usize) << 16);
            (l, (4 - (l % 4)) % 4)
        } else {
            return Err(TlError::BytesTooLong(usize::MAX));
        };
        if len > TL_MAX_BYTES_LEN {
            return Err(TlError::BytesTooLong(len));
        }
        let payload = self.take(len)?;
        let padding = self.take(pad)?;
        if padding.iter().any(|&b| b != 0) {
            return Err(TlError::NonZeroPadding);
        }
        Ok(payload.to_vec())
    }

    pub fn read_tl_string(&mut self) -> Result<String, TlError> {
        let raw = self.read_tl_bytes()?;
        String::from_utf8(raw).map_err(|_| TlError::InvalidUtf8)
    }

    pub fn read_vector<T>(
        &mut self,
        mut read_item: impl FnMut(&mut Self) -> Result<T, TlError>,
    ) -> Result<Vec<T>, TlError> {
        let magic = self.read_u32()?;
        if magic != VECTOR_ID {
            return Err(TlError::InvalidVectorHeader(magic));
        }
        let count = self.read_u32()? as usize;
        if count > TL_MAX_VECTOR_LEN {
            return Err(TlError::VectorTooLong(count));
        }
        let mut out = Vec::with_capacity(count.min(64));
        for _ in 0..count {
            out.push(read_item(self)?);
        }
        Ok(out)
    }

    pub fn finish(&self) -> Result<(), TlError> {
        if self.at == self.bytes.len() {
            Ok(())
        } else {
            Err(TlError::TrailingBytes(self.bytes.len() - self.at))
        }
    }
}
"""
    )

    # Group type combinators by result_type in declaration order.
    groups: Dict[str, List[TlCombinator]] = {}
    for comb in schema.types:
        groups.setdefault(comb.result_type, []).append(comb)

    for comb in schema.types:
        out.append(emit_combinator_struct(comb))
        out.append("")

    for res_type, group in groups.items():
        ename = enum_name_for(res_type)
        out.append(f"/// Boxed TL type `{res_type}`.")
        out.append("#[derive(Clone, Debug, PartialEq, Eq)]")
        out.append(f"pub enum {ename} {{")
        for comb in group:
            vname = variant_name_for(comb, group)
            sname = struct_name_for(comb)
            out.append(f"    {vname}({sname}),")
        out.append("}")
        out.append(f"impl {ename} {{")
        out.append("    pub fn encode_boxed(&self, w: &mut TlWriter) {")
        out.append("        match self {")
        for comb in group:
            vname = variant_name_for(comb, group)
            out.append(f"            Self::{vname}(v) => v.encode_boxed(w),")
        out.append("        }")
        out.append("    }")
        out.append("    pub fn to_bytes(&self) -> Vec<u8> {")
        out.append("        let mut w = TlWriter::new();")
        out.append("        self.encode_boxed(&mut w);")
        out.append("        w.finish()")
        out.append("    }")
        out.append("    pub fn decode_boxed(r: &mut TlReader<'_>) -> Result<Self, TlError> {")
        out.append("        let id = r.read_u32()?;")
        out.append("        match id {")
        for comb in group:
            vname = variant_name_for(comb, group)
            sname = struct_name_for(comb)
            out.append(f"            {sname}::CONSTRUCTOR_ID => Ok(Self::{vname}({sname}::decode_bare(r)?)),")
        out.append(
            f"            other => Err(TlError::UnknownConstructor {{ type_name: \"{res_type}\", found: other }}),"
        )
        out.append("        }")
        out.append("    }")
        out.append("    pub fn from_bytes(bytes: &[u8]) -> Result<Self, TlError> {")
        out.append("        let mut r = TlReader::new(bytes);")
        out.append("        let v = Self::decode_boxed(&mut r)?;")
        out.append("        r.finish()?;")
        out.append("        Ok(v)")
        out.append("    }")
        out.append("}")
        out.append("")

    for comb in schema.functions:
        out.append(emit_combinator_struct(comb))
        out.append("")

    return "\n".join(out)


# ============================================================================
# Python Runtime Binary TL Codec (reused by `tests/mtproto_stub.py`)
# ============================================================================

def py_encode_tl_bytes(data: bytes) -> bytes:
    n = len(data)
    if n < 254:
        pad = (4 - ((1 + n) % 4)) % 4
        return bytes([n]) + data + (b"\x00" * pad)
    pad = (4 - (n % 4)) % 4
    return bytes([254, n & 0xFF, (n >> 8) & 0xFF, (n >> 16) & 0xFF]) + data + (b"\x00" * pad)


def py_decode_tl_bytes(buf: bytes, at: int) -> Tuple[bytes, int]:
    first = buf[at]
    if first < 254:
        n = first
        start = at + 1
        pad = (4 - ((1 + n) % 4)) % 4
    elif first == 254:
        n = buf[at + 1] | (buf[at + 2] << 8) | (buf[at + 3] << 16)
        start = at + 4
        pad = (4 - (n % 4)) % 4
    else:
        raise ValueError("oversized TL bytes prefix 255")
    end = start + n
    return buf[start:end], end + pad


def py_encode_value(schema: TlSchema, tl_type: str, val: Any) -> bytes:
    if tl_type == "int":
        return struct.pack("<i", int(val))
    if tl_type == "long":
        return struct.pack("<q", int(val))
    if tl_type == "int128":
        assert isinstance(val, (bytes, bytearray)) and len(val) == 16
        return bytes(val)
    if tl_type == "int256":
        assert isinstance(val, (bytes, bytearray)) and len(val) == 32
        return bytes(val)
    if tl_type == "Bool":
        return struct.pack("<I", BOOL_TRUE_ID if bool(val) else BOOL_FALSE_ID)
    if tl_type == "bytes":
        return py_encode_tl_bytes(bytes(val))
    if tl_type == "string":
        return py_encode_tl_bytes(str(val).encode("utf-8"))
    m = re.match(r"^Vector<(.+)>$", tl_type)
    if m:
        inner = m.group(1)
        items = list(val)
        chunks = [struct.pack("<II", VECTOR_ID, len(items))]
        for item in items:
            chunks.append(py_encode_value(schema, inner, item))
        return b"".join(chunks)
    # Boxed TL object: `val` is `(combinator_name, dict_of_fields)`.
    cname, fields_dict = val
    return py_encode_combinator(schema, cname, fields_dict, boxed=True)


def py_encode_combinator(schema: TlSchema, cname: str, values: Dict[str, Any], boxed: bool = True) -> bytes:
    comb = schema.by_name()[cname]
    out: List[bytes] = []
    if boxed:
        out.append(struct.pack("<I", comb.constructor_id))
    flags = 0
    for f in comb.fields:
        if f.flag_bit is not None:
            v = values.get(f.name)
            if f.inner_type == "true":
                if v:
                    flags |= 1 << f.flag_bit
            elif v is not None:
                flags |= 1 << f.flag_bit
    for f in comb.fields:
        if f.is_flags_def:
            out.append(struct.pack("<I", flags))
            continue
        if f.flag_bit is not None and f.inner_type == "true":
            continue
        if f.flag_bit is not None:
            v = values.get(f.name)
            if v is not None:
                out.append(py_encode_value(schema, f.inner_type, v))
        else:
            out.append(py_encode_value(schema, f.inner_type, values[f.name]))
    return b"".join(out)


def py_decode_value(schema: TlSchema, tl_type: str, buf: bytes, at: int) -> Tuple[Any, int]:
    if tl_type == "int":
        return struct.unpack_from("<i", buf, at)[0], at + 4
    if tl_type == "long":
        return struct.unpack_from("<q", buf, at)[0], at + 8
    if tl_type == "int128":
        return buf[at : at + 16], at + 16
    if tl_type == "int256":
        return buf[at : at + 32], at + 32
    if tl_type == "Bool":
        cid = struct.unpack_from("<I", buf, at)[0]
        if cid == BOOL_TRUE_ID:
            return True, at + 4
        if cid == BOOL_FALSE_ID:
            return False, at + 4
        raise ValueError(f"invalid TL Bool {cid:#010x}")
    if tl_type == "bytes":
        return py_decode_tl_bytes(buf, at)
    if tl_type == "string":
        raw, nxt = py_decode_tl_bytes(buf, at)
        return raw.decode("utf-8"), nxt
    m = re.match(r"^Vector<(.+)>$", tl_type)
    if m:
        inner = m.group(1)
        vec_id, count = struct.unpack_from("<II", buf, at)
        if vec_id != VECTOR_ID:
            raise ValueError(f"expected Vector#1cb5c415, got {vec_id:#010x}")
        cur = at + 8
        items = []
        for _ in range(count):
            item, cur = py_decode_value(schema, inner, buf, cur)
            items.append(item)
        return items, cur
    return py_decode_boxed(schema, buf, at)


def py_decode_boxed(schema: TlSchema, buf: bytes, at: int = 0) -> Tuple[Tuple[str, Dict[str, Any]], int]:
    cid = struct.unpack_from("<I", buf, at)[0]
    comb = schema.by_id().get(cid)
    if comb is None:
        raise KeyError(f"unknown TL constructor ID {cid:#010x}")
    cur = at + 4
    flags = 0
    out: Dict[str, Any] = {}
    for f in comb.fields:
        if f.is_flags_def:
            flags = struct.unpack_from("<I", buf, cur)[0]
            cur += 4
            continue
        if f.flag_bit is not None and f.inner_type == "true":
            out[f.name] = bool(flags & (1 << f.flag_bit))
        elif f.flag_bit is not None:
            if flags & (1 << f.flag_bit):
                val, cur = py_decode_value(schema, f.inner_type, buf, cur)
                out[f.name] = val
            else:
                out[f.name] = None
        else:
            val, cur = py_decode_value(schema, f.inner_type, buf, cur)
            out[f.name] = val
    return (comb.name, out), cur


def default_paths(repo_root: pathlib.Path) -> Tuple[List[pathlib.Path], pathlib.Path]:
    schemas = [
        repo_root / "mtproto" / "schema" / "mtproto.tl",
        repo_root / "mtproto" / "schema" / "api.tl",
    ]
    out_rs = repo_root / "mtproto" / "src" / "tl_generated.rs"
    return schemas, out_rs


def load_default_schema() -> TlSchema:
    repo_root = pathlib.Path(__file__).resolve().parent.parent
    schemas, _ = default_paths(repo_root)
    return parse_tl_files(schemas)


def main() -> int:
    repo_root = pathlib.Path(__file__).resolve().parent.parent
    def_schemas, def_out = default_paths(repo_root)
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--check", action="store_true", help="verify generated Rust matches committed file")
    ap.add_argument("--out", type=pathlib.Path, default=def_out, help="output Rust file path")
    ap.add_argument("schemas", nargs="*", type=pathlib.Path, default=def_schemas)
    args = ap.parse_args()

    schema = parse_tl_files(list(args.schemas))
    code = generate_rust(schema)
    if args.check:
        if not args.out.exists():
            print(f"{args.out} does not exist", file=sys.stderr)
            return 1
        current = args.out.read_text(encoding="utf-8")
        if current != code:
            print(f"{args.out} is out of date; re-run `python3 scripts/tl_gen.py`", file=sys.stderr)
            return 1
        return 0

    args.out.parent.mkdir(parents=True, exist_ok=True)
    args.out.write_text(code, encoding="utf-8")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
