//! A small macro assembler for the BytePusher VM.
//!
//! The VM only has one instruction (copy a byte, then jump), so everything else is built from
//! self-modifying code: indexed loads patch the address bytes of a later instruction, branches
//! patch the low byte of a jump into a page of trampolines, and calls patch a return slot.
//! Forward references are resolved by assembling twice (see `main.rs`).

use crate::layout::*;
use rustedbytes_bytepusher_rombuilder::rom_builder::{AUDIO_REGISTER_ADDR, RomBuilder};
use std::collections::HashMap;

/// A byte of an address: either a constant or read from a variable at run time.
#[derive(Clone, Copy, Debug)]
pub enum Ix {
    C(u8),
    V(usize),
}

/// Three byte tables (high, middle and low byte) used to jump to a run time selected address.
#[derive(Clone, Copy)]
pub struct Dispatch {
    pub hi: usize,
    pub mid: usize,
    pub lo: usize,
}

pub struct Asm {
    pub rm: RomBuilder,
    pub labels: HashMap<String, usize>,
    previous: HashMap<String, usize>,
    page_cache: HashMap<Vec<u8>, usize>,
    bank_cache: HashMap<String, usize>,
    next_page: usize,
    next_bank: usize,
    next_uid: usize,
    lists_cursor: usize,
}

impl Asm {
    pub fn new(previous: HashMap<String, usize>) -> Self {
        let mut rm = RomBuilder::new();
        rm.org(ID_TABLE);
        rm.install_id_table();
        rm.install_inc_table();
        rm.org(DEC_TABLE);
        for v in 0..=255u8 {
            rm.db(v.wrapping_sub(1));
        }
        Asm {
            rm,
            labels: HashMap::new(),
            previous,
            page_cache: HashMap::new(),
            bank_cache: HashMap::new(),
            next_page: PAGES_START,
            next_bank: BANKS_START,
            next_uid: 0,
            lists_cursor: LISTS_START,
        }
    }

    // ------------------------------------------------------------------
    // Addresses, labels and memory allocation
    // ------------------------------------------------------------------

    pub fn pc(&self) -> usize {
        self.rm.get_current_addr()
    }

    pub fn org(&mut self, addr: usize) {
        self.rm.org(addr);
    }

    pub fn label(&mut self, name: &str) {
        let pc = self.pc();
        self.labels.insert(name.to_string(), pc);
    }

    pub fn label_at(&mut self, name: &str, addr: usize) {
        self.labels.insert(name.to_string(), addr);
    }

    /// Address of a label as found by the previous assembly pass.
    pub fn addr(&self, name: &str) -> usize {
        self.previous.get(name).copied().unwrap_or(0)
    }

    pub fn uid(&mut self) -> usize {
        self.next_uid += 1;
        self.next_uid
    }

    pub fn alloc_page(&mut self) -> usize {
        let page = self.next_page;
        self.next_page += 256;
        assert!(self.next_page <= PAGES_END, "out of data pages");
        page
    }

    pub fn alloc_bank(&mut self) -> usize {
        let bank = self.next_bank;
        self.next_bank += 65536;
        assert!(self.next_bank <= BANKS_END, "out of data banks");
        bank
    }

    pub fn alloc_banks(&mut self, n: usize) -> usize {
        let first = self.alloc_bank();
        for _ in 1..n {
            self.alloc_bank();
        }
        first
    }

    /// A 256 byte table, shared between identical contents.
    pub fn page_from(&mut self, data: Vec<u8>) -> usize {
        assert_eq!(data.len(), 256);
        if let Some(&page) = self.page_cache.get(&data) {
            return page;
        }
        let page = self.alloc_page();
        for (i, &b) in data.iter().enumerate() {
            self.rm[page + i] = b;
        }
        self.page_cache.insert(data, page);
        page
    }

    pub fn table1(&mut self, f: impl Fn(u8) -> u8) -> usize {
        self.page_from((0..=255u8).map(f).collect())
    }

    /// A 64 KiB table indexed by two bytes: `bank[a * 256 + b]`.
    pub fn table2(&mut self, name: &str, f: impl Fn(u8, u8) -> u8) -> usize {
        if let Some(&bank) = self.bank_cache.get(name) {
            return bank;
        }
        let bank = self.alloc_bank();
        for a in 0..=255u8 {
            for b in 0..=255u8 {
                self.rm[bank + a as usize * 256 + b as usize] = f(a, b);
            }
        }
        self.bank_cache.insert(name.to_string(), bank);
        bank
    }

    /// Emit code in the lists region, restoring the program counter afterwards.
    pub fn in_lists<R>(&mut self, f: impl FnOnce(&mut Self) -> R) -> R {
        let saved = self.pc();
        self.rm.org(self.lists_cursor);
        let r = f(self);
        self.lists_cursor = self.pc();
        assert!(self.lists_cursor < 0x1000000, "lists region overflow");
        self.rm.org(saved);
        r
    }

    pub fn write_at(&mut self, addr: usize, f: impl FnOnce(&mut RomBuilder)) {
        let saved = self.pc();
        self.rm.org(addr);
        f(&mut self.rm);
        self.rm.org(saved);
    }

    // ------------------------------------------------------------------
    // Basic instructions
    // ------------------------------------------------------------------

    pub fn imm(&mut self, value: u8, dst: usize) {
        self.rm.cpyi(value, dst);
    }

    pub fn mov(&mut self, src: usize, dst: usize) {
        self.rm.cpy(src, dst);
    }

    pub fn jmp(&mut self, label: &str) {
        let target = self.addr(label);
        self.rm.jmp(target);
    }

    pub fn jmp_addr(&mut self, target: usize) {
        self.rm.jmp(target);
    }

    // ------------------------------------------------------------------
    // Indexed access (self-modifying loads and stores)
    // ------------------------------------------------------------------

    /// `dst = mem[(bank, mid, lo)]`, patching the variable parts of the address.
    pub fn load3(&mut self, bank: Ix, mid: Ix, lo: Ix, dst: usize) {
        let parts = [bank, mid, lo];
        let patches = parts.iter().filter(|p| matches!(p, Ix::V(_))).count();
        let instr = self.pc() + 9 * patches;
        let mut src = 0usize;
        for (k, part) in parts.into_iter().enumerate() {
            match part {
                Ix::C(v) => src |= (v as usize) << ((2 - k) * 8),
                Ix::V(var) => {
                    self.rm.cpy(var, instr + k);
                }
            };
        }
        self.rm.bbj(src, dst, instr + 9);
    }

    /// `dst = page[idx]` for a 256 byte aligned table.
    pub fn lookup1(&mut self, page: usize, idx: usize, dst: usize) {
        self.load3(
            Ix::C((page >> 16) as u8),
            Ix::C((page >> 8) as u8),
            Ix::V(idx),
            dst,
        );
    }

    /// `dst = bank[a][b]` for a 64 KiB aligned table.
    pub fn lookup2(&mut self, bank: usize, a: usize, b: usize, dst: usize) {
        self.load3(Ix::C((bank >> 16) as u8), Ix::V(a), Ix::V(b), dst);
    }

    // ------------------------------------------------------------------
    // Control flow
    // ------------------------------------------------------------------

    /// Jump to `targets[select(value)]` where value is read from `var`.
    pub fn switch(&mut self, var: usize, select: impl Fn(u8) -> usize, targets: &[&str]) {
        assert!(targets.len() * 9 <= 256);
        let table: Vec<u8> = (0..=255u8).map(|v| (select(v) * 9) as u8).collect();
        let table_addr = self.page_from(table);

        let trampolines = self.alloc_page();
        let target_addrs: Vec<usize> = targets.iter().map(|t| self.addr(t)).collect();
        self.write_at(trampolines, |rm| {
            for addr in target_addrs {
                rm.jmp(addr);
            }
        });

        let a = self.pc();
        self.rm.cpy(var, a + 9 + 2);
        self.rm.bbj(table_addr, a + 18 + 8, a + 18);
        self.rm.bbj(0, 0, trampolines);
    }

    pub fn if_else(
        &mut self,
        var: usize,
        cond: impl Fn(u8) -> bool,
        then_f: impl FnOnce(&mut Self),
        else_f: impl FnOnce(&mut Self),
    ) {
        let id = self.uid();
        let (lt, le, lx) = (format!("if_t{id}"), format!("if_e{id}"), format!("if_x{id}"));
        self.switch(var, |v| cond(v) as usize, &[&le, &lt]);
        self.label(&lt);
        then_f(self);
        self.jmp(&lx);
        self.label(&le);
        else_f(self);
        self.label(&lx);
    }

    /// Run `then_f` only when `cond(var)` holds.
    pub fn when(&mut self, var: usize, cond: impl Fn(u8) -> bool, then_f: impl FnOnce(&mut Self)) {
        let id = self.uid();
        let (lt, lx) = (format!("wh_t{id}"), format!("wh_x{id}"));
        self.switch(var, |v| cond(v) as usize, &[&lx, &lt]);
        self.label(&lt);
        then_f(self);
        self.label(&lx);
    }

    /// Define a subroutine. It is entered with `call` and returns through a patched jump.
    pub fn sub(&mut self, name: &str, body: impl FnOnce(&mut Self)) {
        self.label(name);
        body(self);
        let at = self.pc();
        self.label_at(&format!("{name}$ret"), at + 6);
        self.rm.bbj(0, 0, 0);
    }

    pub fn call(&mut self, name: &str) {
        let ret_slot = self.addr(&format!("{name}$ret"));
        let ret = self.pc() + 27 + 9;
        self.rm.cpyi_addr(ret, ret_slot);
        self.jmp(name);
    }

    pub fn new_dispatch(&mut self) -> Dispatch {
        Dispatch {
            hi: self.alloc_page(),
            mid: self.alloc_page(),
            lo: self.alloc_page(),
        }
    }

    pub fn dispatch_set(&mut self, d: &Dispatch, idx: usize, target: usize) {
        self.rm[d.hi + idx] = (target >> 16) as u8;
        self.rm[d.mid + idx] = (target >> 8) as u8;
        self.rm[d.lo + idx] = target as u8;
    }

    /// Call the sprite list selected by `idx`. Lists return through `LIST_RET`.
    pub fn call_dispatch(&mut self, d: &Dispatch, idx: usize) {
        let a = self.pc();
        let jump_instr = a + 6 * 9 + 27;
        self.lookup1(d.hi, idx, jump_instr + 6);
        self.lookup1(d.mid, idx, jump_instr + 7);
        self.lookup1(d.lo, idx, jump_instr + 8);
        self.rm.cpyi_addr(jump_instr + 9, LIST_RET + 6);
        debug_assert_eq!(self.pc(), jump_instr);
        self.rm.bbj(0, 0, 0);
    }

    /// Wait for the next frame, then queue the current audio bank and advance it.
    pub fn frame(&mut self, snd: usize, snd_next: usize) {
        self.rm.sync();
        self.mov(snd, AUDIO_REGISTER_ADDR + 1);
        self.lookup1(snd_next, snd, snd);
    }
}
