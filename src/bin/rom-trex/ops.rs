//! Small arithmetic and logic helpers built on lookup tables.

use crate::asm::*;
use crate::layout::*;
use crate::tables::Tables;
use crate::vars::Vars;

impl Asm {
    pub fn inc(&mut self, var: usize) {
        self.lookup1(INC_TABLE, var, var);
    }

    pub fn dec(&mut self, var: usize) {
        self.lookup1(DEC_TABLE, var, var);
    }

    /// `dst = f(src)` for a byte function.
    pub fn map(&mut self, src: usize, dst: usize, f: impl Fn(u8) -> u8) {
        let page = self.table1(f);
        self.lookup1(page, src, dst);
    }

    /// Advance the pseudo random generator; the new byte is in `rnd`.
    pub fn rand(&mut self, t: &Tables, v: &Vars) {
        let ra = self.table1(|x| x.wrapping_mul(5).wrapping_add(1));
        let rb = self.table1(|x| x.wrapping_mul(13).wrapping_add(7));
        self.lookup1(ra, v.ra, v.ra);
        self.lookup2(t.add, v.rb, v.ra, v.rb);
        self.lookup1(rb, v.rb, v.rb);
        self.lookup2(t.add, v.ra, v.rb, v.rnd);
    }

    /// `(hi, lo) -= d` where `hi` is a plain byte.
    pub fn sub16(&mut self, t: &Tables, hi: usize, lo: usize, d: usize, borrow: usize) {
        self.lookup2(t.lt, lo, d, borrow);
        self.lookup2(t.sub, lo, d, lo);
        self.lookup2(t.sub, hi, borrow, hi);
    }
}
