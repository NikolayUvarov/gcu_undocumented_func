// Lowers typed HIR into deterministic stack-slot IR and deduplicated .rodata literals (650-DEV-0022).

use alloc::collections::BTreeMap;
use alloc::vec::Vec;
use super::ast::{BinOp, UnOp};
use super::ir::*;
use super::sema::*;

struct RodataBuilder {
    bytes: Vec<u8>,
    intern: BTreeMap<Vec<u8>, (u32, u32)>,
}

impl RodataBuilder {
    fn new() -> Self {
        Self { bytes: Vec::new(), intern: BTreeMap::new() }
    }

    fn add(&mut self, data: &[u8]) -> (u32, u32) {
        if let Some(&existing) = self.intern.get(data) {
            return existing;
        }
        while self.bytes.len() % 8 != 0 {
            self.bytes.push(0);
        }
        let off = self.bytes.len() as u32;
        let len = data.len() as u32;
        self.bytes.extend_from_slice(data);
        if data.is_empty() {
            self.bytes.push(0);
        }
        self.intern.insert(data.to_vec(), (off, len));
        (off, len)
    }
}

#[derive(Clone, Copy)]
enum ValRepr {
    // 64-bit word stored at `[fp - slot]`
    Word(u32),
    // Aggregate (fat slice, struct, or array) stored in memory starting at `fp - slot` of `size` bytes
    Aggregate { slot: u32, size: u32 },
}

pub fn lower_program(hir: &HirProgram) -> IrProgram {
    let mut ro = RodataBuilder::new();
    let panic_oob_ro = ro.add(b"MRC PANIC: INDEX OR SLICE OUT OF BOUNDS\n");
    let panic_div_ro = ro.add(b"MRC PANIC: DIVISION BY ZERO\n");
    let about_ro = hir.about_text.as_ref().map(|t| {
        let mut line = t.as_bytes().to_vec();
        if !line.ends_with(b"\n") {
            line.push(b'\n');
        }
        ro.add(&line)
    });

    // Determine ABI convention for every function:
    // - If return type is aggregate (slice/str/struct/array), word arg 0 is hidden `sret` pointer!
    // - Scalar/ref params take 1 word; fat slices take 2 words `(ptr, len)`; structs/arrays take 1 word (pointer to caller copy).
    let mut functions = Vec::with_capacity(hir.functions.len());
    for f in &hir.functions {
        functions.push(lower_fn(f, hir, &mut ro));
    }

    let main_ret = &hir.functions[hir.main_fn].ret;
    let main_returns_code = *main_ret != Ty::Unit;

    IrProgram {
        functions,
        main_fn: hir.main_fn,
        main_returns_code,
        check_abi_fn: hir.check_abi_fn,
        rodata: ro.bytes,
        panic_oob_ro,
        panic_div_ro,
        about_ro,
        request_flags: hir.request_flags,
        request_memory_mib: hir.request_memory_mib,
        about_text: hir.about_text.clone(),
    }
}

fn is_aggregate(ty: &Ty) -> bool {
    matches!(ty, Ty::Str | Ty::ByteSlice { .. } | Ty::Array { .. } | Ty::Struct(_))
}

fn ty_byte_size(ty: &Ty, structs: &[StructDef]) -> u32 {
    match ty {
        Ty::Unit => 0,
        Ty::Bool => 1,
        Ty::Int(i) => i.byte_size() as u32,
        Ty::Str | Ty::ByteSlice { .. } => 16,
        Ty::Ref { .. } => 8,
        Ty::Array { elem, len } => ty_byte_size(elem, structs) * (*len as u32),
        Ty::Struct(sid) => structs[*sid].size as u32,
    }
}

fn scalar_mem_width(ty: &Ty) -> MemWidth {
    match ty {
        Ty::Bool | Ty::Int(IntTy::U8) => MemWidth::U8,
        Ty::Int(IntTy::U16) => MemWidth::U16,
        Ty::Int(IntTy::U32) => MemWidth::U32,
        Ty::Int(IntTy::I32) => MemWidth::I32,
        _ => MemWidth::U64,
    }
}

struct FnLower<'a> {
    hir: &'a HirProgram,
    ro: &'a mut RodataBuilder,
    cur_top: u32,
    next_label: u32,
    max_call_args: usize,
    insts: Vec<IrInst>,
    local_slots: Vec<ValRepr>,
    sret_ptr_slot: Option<u32>,
    loop_stack: Vec<(u32, u32)>, // (continue_label, break_label)
}

fn lower_fn(f: &HirFunction, hir: &HirProgram, ro: &mut RodataBuilder) -> IrFunction {
    let mut fl = FnLower {
        hir,
        ro,
        cur_top: 0,
        next_label: 0,
        max_call_args: 0,
        insts: Vec::new(),
        local_slots: Vec::with_capacity(f.locals.len()),
        sret_ptr_slot: None,
        loop_stack: Vec::new(),
    };

    // Allocate slots for all locals.
    for lv in &f.locals {
        if is_aggregate(&lv.ty) {
            let sz = ty_byte_size(&lv.ty, &hir.structs);
            let slot = fl.alloc_bytes(sz.max(8));
            fl.local_slots.push(ValRepr::Aggregate { slot, size: sz });
        } else {
            let slot = fl.alloc_word();
            fl.local_slots.push(ValRepr::Word(slot));
        }
    }

    // Build incoming machine parameter word slots.
    let mut param_slots = Vec::new();
    let mut copy_ins = Vec::new();
    if is_aggregate(&f.ret) {
        let sret = fl.alloc_word();
        fl.sret_ptr_slot = Some(sret);
        param_slots.push(sret);
    }
    for &pid in &f.params {
        let pty = &f.locals[pid].ty;
        match pty {
            Ty::Str | Ty::ByteSlice { .. } => {
                let ValRepr::Aggregate { slot, .. } = fl.local_slots[pid] else { unreachable!() };
                let p_ptr = fl.alloc_word();
                let p_len = fl.alloc_word();
                param_slots.push(p_ptr);
                param_slots.push(p_len);
                let addr_slot = fl.alloc_word();
                copy_ins.push(IrInst::SlotAddr { dst: addr_slot, slot_off: slot });
                copy_ins.push(IrInst::Store { addr: addr_slot, val: p_ptr, width: MemWidth::U64 });
                let eight = fl.alloc_word();
                let len_addr = fl.alloc_word();
                copy_ins.push(IrInst::Const64 { dst: eight, val: 8 });
                copy_ins.push(IrInst::Binary { dst: len_addr, op: IrBinOp::Add, lhs: addr_slot, rhs: eight });
                copy_ins.push(IrInst::Store { addr: len_addr, val: p_len, width: MemWidth::U64 });
            }
            Ty::Array { .. } | Ty::Struct(_) => {
                let ValRepr::Aggregate { slot, size } = fl.local_slots[pid] else { unreachable!() };
                let incoming_ptr = fl.alloc_word();
                param_slots.push(incoming_ptr);
                let dst_addr = fl.alloc_word();
                copy_ins.push(IrInst::SlotAddr { dst: dst_addr, slot_off: slot });
                if size > 0 {
                    copy_ins.push(IrInst::MemCopy { dst_addr, src_addr: incoming_ptr, bytes: size });
                }
            }
            _ => {
                let ValRepr::Word(slot) = fl.local_slots[pid] else { unreachable!() };
                param_slots.push(slot);
            }
        }
    }
    fl.insts.extend(copy_ins);

    let body_val = fl.lower_expr(&f.body);
    fl.emit_return_val(Some((body_val, &f.ret)));

    IrFunction {
        id: f.id,
        name: f.qname.clone(),
        param_slots,
        locals_bytes: align_up_u32(fl.cur_top, 8),
        max_call_args: fl.max_call_args,
        insts: fl.insts,
    }
}

impl<'a> FnLower<'a> {
    fn alloc_bytes(&mut self, size: u32) -> u32 {
        let aligned = align_up_u32(size.max(8), 8);
        self.cur_top += aligned;
        self.cur_top
    }

    fn alloc_word(&mut self) -> u32 {
        self.alloc_bytes(8)
    }

    fn new_label(&mut self) -> u32 {
        let l = self.next_label;
        self.next_label += 1;
        l
    }

    fn const_word(&mut self, val: u64) -> u32 {
        let dst = self.alloc_word();
        self.insts.push(IrInst::Const64 { dst, val });
        dst
    }

    fn addr_of_slot(&mut self, slot_off: u32) -> u32 {
        let dst = self.alloc_word();
        self.insts.push(IrInst::SlotAddr { dst, slot_off });
        dst
    }

    fn add_offset(&mut self, base_addr: u32, off: u64) -> u32 {
        if off == 0 {
            return base_addr;
        }
        let c = self.const_word(off);
        let dst = self.alloc_word();
        self.insts.push(IrInst::Binary { dst, op: IrBinOp::Add, lhs: base_addr, rhs: c });
        dst
    }

    fn emit_return_val(&mut self, ret: Option<(ValRepr, &Ty)>) {
        match ret {
            None => self.insts.push(IrInst::Return { val: None }),
            Some((_, Ty::Unit)) => self.insts.push(IrInst::Return { val: None }),
            Some((ValRepr::Word(w), _)) => self.insts.push(IrInst::Return { val: Some(w) }),
            Some((ValRepr::Aggregate { slot, size }, _)) => {
                let sret = self.sret_ptr_slot.expect("sret slot for aggregate return");
                let src = self.addr_of_slot(slot);
                if size > 0 {
                    self.insts.push(IrInst::MemCopy { dst_addr: sret, src_addr: src, bytes: size });
                }
                self.insts.push(IrInst::Return { val: Some(sret) });
            }
        }
    }

    fn store_val_to_addr(&mut self, dst_addr: u32, val: ValRepr, ty: &Ty) {
        match val {
            ValRepr::Word(w) => {
                if *ty != Ty::Unit {
                    let width = scalar_mem_width(ty);
                    self.insts.push(IrInst::Store { addr: dst_addr, val: w, width });
                }
            }
            ValRepr::Aggregate { slot, size } => {
                if size > 0 {
                    let src = self.addr_of_slot(slot);
                    self.insts.push(IrInst::MemCopy { dst_addr, src_addr: src, bytes: size });
                }
            }
        }
    }

    fn load_val_from_addr(&mut self, src_addr: u32, ty: &Ty) -> ValRepr {
        if *ty == Ty::Unit {
            return ValRepr::Word(self.const_word(0));
        }
        if is_aggregate(ty) {
            let sz = ty_byte_size(ty, &self.hir.structs);
            let slot = self.alloc_bytes(sz.max(8));
            let dst_addr = self.addr_of_slot(slot);
            if sz > 0 {
                self.insts.push(IrInst::MemCopy { dst_addr, src_addr, bytes: sz });
            }
            ValRepr::Aggregate { slot, size: sz }
        } else {
            let dst = self.alloc_word();
            self.insts.push(IrInst::Load { dst, addr: src_addr, width: scalar_mem_width(ty) });
            ValRepr::Word(dst)
        }
    }

    fn assign_to_local(&mut self, local: LocalId, val: ValRepr, ty: &Ty) {
        match (self.local_slots[local], val) {
            (ValRepr::Word(dst), ValRepr::Word(src)) => {
                if *ty != Ty::Unit {
                    self.insts.push(IrInst::CopyWord { dst, src });
                }
            }
            (ValRepr::Aggregate { slot: dst_slot, size }, ValRepr::Aggregate { slot: src_slot, .. }) => {
                if size > 0 && dst_slot != src_slot {
                    let dst_addr = self.addr_of_slot(dst_slot);
                    let src_addr = self.addr_of_slot(src_slot);
                    self.insts.push(IrInst::MemCopy { dst_addr, src_addr, bytes: size });
                }
            }
            _ => unreachable!(),
        }
    }

    fn slice_ptr_len(&mut self, repr: ValRepr) -> (u32, u32) {
        let ValRepr::Aggregate { slot, .. } = repr else { unreachable!() };
        let base = self.addr_of_slot(slot);
        let ptr = self.alloc_word();
        self.insts.push(IrInst::Load { dst: ptr, addr: base, width: MemWidth::U64 });
        let len_addr = self.add_offset(base, 8);
        let len = self.alloc_word();
        self.insts.push(IrInst::Load { dst: len, addr: len_addr, width: MemWidth::U64 });
        (ptr, len)
    }

    fn make_slice(&mut self, ptr: u32, len: u32) -> ValRepr {
        let slot = self.alloc_bytes(16);
        let base = self.addr_of_slot(slot);
        self.insts.push(IrInst::Store { addr: base, val: ptr, width: MemWidth::U64 });
        let len_addr = self.add_offset(base, 8);
        self.insts.push(IrInst::Store { addr: len_addr, val: len, width: MemWidth::U64 });
        ValRepr::Aggregate { slot, size: 16 }
    }

    fn lower_place_addr(&mut self, place: &HirPlace) -> u32 {
        match place {
            HirPlace::Local(lid, _) => match self.local_slots[*lid] {
                ValRepr::Word(slot) | ValRepr::Aggregate { slot, .. } => self.addr_of_slot(slot),
            },
            HirPlace::Deref(ptr_expr, _) => {
                let ValRepr::Word(ptr) = self.lower_expr(ptr_expr) else { unreachable!() };
                ptr
            }
            HirPlace::Field { base, offset, .. } => {
                let base_addr = self.lower_place_addr(base);
                self.add_offset(base_addr, *offset as u64)
            }
            HirPlace::Index { base, index, elem_ty, fixed_len } => {
                let base_addr = self.lower_place_addr(base);
                let ValRepr::Word(idx) = self.lower_expr(index) else { unreachable!() };
                let idx = self.normalize_index(idx, &index.ty);
                if let Some(len) = fixed_len {
                    let len_w = self.const_word(*len as u64);
                    self.insts.push(IrInst::BoundsCheck { index: idx, len: len_w });
                }
                let esz = ty_byte_size(elem_ty, &self.hir.structs) as u64;
                let off = if esz == 1 {
                    idx
                } else {
                    let sz_w = self.const_word(esz);
                    let prod = self.alloc_word();
                    self.insts.push(IrInst::Binary { dst: prod, op: IrBinOp::Mul, lhs: idx, rhs: sz_w });
                    prod
                };
                let addr = self.alloc_word();
                self.insts.push(IrInst::Binary { dst: addr, op: IrBinOp::Add, lhs: base_addr, rhs: off });
                addr
            }
            HirPlace::SliceIndex { slice, index } => {
                let srepr = self.lower_expr(slice);
                let (ptr, len) = self.slice_ptr_len(srepr);
                let ValRepr::Word(idx) = self.lower_expr(index) else { unreachable!() };
                let idx = self.normalize_index(idx, &index.ty);
                self.insts.push(IrInst::BoundsCheck { index: idx, len });
                let addr = self.alloc_word();
                self.insts.push(IrInst::Binary { dst: addr, op: IrBinOp::Add, lhs: ptr, rhs: idx });
                addr
            }
        }
    }

    fn normalize_index(&mut self, word: u32, ty: &Ty) -> u32 {
        match ty {
            Ty::Int(ity) => self.mask_or_extend(word, *ity),
            _ => word,
        }
    }

    fn mask_or_extend(&mut self, src: u32, ity: IntTy) -> u32 {
        let op = match ity {
            IntTy::U8 => Some(IrUnOp::MaskU8),
            IntTy::U16 => Some(IrUnOp::MaskU16),
            IntTy::U32 => Some(IrUnOp::MaskU32),
            IntTy::I32 => Some(IrUnOp::SextI32),
            IntTy::U64 | IntTy::Usize | IntTy::I64 | IntTy::Isize => None,
        };
        if let Some(op) = op {
            let dst = self.alloc_word();
            self.insts.push(IrInst::Unary { dst, op, src });
            dst
        } else {
            src
        }
    }

    fn lower_stmt(&mut self, stmt: &HirStmt) {
        match stmt {
            HirStmt::Let { local, init } => {
                let val = self.lower_expr(init);
                self.assign_to_local(*local, val, &init.ty);
            }
            HirStmt::Assign { place, value } => {
                if let HirPlace::Local(lid, _) = place {
                    let v = self.lower_expr(value);
                    self.assign_to_local(*lid, v, &value.ty);
                } else {
                    let addr = self.lower_place_addr(place);
                    let v = self.lower_expr(value);
                    self.store_val_to_addr(addr, v, &value.ty);
                }
            }
            HirStmt::CompoundAssign { place, op, value } => {
                let pty = place.ty().clone();
                let Ty::Int(ity) = pty else { unreachable!() };
                if let HirPlace::Local(lid, _) = place {
                    let ValRepr::Word(cur) = self.local_slots[*lid] else { unreachable!() };
                    let ValRepr::Word(rhs) = self.lower_expr(value) else { unreachable!() };
                    let res = self.lower_int_binop(*op, cur, rhs, ity);
                    self.insts.push(IrInst::CopyWord { dst: cur, src: res });
                } else {
                    let addr = self.lower_place_addr(place);
                    let ValRepr::Word(cur) = self.load_val_from_addr(addr, &pty) else { unreachable!() };
                    let ValRepr::Word(rhs) = self.lower_expr(value) else { unreachable!() };
                    let res = self.lower_int_binop(*op, cur, rhs, ity);
                    self.store_val_to_addr(addr, ValRepr::Word(res), &pty);
                }
            }
            HirStmt::Return(val) => {
                let lowered = val.as_ref().map(|e| (self.lower_expr(e), &e.ty));
                self.emit_return_val(lowered);
            }
            HirStmt::Break => {
                let (_, brk) = *self.loop_stack.last().expect("loop break target");
                self.insts.push(IrInst::Jump(brk));
            }
            HirStmt::Continue => {
                let (cont, _) = *self.loop_stack.last().expect("loop continue target");
                self.insts.push(IrInst::Jump(cont));
            }
            HirStmt::While { cond, body } => {
                let l_head = self.new_label();
                let l_end = self.new_label();
                self.insts.push(IrInst::Label(l_head));
                let ValRepr::Word(c) = self.lower_expr(cond) else { unreachable!() };
                self.insts.push(IrInst::BranchZero { cond: c, target: l_end });
                self.loop_stack.push((l_head, l_end));
                for s in body {
                    self.lower_stmt(s);
                }
                self.loop_stack.pop();
                self.insts.push(IrInst::Jump(l_head));
                self.insts.push(IrInst::Label(l_end));
            }
            HirStmt::Loop { body } => {
                let l_head = self.new_label();
                let l_end = self.new_label();
                self.insts.push(IrInst::Label(l_head));
                self.loop_stack.push((l_head, l_end));
                for s in body {
                    self.lower_stmt(s);
                }
                self.loop_stack.pop();
                self.insts.push(IrInst::Jump(l_head));
                self.insts.push(IrInst::Label(l_end));
            }
            HirStmt::If { cond, then_body, else_body } => {
                let ValRepr::Word(c) = self.lower_expr(cond) else { unreachable!() };
                if else_body.is_empty() {
                    let l_end = self.new_label();
                    self.insts.push(IrInst::BranchZero { cond: c, target: l_end });
                    for s in then_body {
                        self.lower_stmt(s);
                    }
                    self.insts.push(IrInst::Label(l_end));
                } else {
                    let l_else = self.new_label();
                    let l_end = self.new_label();
                    self.insts.push(IrInst::BranchZero { cond: c, target: l_else });
                    for s in then_body {
                        self.lower_stmt(s);
                    }
                    self.insts.push(IrInst::Jump(l_end));
                    self.insts.push(IrInst::Label(l_else));
                    for s in else_body {
                        self.lower_stmt(s);
                    }
                    self.insts.push(IrInst::Label(l_end));
                }
            }
            HirStmt::Expr(e) => {
                let _ = self.lower_expr(e);
            }
        }
    }

    fn lower_expr(&mut self, expr: &HirExpr) -> ValRepr {
        match &expr.kind {
            HirExprKind::Unit => ValRepr::Word(self.const_word(0)),
            HirExprKind::Int(v) => {
                let w = self.const_word(*v);
                if let Ty::Int(ity) = expr.ty {
                    ValRepr::Word(self.mask_or_extend(w, ity))
                } else {
                    ValRepr::Word(w)
                }
            }
            HirExprKind::Bool(b) => ValRepr::Word(self.const_word(*b as u64)),
            HirExprKind::StrLit(s) => {
                let (off, len) = self.ro.add(s.as_bytes());
                let ptr = self.alloc_word();
                self.insts.push(IrInst::RodataAddr { dst: ptr, ro_offset: off });
                let len_w = self.const_word(len as u64);
                self.make_slice(ptr, len_w)
            }
            HirExprKind::BytesLit(b) => {
                let (off, len) = self.ro.add(b);
                let ptr = self.alloc_word();
                self.insts.push(IrInst::RodataAddr { dst: ptr, ro_offset: off });
                let len_w = self.const_word(len as u64);
                self.make_slice(ptr, len_w)
            }
            HirExprKind::Local(lid) => match self.local_slots[*lid] {
                ValRepr::Word(w) => {
                    let copy = self.alloc_word();
                    self.insts.push(IrInst::CopyWord { dst: copy, src: w });
                    ValRepr::Word(copy)
                }
                ag @ ValRepr::Aggregate { .. } => ag,
            },
            HirExprKind::BorrowLocal { local, .. } => {
                let slot = match self.local_slots[*local] {
                    ValRepr::Word(s) | ValRepr::Aggregate { slot: s, .. } => s,
                };
                ValRepr::Word(self.addr_of_slot(slot))
            }
            HirExprKind::BorrowPlace { place, .. } => ValRepr::Word(self.lower_place_addr(place)),
            HirExprKind::ArrayToSlice { expr: arr_ref, array_len, .. } => {
                let ValRepr::Word(ptr) = self.lower_expr(arr_ref) else { unreachable!() };
                let len_w = self.const_word(*array_len as u64);
                self.make_slice(ptr, len_w)
            }
            HirExprKind::SliceSubrange { base, base_is_array, start, end, .. } => {
                let (base_ptr, base_len) = if let Some(arr_len) = base_is_array {
                    let ValRepr::Word(p) = self.lower_expr(base) else { unreachable!() };
                    (p, self.const_word(*arr_len as u64))
                } else {
                    let brepr = self.lower_expr(base);
                    self.slice_ptr_len(brepr)
                };
                let ValRepr::Word(s_raw) = self.lower_expr(start) else { unreachable!() };
                let ValRepr::Word(e_raw) = self.lower_expr(end) else { unreachable!() };
                let s = self.normalize_index(s_raw, &start.ty);
                let e = self.normalize_index(e_raw, &end.ty);
                self.insts.push(IrInst::SliceRangeCheck { start: s, end: e, len: base_len });
                let new_ptr = self.alloc_word();
                self.insts.push(IrInst::Binary { dst: new_ptr, op: IrBinOp::Add, lhs: base_ptr, rhs: s });
                let new_len = self.alloc_word();
                self.insts.push(IrInst::Binary { dst: new_len, op: IrBinOp::Sub, lhs: e, rhs: s });
                self.make_slice(new_ptr, new_len)
            }
            HirExprKind::Deref(inner) => {
                let ValRepr::Word(ptr) = self.lower_expr(inner) else { unreachable!() };
                self.load_val_from_addr(ptr, &expr.ty)
            }
            HirExprKind::Field { base, offset } => {
                let addr = match &base.kind {
                    HirExprKind::Deref(ptr_expr) => {
                        let ValRepr::Word(ptr) = self.lower_expr(ptr_expr) else { unreachable!() };
                        self.add_offset(ptr, *offset as u64)
                    }
                    _ => {
                        let ValRepr::Aggregate { slot, .. } = self.lower_expr(base) else { unreachable!() };
                        let baddr = self.addr_of_slot(slot);
                        self.add_offset(baddr, *offset as u64)
                    }
                };
                self.load_val_from_addr(addr, &expr.ty)
            }
            HirExprKind::Index { base, index, elem_size, fixed_len } => {
                let (base_ptr, bound_len) = if let Some(flen) = fixed_len {
                    let bptr = match &base.kind {
                        HirExprKind::Deref(ptr_expr) => {
                            let ValRepr::Word(p) = self.lower_expr(ptr_expr) else { unreachable!() };
                            p
                        }
                        _ => {
                            let ValRepr::Aggregate { slot, .. } = self.lower_expr(base) else { unreachable!() };
                            self.addr_of_slot(slot)
                        }
                    };
                    (bptr, self.const_word(*flen as u64))
                } else {
                    let brepr = self.lower_expr(base);
                    self.slice_ptr_len(brepr)
                };
                let ValRepr::Word(idx_raw) = self.lower_expr(index) else { unreachable!() };
                let idx = self.normalize_index(idx_raw, &index.ty);
                self.insts.push(IrInst::BoundsCheck { index: idx, len: bound_len });
                let off = if *elem_size == 1 {
                    idx
                } else {
                    let sz_w = self.const_word(*elem_size as u64);
                    let prod = self.alloc_word();
                    self.insts.push(IrInst::Binary { dst: prod, op: IrBinOp::Mul, lhs: idx, rhs: sz_w });
                    prod
                };
                let addr = self.alloc_word();
                self.insts.push(IrInst::Binary { dst: addr, op: IrBinOp::Add, lhs: base_ptr, rhs: off });
                self.load_val_from_addr(addr, &expr.ty)
            }
            HirExprKind::ArrayRepeat { value, count } => {
                let total_sz = ty_byte_size(&expr.ty, &self.hir.structs);
                let slot = self.alloc_bytes(total_sz.max(8));
                let base = self.addr_of_slot(slot);
                let elem_sz = ty_byte_size(&value.ty, &self.hir.structs);
                // Fast-path zero initializer `[0; N]` -> MemZero!
                if matches!(value.kind, HirExprKind::Int(0) | HirExprKind::Bool(false)) {
                    let v = self.lower_expr(value);
                    let _ = v;
                    if total_sz > 0 {
                        self.insts.push(IrInst::MemZero { dst_addr: base, bytes: total_sz });
                    }
                    return ValRepr::Aggregate { slot, size: total_sz };
                }
                let v = self.lower_expr(value);
                if *count > 0 && elem_sz > 0 {
                    let idx_slot = self.const_word(0);
                    let limit_slot = self.const_word(*count as u64);
                    let esz_slot = self.const_word(elem_sz as u64);
                    let one = self.const_word(1);
                    let l_head = self.new_label();
                    let l_done = self.new_label();
                    self.insts.push(IrInst::Label(l_head));
                    let cond = self.alloc_word();
                    self.insts.push(IrInst::Binary { dst: cond, op: IrBinOp::ULt, lhs: idx_slot, rhs: limit_slot });
                    self.insts.push(IrInst::BranchZero { cond, target: l_done });
                    let off = self.alloc_word();
                    self.insts.push(IrInst::Binary { dst: off, op: IrBinOp::Mul, lhs: idx_slot, rhs: esz_slot });
                    let dst = self.alloc_word();
                    self.insts.push(IrInst::Binary { dst, op: IrBinOp::Add, lhs: base, rhs: off });
                    self.store_val_to_addr(dst, v, &value.ty);
                    self.insts.push(IrInst::Binary { dst: idx_slot, op: IrBinOp::Add, lhs: idx_slot, rhs: one });
                    self.insts.push(IrInst::Jump(l_head));
                    self.insts.push(IrInst::Label(l_done));
                }
                ValRepr::Aggregate { slot, size: total_sz }
            }
            HirExprKind::ArrayList(items) => {
                let total_sz = ty_byte_size(&expr.ty, &self.hir.structs);
                let slot = self.alloc_bytes(total_sz.max(8));
                let base = self.addr_of_slot(slot);
                let elem_sz = ty_byte_size(&items[0].ty, &self.hir.structs) as u64;
                for (i, item) in items.iter().enumerate() {
                    let v = self.lower_expr(item);
                    let dst = self.add_offset(base, (i as u64) * elem_sz);
                    self.store_val_to_addr(dst, v, &item.ty);
                }
                ValRepr::Aggregate { slot, size: total_sz }
            }
            HirExprKind::StructLit { struct_id, fields } => {
                let total_sz = self.hir.structs[*struct_id].size as u32;
                let slot = self.alloc_bytes(total_sz.max(8));
                let base = self.addr_of_slot(slot);
                self.insts.push(IrInst::MemZero { dst_addr: base, bytes: total_sz });
                for (off, fexpr) in fields {
                    let v = self.lower_expr(fexpr);
                    let dst = self.add_offset(base, *off as u64);
                    self.store_val_to_addr(dst, v, &fexpr.ty);
                }
                ValRepr::Aggregate { slot, size: total_sz }
            }
            HirExprKind::Unary { op, expr: inner } => {
                let ValRepr::Word(src) = self.lower_expr(inner) else { unreachable!() };
                let dst = self.alloc_word();
                match (op, &expr.ty) {
                    (UnOp::Neg, Ty::Int(ity)) => {
                        self.insts.push(IrInst::Unary { dst, op: IrUnOp::Neg64, src });
                        ValRepr::Word(self.mask_or_extend(dst, *ity))
                    }
                    (UnOp::Not, Ty::Bool) => {
                        self.insts.push(IrInst::Unary { dst, op: IrUnOp::BoolNot, src });
                        ValRepr::Word(dst)
                    }
                    (UnOp::Not, Ty::Int(ity)) => {
                        self.insts.push(IrInst::Unary { dst, op: IrUnOp::BitNot64, src });
                        ValRepr::Word(self.mask_or_extend(dst, *ity))
                    }
                    _ => unreachable!(),
                }
            }
            HirExprKind::Cast { expr: inner, from: _, to } => {
                let ValRepr::Word(src) = self.lower_expr(inner) else { unreachable!() };
                match to {
                    Ty::Int(ity) => ValRepr::Word(self.mask_or_extend(src, *ity)),
                    _ => ValRepr::Word(src),
                }
            }
            HirExprKind::Binary { op, lhs, rhs } => self.lower_binary(*op, lhs, rhs, &expr.ty),
            HirExprKind::Method { receiver, method } => {
                let repr = self.lower_expr(receiver);
                match method {
                    BuiltinMethod::SliceLen => {
                        let (_, len) = self.slice_ptr_len(repr);
                        ValRepr::Word(len)
                    }
                    BuiltinMethod::SliceIsEmpty => {
                        let (_, len) = self.slice_ptr_len(repr);
                        let zero = self.const_word(0);
                        let dst = self.alloc_word();
                        self.insts.push(IrInst::Binary { dst, op: IrBinOp::Eq, lhs: len, rhs: zero });
                        ValRepr::Word(dst)
                    }
                    BuiltinMethod::SliceAsPtr => {
                        let (ptr, _) = self.slice_ptr_len(repr);
                        ValRepr::Word(ptr)
                    }
                    BuiltinMethod::StrAsBytes => repr,
                    BuiltinMethod::ArrayLen => unreachable!(),
                }
            }
            HirExprKind::Call { fn_id, args } => {
                let mut word_args = Vec::new();
                let mut ret_agg = None;
                if is_aggregate(&expr.ty) {
                    let sz = ty_byte_size(&expr.ty, &self.hir.structs);
                    let slot = self.alloc_bytes(sz.max(8));
                    let sret_ptr = self.addr_of_slot(slot);
                    word_args.push(sret_ptr);
                    ret_agg = Some((slot, sz));
                }
                for a in args {
                    let v = self.lower_expr(a);
                    match &a.ty {
                        Ty::Str | Ty::ByteSlice { .. } => {
                            let (p, l) = self.slice_ptr_len(v);
                            word_args.push(p);
                            word_args.push(l);
                        }
                        Ty::Array { .. } | Ty::Struct(_) => {
                            let ValRepr::Aggregate { slot, size } = v else { unreachable!() };
                            // Pass pointer to a dedicated copy so callee mutations do not alias caller locals.
                            let copy_slot = self.alloc_bytes(size.max(8));
                            let dst_addr = self.addr_of_slot(copy_slot);
                            if size > 0 {
                                let src_addr = self.addr_of_slot(slot);
                                self.insts.push(IrInst::MemCopy { dst_addr, src_addr, bytes: size });
                            }
                            word_args.push(dst_addr);
                        }
                        _ => {
                            let ValRepr::Word(w) = v else { unreachable!() };
                            word_args.push(w);
                        }
                    }
                }
                self.max_call_args = self.max_call_args.max(word_args.len());
                if let Some((slot, size)) = ret_agg {
                    self.insts.push(IrInst::Call { dst: None, fn_id: *fn_id, args: word_args });
                    ValRepr::Aggregate { slot, size }
                } else if expr.ty == Ty::Unit {
                    self.insts.push(IrInst::Call { dst: None, fn_id: *fn_id, args: word_args });
                    ValRepr::Word(self.const_word(0))
                } else {
                    let dst = self.alloc_word();
                    self.insts.push(IrInst::Call { dst: Some(dst), fn_id: *fn_id, args: word_args });
                    ValRepr::Word(dst)
                }
            }
            HirExprKind::IntrinsicCall { intrinsic, args } => self.lower_intrinsic(*intrinsic, args, &expr.ty),
            HirExprKind::If { cond, then_expr, else_expr } => {
                let ValRepr::Word(c) = self.lower_expr(cond) else { unreachable!() };
                if let Some(el) = else_expr {
                    let l_else = self.new_label();
                    let l_end = self.new_label();
                    if is_aggregate(&expr.ty) {
                        let sz = ty_byte_size(&expr.ty, &self.hir.structs);
                        let res_slot = self.alloc_bytes(sz.max(8));
                        let res_addr = self.addr_of_slot(res_slot);
                        self.insts.push(IrInst::BranchZero { cond: c, target: l_else });
                        let tv = self.lower_expr(then_expr);
                        self.store_val_to_addr(res_addr, tv, &expr.ty);
                        self.insts.push(IrInst::Jump(l_end));
                        self.insts.push(IrInst::Label(l_else));
                        let ev = self.lower_expr(el);
                        let res_addr2 = self.addr_of_slot(res_slot);
                        self.store_val_to_addr(res_addr2, ev, &expr.ty);
                        self.insts.push(IrInst::Label(l_end));
                        ValRepr::Aggregate { slot: res_slot, size: sz }
                    } else {
                        let res = self.alloc_word();
                        self.insts.push(IrInst::BranchZero { cond: c, target: l_else });
                        let ValRepr::Word(tv) = self.lower_expr(then_expr) else { unreachable!() };
                        self.insts.push(IrInst::CopyWord { dst: res, src: tv });
                        self.insts.push(IrInst::Jump(l_end));
                        self.insts.push(IrInst::Label(l_else));
                        let ValRepr::Word(ev) = self.lower_expr(el) else { unreachable!() };
                        self.insts.push(IrInst::CopyWord { dst: res, src: ev });
                        self.insts.push(IrInst::Label(l_end));
                        ValRepr::Word(res)
                    }
                } else {
                    let l_end = self.new_label();
                    self.insts.push(IrInst::BranchZero { cond: c, target: l_end });
                    let _ = self.lower_expr(then_expr);
                    self.insts.push(IrInst::Label(l_end));
                    ValRepr::Word(self.const_word(0))
                }
            }
            HirExprKind::Block { stmts, tail } => {
                for s in stmts {
                    self.lower_stmt(s);
                }
                if let Some(t) = tail {
                    self.lower_expr(t)
                } else {
                    ValRepr::Word(self.const_word(0))
                }
            }
        }
    }

    fn lower_binary(&mut self, op: BinOp, lhs: &HirExpr, rhs: &HirExpr, res_ty: &Ty) -> ValRepr {
        // Short-circuit `&&` and `||`.
        if op == BinOp::And {
            let res = self.const_word(0);
            let l_end = self.new_label();
            let ValRepr::Word(l) = self.lower_expr(lhs) else { unreachable!() };
            self.insts.push(IrInst::BranchZero { cond: l, target: l_end });
            let ValRepr::Word(r) = self.lower_expr(rhs) else { unreachable!() };
            self.insts.push(IrInst::CopyWord { dst: res, src: r });
            self.insts.push(IrInst::Label(l_end));
            return ValRepr::Word(res);
        }
        if op == BinOp::Or {
            let res = self.const_word(1);
            let l_end = self.new_label();
            let ValRepr::Word(l) = self.lower_expr(lhs) else { unreachable!() };
            self.insts.push(IrInst::BranchNonZero { cond: l, target: l_end });
            let ValRepr::Word(r) = self.lower_expr(rhs) else { unreachable!() };
            self.insts.push(IrInst::CopyWord { dst: res, src: r });
            self.insts.push(IrInst::Label(l_end));
            return ValRepr::Word(res);
        }

        // Byte-slice / string content equality `==` / `!=`.
        if matches!(lhs.ty, Ty::ByteSlice { .. } | Ty::Str) {
            let lrepr = self.lower_expr(lhs);
            let rrepr = self.lower_expr(rhs);
            let (lp, ll) = self.slice_ptr_len(lrepr);
            let (rp, rl) = self.slice_ptr_len(rrepr);
            let eq = self.lower_slice_eq(lp, ll, rp, rl);
            if op == BinOp::Ne {
                let inv = self.alloc_word();
                self.insts.push(IrInst::Unary { dst: inv, op: IrUnOp::BoolNot, src: eq });
                return ValRepr::Word(inv);
            }
            return ValRepr::Word(eq);
        }

        let ValRepr::Word(lw) = self.lower_expr(lhs) else { unreachable!() };
        let ValRepr::Word(rw) = self.lower_expr(rhs) else { unreachable!() };

        if lhs.ty == Ty::Bool {
            let dst = self.alloc_word();
            let irop = if op == BinOp::Eq { IrBinOp::Eq } else { IrBinOp::Ne };
            self.insts.push(IrInst::Binary { dst, op: irop, lhs: lw, rhs: rw });
            return ValRepr::Word(dst);
        }

        let Ty::Int(ity) = lhs.ty else { unreachable!() };
        if *res_ty == Ty::Bool {
            let irop = match (op, ity.is_signed()) {
                (BinOp::Eq, _) => IrBinOp::Eq,
                (BinOp::Ne, _) => IrBinOp::Ne,
                (BinOp::Lt, false) => IrBinOp::ULt,
                (BinOp::Le, false) => IrBinOp::ULe,
                (BinOp::Gt, false) => IrBinOp::UGt,
                (BinOp::Ge, false) => IrBinOp::UGe,
                (BinOp::Lt, true) => IrBinOp::SLt,
                (BinOp::Le, true) => IrBinOp::SLe,
                (BinOp::Gt, true) => IrBinOp::SGt,
                (BinOp::Ge, true) => IrBinOp::SGe,
                _ => unreachable!(),
            };
            let dst = self.alloc_word();
            self.insts.push(IrInst::Binary { dst, op: irop, lhs: lw, rhs: rw });
            ValRepr::Word(dst)
        } else {
            ValRepr::Word(self.lower_int_binop(op, lw, rw, ity))
        }
    }

    fn lower_int_binop(&mut self, op: BinOp, lw: u32, rw: u32, ity: IntTy) -> u32 {
        let shift_mask = match ity.byte_size() {
            1 => 7u64,
            2 => 15u64,
            4 => 31u64,
            _ => 63u64,
        };
        let rhs = if matches!(op, BinOp::Shl | BinOp::Shr) {
            let m = self.const_word(shift_mask);
            let masked = self.alloc_word();
            self.insts.push(IrInst::Binary { dst: masked, op: IrBinOp::BitAnd, lhs: rw, rhs: m });
            masked
        } else {
            rw
        };
        let irop = match (op, ity.is_signed()) {
            (BinOp::Add, _) => IrBinOp::Add,
            (BinOp::Sub, _) => IrBinOp::Sub,
            (BinOp::Mul, _) => IrBinOp::Mul,
            (BinOp::Div, false) => IrBinOp::UDiv,
            (BinOp::Div, true) => IrBinOp::SDiv,
            (BinOp::Rem, false) => IrBinOp::URem,
            (BinOp::Rem, true) => IrBinOp::SRem,
            (BinOp::BitAnd, _) => IrBinOp::BitAnd,
            (BinOp::BitOr, _) => IrBinOp::BitOr,
            (BinOp::BitXor, _) => IrBinOp::BitXor,
            (BinOp::Shl, _) => IrBinOp::Shl,
            (BinOp::Shr, false) => IrBinOp::LShr,
            (BinOp::Shr, true) => IrBinOp::AShr,
            _ => unreachable!(),
        };
        let raw = self.alloc_word();
        self.insts.push(IrInst::Binary { dst: raw, op: irop, lhs: lw, rhs });
        self.mask_or_extend(raw, ity)
    }

    fn lower_slice_eq(&mut self, lp: u32, ll: u32, rp: u32, rl: u32) -> u32 {
        let res = self.const_word(0);
        let l_loop = self.new_label();
        let l_true = self.new_label();
        let l_done = self.new_label();
        let len_eq = self.alloc_word();
        self.insts.push(IrInst::Binary { dst: len_eq, op: IrBinOp::Eq, lhs: ll, rhs: rl });
        self.insts.push(IrInst::BranchZero { cond: len_eq, target: l_done });
        let idx = self.const_word(0);
        let one = self.const_word(1);
        self.insts.push(IrInst::Label(l_loop));
        let more = self.alloc_word();
        self.insts.push(IrInst::Binary { dst: more, op: IrBinOp::ULt, lhs: idx, rhs: ll });
        self.insts.push(IrInst::BranchZero { cond: more, target: l_true });
        let la = self.alloc_word();
        let ra = self.alloc_word();
        self.insts.push(IrInst::Binary { dst: la, op: IrBinOp::Add, lhs: lp, rhs: idx });
        self.insts.push(IrInst::Binary { dst: ra, op: IrBinOp::Add, lhs: rp, rhs: idx });
        let lb = self.alloc_word();
        let rb = self.alloc_word();
        self.insts.push(IrInst::Load { dst: lb, addr: la, width: MemWidth::U8 });
        self.insts.push(IrInst::Load { dst: rb, addr: ra, width: MemWidth::U8 });
        let beq = self.alloc_word();
        self.insts.push(IrInst::Binary { dst: beq, op: IrBinOp::Eq, lhs: lb, rhs: rb });
        self.insts.push(IrInst::BranchZero { cond: beq, target: l_done });
        self.insts.push(IrInst::Binary { dst: idx, op: IrBinOp::Add, lhs: idx, rhs: one });
        self.insts.push(IrInst::Jump(l_loop));
        self.insts.push(IrInst::Label(l_true));
        let one_val = self.const_word(1);
        self.insts.push(IrInst::CopyWord { dst: res, src: one_val });
        self.insts.push(IrInst::Label(l_done));
        res
    }

    fn lower_intrinsic(&mut self, intr: Intrinsic, args: &[HirExpr], ret_ty: &Ty) -> ValRepr {
        let mut wargs = Vec::with_capacity(args.len());
        for a in args {
            let ValRepr::Word(w) = self.lower_expr(a) else { unreachable!() };
            wargs.push(w);
        }
        match intr {
            Intrinsic::BootAbiVersion => {
                let dst = self.alloc_word();
                self.insts.push(IrInst::BootAbiVersion { dst });
                ValRepr::Word(dst)
            }
            Intrinsic::ArgsLen => {
                let dst = self.alloc_word();
                self.insts.push(IrInst::ArgsLen { dst });
                ValRepr::Word(dst)
            }
            Intrinsic::ArgsByte => {
                let dst = self.alloc_word();
                self.insts.push(IrInst::ArgsByte { dst, index: wargs[0] });
                ValRepr::Word(dst)
            }
            Intrinsic::Syscall => {
                let sz = ty_byte_size(ret_ty, &self.hir.structs);
                let slot = self.alloc_bytes(sz.max(56));
                let sret_addr = self.addr_of_slot(slot);
                self.insts.push(IrInst::Syscall {
                    sret_addr,
                    args: [wargs[0], wargs[1], wargs[2], wargs[3], wargs[4], wargs[5], wargs[6]],
                });
                ValRepr::Aggregate { slot, size: sz }
            }
            Intrinsic::MemReadU8 => {
                let dst = self.alloc_word();
                self.insts.push(IrInst::Load { dst, addr: wargs[0], width: MemWidth::U8 });
                ValRepr::Word(dst)
            }
            Intrinsic::MemWriteU8 => {
                self.insts.push(IrInst::Store { addr: wargs[0], val: wargs[1], width: MemWidth::U8 });
                ValRepr::Word(self.const_word(0))
            }
            Intrinsic::MemReadU16 => {
                let dst = self.alloc_word();
                self.insts.push(IrInst::Load { dst, addr: wargs[0], width: MemWidth::U16 });
                ValRepr::Word(dst)
            }
            Intrinsic::MemWriteU16 => {
                self.insts.push(IrInst::Store { addr: wargs[0], val: wargs[1], width: MemWidth::U16 });
                ValRepr::Word(self.const_word(0))
            }
            Intrinsic::MemReadU32 => {
                let dst = self.alloc_word();
                self.insts.push(IrInst::Load { dst, addr: wargs[0], width: MemWidth::U32 });
                ValRepr::Word(dst)
            }
            Intrinsic::MemWriteU32 => {
                self.insts.push(IrInst::Store { addr: wargs[0], val: wargs[1], width: MemWidth::U32 });
                ValRepr::Word(self.const_word(0))
            }
        }
    }
}

fn align_up_u32(v: u32, align: u32) -> u32 {
    (v + align - 1) & !(align - 1)
}
