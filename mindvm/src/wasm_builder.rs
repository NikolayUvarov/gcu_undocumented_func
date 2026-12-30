//! Pure-Rust, zero-dependency W3C WebAssembly 1.0 + `mind.wasm.component` v1.0/v1.1 + `.mapp` v1 builder API
//! (`#![no_std]` + `alloc`, `#![forbid(unsafe_code)]`).

use alloc::string::{String, ToString};
use alloc::vec::Vec;

use crate::mapp::{
    compute_mapp_code_id, MappAsset, MappComponent, MappError, MappManifest, MappNeed, MappPackage,
    MappStateSchema,
};
use crate::wasm_ir::{
    encode_component_custom_section_payload, push_leb_i32, push_leb_i64, push_leb_u32,
    ComponentProfile, ExportKind, FuncType, MemoryLimits, TableLimits, ValType,
    COMPONENT_CUSTOM_SECTION, WASM_MAGIC, WASM_VERSION,
};

#[derive(Default)]
pub struct CodeEmitter {
    buf: Vec<u8>,
}

impl CodeEmitter {
    pub fn new() -> Self {
        Self { buf: Vec::new() }
    }

    pub fn into_bytes(mut self) -> Vec<u8> {
        self.buf.push(0x0b); // function-ending `end`
        self.buf
    }

    pub fn raw(&mut self, b: u8) -> &mut Self {
        self.buf.push(b);
        self
    }

    pub fn unreachable(&mut self) -> &mut Self {
        self.raw(0x00)
    }

    pub fn block(&mut self, res: Option<ValType>) -> &mut Self {
        self.buf.push(0x02);
        self.buf.push(res.map_or(0x40, ValType::to_byte));
        self
    }

    pub fn loop_(&mut self, res: Option<ValType>) -> &mut Self {
        self.buf.push(0x03);
        self.buf.push(res.map_or(0x40, ValType::to_byte));
        self
    }

    pub fn if_(&mut self, res: Option<ValType>) -> &mut Self {
        self.buf.push(0x04);
        self.buf.push(res.map_or(0x40, ValType::to_byte));
        self
    }

    pub fn else_(&mut self) -> &mut Self {
        self.raw(0x05)
    }

    pub fn end(&mut self) -> &mut Self {
        self.raw(0x0b)
    }

    pub fn br(&mut self, depth: u32) -> &mut Self {
        self.buf.push(0x0c);
        push_leb_u32(&mut self.buf, depth);
        self
    }

    pub fn br_if(&mut self, depth: u32) -> &mut Self {
        self.buf.push(0x0d);
        push_leb_u32(&mut self.buf, depth);
        self
    }

    pub fn br_table(&mut self, targets: &[u32], default: u32) -> &mut Self {
        self.buf.push(0x0e);
        push_leb_u32(&mut self.buf, targets.len() as u32);
        for &t in targets {
            push_leb_u32(&mut self.buf, t);
        }
        push_leb_u32(&mut self.buf, default);
        self
    }

    pub fn return_(&mut self) -> &mut Self {
        self.raw(0x0f)
    }

    pub fn call(&mut self, func_idx: u32) -> &mut Self {
        self.buf.push(0x10);
        push_leb_u32(&mut self.buf, func_idx);
        self
    }

    pub fn call_indirect(&mut self, type_idx: u32) -> &mut Self {
        self.buf.push(0x11);
        push_leb_u32(&mut self.buf, type_idx);
        self.buf.push(0x00);
        self
    }

    pub fn drop_(&mut self) -> &mut Self {
        self.raw(0x1a)
    }

    pub fn select(&mut self) -> &mut Self {
        self.raw(0x1b)
    }

    pub fn local_get(&mut self, idx: u32) -> &mut Self {
        self.buf.push(0x20);
        push_leb_u32(&mut self.buf, idx);
        self
    }

    pub fn local_set(&mut self, idx: u32) -> &mut Self {
        self.buf.push(0x21);
        push_leb_u32(&mut self.buf, idx);
        self
    }

    pub fn local_tee(&mut self, idx: u32) -> &mut Self {
        self.buf.push(0x22);
        push_leb_u32(&mut self.buf, idx);
        self
    }

    pub fn global_get(&mut self, idx: u32) -> &mut Self {
        self.buf.push(0x23);
        push_leb_u32(&mut self.buf, idx);
        self
    }

    pub fn global_set(&mut self, idx: u32) -> &mut Self {
        self.buf.push(0x24);
        push_leb_u32(&mut self.buf, idx);
        self
    }

    pub fn i32_load(&mut self, offset: u32) -> &mut Self {
        self.mem_op(0x28, 2, offset)
    }
    pub fn i64_load(&mut self, offset: u32) -> &mut Self {
        self.mem_op(0x29, 3, offset)
    }
    pub fn f32_load(&mut self, offset: u32) -> &mut Self {
        self.mem_op(0x2a, 2, offset)
    }
    pub fn f64_load(&mut self, offset: u32) -> &mut Self {
        self.mem_op(0x2b, 3, offset)
    }
    pub fn i32_load8_s(&mut self, offset: u32) -> &mut Self {
        self.mem_op(0x2c, 0, offset)
    }
    pub fn i32_load8_u(&mut self, offset: u32) -> &mut Self {
        self.mem_op(0x2d, 0, offset)
    }
    pub fn i32_load16_s(&mut self, offset: u32) -> &mut Self {
        self.mem_op(0x2e, 1, offset)
    }
    pub fn i32_load16_u(&mut self, offset: u32) -> &mut Self {
        self.mem_op(0x2f, 1, offset)
    }
    pub fn i64_load8_s(&mut self, offset: u32) -> &mut Self {
        self.mem_op(0x30, 0, offset)
    }
    pub fn i64_load8_u(&mut self, offset: u32) -> &mut Self {
        self.mem_op(0x31, 0, offset)
    }
    pub fn i64_load16_s(&mut self, offset: u32) -> &mut Self {
        self.mem_op(0x32, 1, offset)
    }
    pub fn i64_load16_u(&mut self, offset: u32) -> &mut Self {
        self.mem_op(0x33, 1, offset)
    }
    pub fn i64_load32_s(&mut self, offset: u32) -> &mut Self {
        self.mem_op(0x34, 2, offset)
    }
    pub fn i64_load32_u(&mut self, offset: u32) -> &mut Self {
        self.mem_op(0x35, 2, offset)
    }
    pub fn i32_store(&mut self, offset: u32) -> &mut Self {
        self.mem_op(0x36, 2, offset)
    }
    pub fn i64_store(&mut self, offset: u32) -> &mut Self {
        self.mem_op(0x37, 3, offset)
    }
    pub fn f32_store(&mut self, offset: u32) -> &mut Self {
        self.mem_op(0x38, 2, offset)
    }
    pub fn f64_store(&mut self, offset: u32) -> &mut Self {
        self.mem_op(0x39, 3, offset)
    }
    pub fn i32_store8(&mut self, offset: u32) -> &mut Self {
        self.mem_op(0x3a, 0, offset)
    }
    pub fn i32_store16(&mut self, offset: u32) -> &mut Self {
        self.mem_op(0x3b, 1, offset)
    }
    pub fn i64_store8(&mut self, offset: u32) -> &mut Self {
        self.mem_op(0x3c, 0, offset)
    }
    pub fn i64_store16(&mut self, offset: u32) -> &mut Self {
        self.mem_op(0x3d, 1, offset)
    }
    pub fn i64_store32(&mut self, offset: u32) -> &mut Self {
        self.mem_op(0x3e, 2, offset)
    }
    pub fn memory_copy(&mut self) -> &mut Self {
        self.buf.extend_from_slice(&[0xfc, 10, 0x00, 0x00]);
        self
    }
    pub fn memory_fill(&mut self) -> &mut Self {
        self.buf.extend_from_slice(&[0xfc, 11, 0x00]);
        self
    }
    pub fn misc_fc(&mut self, sub: u8) -> &mut Self {
        self.buf.push(0xfc);
        self.buf.push(sub);
        self
    }

    fn mem_op(&mut self, op: u8, align: u32, offset: u32) -> &mut Self {
        self.buf.push(op);
        push_leb_u32(&mut self.buf, align);
        push_leb_u32(&mut self.buf, offset);
        self
    }

    pub fn memory_size(&mut self) -> &mut Self {
        self.buf.push(0x3f);
        self.buf.push(0x00);
        self
    }

    pub fn memory_grow(&mut self) -> &mut Self {
        self.buf.push(0x40);
        self.buf.push(0x00);
        self
    }

    pub fn i32_const(&mut self, v: i32) -> &mut Self {
        self.buf.push(0x41);
        push_leb_i32(&mut self.buf, v);
        self
    }

    pub fn i64_const(&mut self, v: i64) -> &mut Self {
        self.buf.push(0x42);
        push_leb_i64(&mut self.buf, v);
        self
    }

    pub fn f32_const_bits(&mut self, bits: u32) -> &mut Self {
        self.buf.push(0x43);
        self.buf.extend_from_slice(&bits.to_le_bytes());
        self
    }

    pub fn f64_const(&mut self, v: f64) -> &mut Self {
        self.f64_const_bits(v.to_bits())
    }

    pub fn f64_const_bits(&mut self, bits: u64) -> &mut Self {
        self.buf.push(0x44);
        self.buf.extend_from_slice(&bits.to_le_bytes());
        self
    }

    pub fn i32_eqz(&mut self) -> &mut Self {
        self.raw(0x45)
    }
    pub fn i32_eq(&mut self) -> &mut Self {
        self.raw(0x46)
    }
    pub fn i32_ne(&mut self) -> &mut Self {
        self.raw(0x47)
    }
    pub fn i32_lt_s(&mut self) -> &mut Self {
        self.raw(0x48)
    }
    pub fn i32_lt_u(&mut self) -> &mut Self {
        self.raw(0x49)
    }
    pub fn i32_gt_s(&mut self) -> &mut Self {
        self.raw(0x4a)
    }
    pub fn i32_gt_u(&mut self) -> &mut Self {
        self.raw(0x4b)
    }
    pub fn i32_le_s(&mut self) -> &mut Self {
        self.raw(0x4c)
    }
    pub fn i32_le_u(&mut self) -> &mut Self {
        self.raw(0x4d)
    }
    pub fn i32_ge_s(&mut self) -> &mut Self {
        self.raw(0x4e)
    }
    pub fn i32_ge_u(&mut self) -> &mut Self {
        self.raw(0x4f)
    }
    pub fn i32_add(&mut self) -> &mut Self {
        self.raw(0x6a)
    }
    pub fn i32_sub(&mut self) -> &mut Self {
        self.raw(0x6b)
    }
    pub fn i32_mul(&mut self) -> &mut Self {
        self.raw(0x6c)
    }
    pub fn i32_div_s(&mut self) -> &mut Self {
        self.raw(0x6d)
    }
    pub fn i32_rem_s(&mut self) -> &mut Self {
        self.raw(0x6f)
    }
    pub fn i32_and(&mut self) -> &mut Self {
        self.raw(0x71)
    }
    pub fn i32_or(&mut self) -> &mut Self {
        self.raw(0x72)
    }
    pub fn i32_xor(&mut self) -> &mut Self {
        self.raw(0x73)
    }
    pub fn i32_shl(&mut self) -> &mut Self {
        self.raw(0x74)
    }
    pub fn i32_shr_s(&mut self) -> &mut Self {
        self.raw(0x75)
    }
    pub fn i32_shr_u(&mut self) -> &mut Self {
        self.raw(0x76)
    }

    pub fn i64_eqz(&mut self) -> &mut Self {
        self.raw(0x50)
    }
    pub fn i64_eq(&mut self) -> &mut Self {
        self.raw(0x51)
    }
    pub fn i64_ne(&mut self) -> &mut Self {
        self.raw(0x52)
    }
    pub fn i64_lt_s(&mut self) -> &mut Self {
        self.raw(0x53)
    }
    pub fn i64_gt_s(&mut self) -> &mut Self {
        self.raw(0x55)
    }
    pub fn i64_le_s(&mut self) -> &mut Self {
        self.raw(0x57)
    }
    pub fn i64_ge_s(&mut self) -> &mut Self {
        self.raw(0x59)
    }
    pub fn i64_add(&mut self) -> &mut Self {
        self.raw(0x7c)
    }
    pub fn i64_sub(&mut self) -> &mut Self {
        self.raw(0x7d)
    }
    pub fn i64_mul(&mut self) -> &mut Self {
        self.raw(0x7e)
    }
    pub fn i64_div_s(&mut self) -> &mut Self {
        self.raw(0x7f)
    }
    pub fn i64_rem_s(&mut self) -> &mut Self {
        self.raw(0x81)
    }
    pub fn i64_and(&mut self) -> &mut Self {
        self.raw(0x83)
    }
    pub fn i64_or(&mut self) -> &mut Self {
        self.raw(0x84)
    }
    pub fn i64_xor(&mut self) -> &mut Self {
        self.raw(0x85)
    }
    pub fn i64_shl(&mut self) -> &mut Self {
        self.raw(0x86)
    }
    pub fn i64_shr_s(&mut self) -> &mut Self {
        self.raw(0x87)
    }
    pub fn i64_shr_u(&mut self) -> &mut Self {
        self.raw(0x88)
    }
    pub fn i32_wrap_i64(&mut self) -> &mut Self {
        self.raw(0xa7)
    }
    pub fn i64_extend_i32_s(&mut self) -> &mut Self {
        self.raw(0xac)
    }
    pub fn i64_extend_i32_u(&mut self) -> &mut Self {
        self.raw(0xad)
    }

    pub fn f32_eq(&mut self) -> &mut Self {
        self.raw(0x5b)
    }
    pub fn f32_ne(&mut self) -> &mut Self {
        self.raw(0x5c)
    }
    pub fn f32_lt(&mut self) -> &mut Self {
        self.raw(0x5d)
    }
    pub fn f32_gt(&mut self) -> &mut Self {
        self.raw(0x5e)
    }
    pub fn f32_le(&mut self) -> &mut Self {
        self.raw(0x5f)
    }
    pub fn f32_ge(&mut self) -> &mut Self {
        self.raw(0x60)
    }
    pub fn f32_neg(&mut self) -> &mut Self {
        self.raw(0x8c)
    }
    pub fn f32_add(&mut self) -> &mut Self {
        self.raw(0x92)
    }
    pub fn f32_sub(&mut self) -> &mut Self {
        self.raw(0x93)
    }
    pub fn f32_mul(&mut self) -> &mut Self {
        self.raw(0x94)
    }
    pub fn f32_div(&mut self) -> &mut Self {
        self.raw(0x95)
    }
    pub fn f32_sqrt(&mut self) -> &mut Self {
        self.raw(0x91)
    }
    pub fn i32_trunc_f32_s(&mut self) -> &mut Self {
        self.raw(0xa8)
    }
    pub fn i64_trunc_f32_s(&mut self) -> &mut Self {
        self.raw(0xae)
    }
    pub fn f32_convert_i32_s(&mut self) -> &mut Self {
        self.raw(0xb2)
    }
    pub fn f32_convert_i64_s(&mut self) -> &mut Self {
        self.raw(0xb4)
    }
    pub fn f32_demote_f64(&mut self) -> &mut Self {
        self.raw(0xb6)
    }
    pub fn f64_promote_f32(&mut self) -> &mut Self {
        self.raw(0xbb)
    }
    pub fn i32_reinterpret_f32(&mut self) -> &mut Self {
        self.raw(0xbc)
    }
    pub fn f32_reinterpret_i32(&mut self) -> &mut Self {
        self.raw(0xbe)
    }

    pub fn f64_eq(&mut self) -> &mut Self {
        self.raw(0x61)
    }
    pub fn f64_ne(&mut self) -> &mut Self {
        self.raw(0x62)
    }
    pub fn f64_lt(&mut self) -> &mut Self {
        self.raw(0x63)
    }
    pub fn f64_gt(&mut self) -> &mut Self {
        self.raw(0x64)
    }
    pub fn f64_le(&mut self) -> &mut Self {
        self.raw(0x65)
    }
    pub fn f64_ge(&mut self) -> &mut Self {
        self.raw(0x66)
    }
    pub fn f64_abs(&mut self) -> &mut Self {
        self.raw(0x99)
    }
    pub fn f64_neg(&mut self) -> &mut Self {
        self.raw(0x9a)
    }
    pub fn f64_ceil(&mut self) -> &mut Self {
        self.raw(0x9b)
    }
    pub fn f64_floor(&mut self) -> &mut Self {
        self.raw(0x9c)
    }
    pub fn f64_nearest(&mut self) -> &mut Self {
        self.raw(0x9e)
    }
    pub fn f64_sqrt(&mut self) -> &mut Self {
        self.raw(0x9f)
    }
    pub fn f64_add(&mut self) -> &mut Self {
        self.raw(0xa0)
    }
    pub fn f64_sub(&mut self) -> &mut Self {
        self.raw(0xa1)
    }
    pub fn f64_mul(&mut self) -> &mut Self {
        self.raw(0xa2)
    }
    pub fn f64_div(&mut self) -> &mut Self {
        self.raw(0xa3)
    }
    pub fn f64_min(&mut self) -> &mut Self {
        self.raw(0xa4)
    }
    pub fn f64_max(&mut self) -> &mut Self {
        self.raw(0xa5)
    }
    pub fn i32_trunc_f64_s(&mut self) -> &mut Self {
        self.raw(0xaa)
    }
    pub fn i64_trunc_f64_s(&mut self) -> &mut Self {
        self.raw(0xb0)
    }
    pub fn f64_convert_i32_s(&mut self) -> &mut Self {
        self.raw(0xb7)
    }
    pub fn f64_convert_i64_s(&mut self) -> &mut Self {
        self.raw(0xb9)
    }
    pub fn i64_reinterpret_f64(&mut self) -> &mut Self {
        self.raw(0xbd)
    }
    pub fn f64_reinterpret_i64(&mut self) -> &mut Self {
        self.raw(0xbf)
    }
}

pub struct WasmModuleBuilder {
    profile: Option<ComponentProfile>,
    code_id_override: Option<String>,
    required_needs: Vec<String>,
    types: Vec<FuncType>,
    imports: Vec<(String, String, u32)>,
    funcs: Vec<(u32, Vec<ValType>, Vec<u8>)>,
    table: Option<TableLimits>,
    elems: Vec<(u32, Vec<u32>)>,
    memory: Option<MemoryLimits>,
    globals: Vec<(ValType, bool, u64)>,
    exports: Vec<(String, ExportKind, u32)>,
    data: Vec<(u32, Vec<u8>)>,
}

impl WasmModuleBuilder {
    pub fn new(profile: ComponentProfile) -> Self {
        Self {
            profile: Some(profile),
            code_id_override: None,
            required_needs: Vec::new(),
            types: Vec::new(),
            imports: Vec::new(),
            funcs: Vec::new(),
            table: None,
            elems: Vec::new(),
            memory: Some(MemoryLimits {
                min_pages: 1,
                max_pages: Some(16),
            }),
            globals: Vec::new(),
            exports: Vec::new(),
            data: Vec::new(),
        }
    }

    pub fn with_required_needs(mut self, needs: Vec<String>) -> Self {
        self.required_needs = needs;
        self
    }

    pub fn add_global(&mut self, vt: ValType, mutable: bool, init_bits: u64) -> u32 {
        let idx = self.globals.len() as u32;
        self.globals.push((vt, mutable, init_bits));
        idx
    }

    pub fn without_component_meta(mut self) -> Self {
        self.profile = None;
        self
    }

    pub fn with_memory(mut self, min_pages: u32, max_pages: Option<u32>) -> Self {
        self.memory = Some(MemoryLimits {
            min_pages,
            max_pages,
        });
        self
    }

    pub fn with_table(mut self, min_elems: u32, max_elems: Option<u32>) -> Self {
        self.table = Some(TableLimits {
            min_elems,
            max_elems,
        });
        self
    }

    pub fn add_elem(&mut self, offset: u32, func_indices: Vec<u32>) {
        self.elems.push((offset, func_indices));
    }

    pub fn with_code_id(mut self, code_id: &str) -> Self {
        self.code_id_override = Some(code_id.to_string());
        self
    }

    pub fn intern_type(&mut self, params: &[ValType], results: &[ValType]) -> u32 {
        let ft = FuncType {
            params: params.to_vec(),
            results: results.to_vec(),
        };
        if let Some(idx) = self.types.iter().position(|t| t == &ft) {
            return idx as u32;
        }
        let idx = self.types.len() as u32;
        self.types.push(ft);
        idx
    }

    pub fn add_import(
        &mut self,
        module: &str,
        name: &str,
        params: &[ValType],
        results: &[ValType],
    ) -> u32 {
        assert!(
            self.funcs.is_empty(),
            "imports must be registered before defined functions"
        );
        let tidx = self.intern_type(params, results);
        let fidx = self.imports.len() as u32;
        self.imports
            .push((module.to_string(), name.to_string(), tidx));
        fidx
    }

    pub fn add_func(
        &mut self,
        export_name: Option<&str>,
        params: &[ValType],
        results: &[ValType],
        locals: &[ValType],
        body: Vec<u8>,
    ) -> u32 {
        let tidx = self.intern_type(params, results);
        let fidx = (self.imports.len() + self.funcs.len()) as u32;
        self.funcs.push((tidx, locals.to_vec(), body));
        if let Some(en) = export_name {
            self.exports.push((en.to_string(), ExportKind::Func, fidx));
        }
        fidx
    }

    pub fn add_data(&mut self, offset: u32, bytes: &[u8]) -> (i32, i32) {
        let len = bytes.len() as i32;
        self.data.push((offset, bytes.to_vec()));
        (offset as i32, len)
    }

    pub fn finish(&self) -> (Vec<u8>, String) {
        let mut wasm = Vec::new();
        wasm.extend_from_slice(WASM_MAGIC);
        wasm.extend_from_slice(&WASM_VERSION);

        // Section 1: Types
        if !self.types.is_empty() {
            let mut s = Vec::new();
            push_leb_u32(&mut s, self.types.len() as u32);
            for ft in &self.types {
                s.push(0x60);
                push_leb_u32(&mut s, ft.params.len() as u32);
                for &p in &ft.params {
                    s.push(p.to_byte());
                }
                push_leb_u32(&mut s, ft.results.len() as u32);
                for &r in &ft.results {
                    s.push(r.to_byte());
                }
            }
            write_wasm_sec(&mut wasm, 1, &s);
        }

        // Section 2: Imports
        if !self.imports.is_empty() {
            let mut s = Vec::new();
            push_leb_u32(&mut s, self.imports.len() as u32);
            for (m, n, tidx) in &self.imports {
                write_wasm_name(&mut s, m);
                write_wasm_name(&mut s, n);
                s.push(0x00);
                push_leb_u32(&mut s, *tidx);
            }
            write_wasm_sec(&mut wasm, 2, &s);
        }

        // Section 3: Functions
        if !self.funcs.is_empty() {
            let mut s = Vec::new();
            push_leb_u32(&mut s, self.funcs.len() as u32);
            for (tidx, _, _) in &self.funcs {
                push_leb_u32(&mut s, *tidx);
            }
            write_wasm_sec(&mut wasm, 3, &s);
        }

        // Section 4: Table
        if let Some(tbl) = self.table {
            let mut s = Vec::new();
            push_leb_u32(&mut s, 1);
            s.push(0x70); // funcref
            match tbl.max_elems {
                None => {
                    s.push(0x00);
                    push_leb_u32(&mut s, tbl.min_elems);
                }
                Some(max) => {
                    s.push(0x01);
                    push_leb_u32(&mut s, tbl.min_elems);
                    push_leb_u32(&mut s, max);
                }
            }
            write_wasm_sec(&mut wasm, 4, &s);
        }

        // Section 5: Memory
        if let Some(mem) = self.memory {
            let mut s = Vec::new();
            push_leb_u32(&mut s, 1);
            match mem.max_pages {
                None => {
                    s.push(0x00);
                    push_leb_u32(&mut s, mem.min_pages);
                }
                Some(max) => {
                    s.push(0x01);
                    push_leb_u32(&mut s, mem.min_pages);
                    push_leb_u32(&mut s, max);
                }
            }
            write_wasm_sec(&mut wasm, 5, &s);
        }

        // Section 6: Globals
        if !self.globals.is_empty() {
            let mut s = Vec::new();
            push_leb_u32(&mut s, self.globals.len() as u32);
            for &(vt, mutable, bits) in &self.globals {
                s.push(vt.to_byte());
                s.push(if mutable { 1 } else { 0 });
                match vt {
                    ValType::I32 => {
                        s.push(0x41);
                        push_leb_i32(&mut s, bits as i32);
                    }
                    ValType::I64 => {
                        s.push(0x42);
                        push_leb_i64(&mut s, bits as i64);
                    }
                    ValType::F32 => {
                        s.push(0x43);
                        s.extend_from_slice(&(bits as u32).to_le_bytes());
                    }
                    ValType::F64 => {
                        s.push(0x44);
                        s.extend_from_slice(&bits.to_le_bytes());
                    }
                }
                s.push(0x0b);
            }
            write_wasm_sec(&mut wasm, 6, &s);
        }

        // Section 7: Exports (include `"memory"` when memory is present)
        let mut all_exports = self.exports.clone();
        if self.memory.is_some() && !all_exports.iter().any(|(_, k, _)| *k == ExportKind::Memory) {
            all_exports.push(("memory".to_string(), ExportKind::Memory, 0));
        }
        if !all_exports.is_empty() {
            let mut s = Vec::new();
            push_leb_u32(&mut s, all_exports.len() as u32);
            for (name, kind, idx) in &all_exports {
                write_wasm_name(&mut s, name);
                s.push(match kind {
                    ExportKind::Func => 0x00,
                    ExportKind::Table => 0x01,
                    ExportKind::Memory => 0x02,
                    ExportKind::Global => 0x03,
                });
                push_leb_u32(&mut s, *idx);
            }
            write_wasm_sec(&mut wasm, 7, &s);
        }

        // Section 9: Elements
        if !self.elems.is_empty() {
            let mut s = Vec::new();
            push_leb_u32(&mut s, self.elems.len() as u32);
            for (off, fidxs) in &self.elems {
                push_leb_u32(&mut s, 0);
                s.push(0x41);
                push_leb_i32(&mut s, *off as i32);
                s.push(0x0b);
                push_leb_u32(&mut s, fidxs.len() as u32);
                for &fi in fidxs {
                    push_leb_u32(&mut s, fi);
                }
            }
            write_wasm_sec(&mut wasm, 9, &s);
        }

        // Section 10: Code
        if !self.funcs.is_empty() {
            let mut s = Vec::new();
            push_leb_u32(&mut s, self.funcs.len() as u32);
            for (_, locals, body) in &self.funcs {
                let mut fb = Vec::new();
                push_leb_u32(&mut fb, locals.len() as u32);
                for &lt in locals {
                    push_leb_u32(&mut fb, 1);
                    fb.push(lt.to_byte());
                }
                fb.extend_from_slice(body);
                push_leb_u32(&mut s, fb.len() as u32);
                s.extend_from_slice(&fb);
            }
            write_wasm_sec(&mut wasm, 10, &s);
        }

        // Section 11: Data
        if !self.data.is_empty() {
            let mut s = Vec::new();
            push_leb_u32(&mut s, self.data.len() as u32);
            for (off, bytes) in &self.data {
                push_leb_u32(&mut s, 0);
                s.push(0x41);
                push_leb_i32(&mut s, *off as i32);
                s.push(0x0b);
                push_leb_u32(&mut s, bytes.len() as u32);
                s.extend_from_slice(bytes);
            }
            write_wasm_sec(&mut wasm, 11, &s);
        }

        let base_code_id = self
            .code_id_override
            .clone()
            .unwrap_or_else(|| compute_mapp_code_id(&wasm));

        // Custom section 0: `"mind.component"`
        if let Some(profile) = self.profile {
            let payload =
                encode_component_custom_section_payload(profile, &base_code_id, &self.required_needs);
            let mut custom = Vec::new();
            write_wasm_name(&mut custom, COMPONENT_CUSTOM_SECTION);
            custom.extend_from_slice(&payload);
            write_wasm_sec(&mut wasm, 0, &custom);
        }

        (wasm, base_code_id)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn pack_single_mapp(
        &self,
        app_id: &str,
        title: &str,
        entry_export: &str,
        state_schema: Option<MappStateSchema>,
        max_memory_pages: u32,
        fuel_limit: u64,
        needs: Vec<MappNeed>,
        assets: Vec<MappAsset>,
        sign_seed: Option<&[u8; 32]>,
    ) -> Result<Vec<u8>, MappError> {
        let (wasm_bytes, code_id) = self.finish();
        let manifest = MappManifest {
            app_id: app_id.to_string(),
            title: title.to_string(),
            version: "1.0.0".to_string(),
            entry_component: "main".to_string(),
            entry_export: entry_export.to_string(),
            module_code_id: code_id,
            state_schema,
            max_memory_pages,
            fuel_limit,
            required_needs: needs,
        };
        let comp = MappComponent {
            name: "main".to_string(),
            wasm_bytes,
        };
        MappPackage::pack(&manifest, &[comp], &assets, "mindvm-builder/1.0", sign_seed)
    }
}

fn write_wasm_sec(out: &mut Vec<u8>, id: u8, payload: &[u8]) {
    out.push(id);
    push_leb_u32(out, payload.len() as u32);
    out.extend_from_slice(payload);
}

fn write_wasm_name(out: &mut Vec<u8>, name: &str) {
    push_leb_u32(out, name.len() as u32);
    out.extend_from_slice(name.as_bytes());
}
