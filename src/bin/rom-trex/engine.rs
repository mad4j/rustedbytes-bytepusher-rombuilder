//! Sprite lists: the run time part of the drawing engine.
//!
//! Every sprite variant of an object is compiled into
//! * a *copy list* with one instruction per opaque pixel (`bbj(colour, screen pixel)`) whose
//!   screen address is patched before the list runs, and
//! * *patch lists* that copy the per-frame row and column values (`ROWV`, `COLV`) into the
//!   address bytes of the copy list.
//!
//! Because the copy list keeps the address of the last drawn position, running it again with the
//! background colour erases the sprite exactly where it was drawn.

use crate::asm::*;
use crate::layout::*;
use crate::sprites::*;
use crate::vars::Vars;

pub const EMPTY_LIST: usize = LIST_RET + 0x10;

#[derive(Clone, Copy)]
pub struct Src {
    pub dark: usize,
    pub light: usize,
    pub gray: usize,
}

impl Src {
    fn of(&self, class: Class) -> usize {
        match class {
            Class::Dark => self.dark,
            Class::Light => self.light,
            Class::Gray => self.gray,
        }
    }
}

#[derive(Clone, Copy)]
pub struct Lists {
    pub c: Dispatch,
    pub pc: Dispatch,
    pub pr: Dispatch,
}

/// Where the rows of a sprite come from.
pub enum Rows {
    /// Baked into the copy list: screen row of the sprite top for every variant.
    Static(Vec<usize>),
    /// Patched every frame from `ROWV`.
    Dynamic,
}

pub struct GroundLists {
    pub c: usize,
    pub p: usize,
}

impl Asm {
    pub fn emit_list_stubs(&mut self) {
        self.write_at(LIST_RET, |rm| {
            rm.bbj(0, 0, 0);
        });
        self.write_at(EMPTY_LIST, |rm| {
            rm.bbj(0, 0, LIST_RET);
        });
    }

    /// Call a sprite list at a fixed address.
    pub fn call_list(&mut self, list: usize) {
        let ret = self.pc() + 27 + 9;
        self.rm.cpyi_addr(ret, LIST_RET + 6);
        self.jmp_addr(list);
    }

    fn emit_copy_list(&mut self, spr: &Spr, rows: Option<usize>, src: Src) -> (usize, Vec<usize>) {
        self.in_lists(|a| {
            let start = a.pc();
            let n = spr.px.len();
            let mut instrs = Vec::with_capacity(n);
            for (i, p) in spr.px.iter().enumerate() {
                let at = a.pc();
                instrs.push(at);
                let row = rows.map_or(0, |r| r + p.y);
                assert!(row < 256);
                let next = if i + 1 == n { LIST_RET } else { at + 9 };
                a.rm.bbj(src.of(p.class), SCREEN + (row << 8), next);
            }
            (start, instrs)
        })
    }

    fn emit_patch_list(&mut self, spr: &Spr, instrs: &[usize], cols: bool) -> usize {
        self.in_lists(|a| {
            let start = a.pc();
            let n = spr.px.len();
            for (i, p) in spr.px.iter().enumerate() {
                let at = a.pc();
                let (src, dst) = if cols {
                    (COLV + p.x, instrs[i] + 5)
                } else {
                    (ROWV + p.y, instrs[i] + 4)
                };
                let next = if i + 1 == n { LIST_RET } else { at + 9 };
                a.rm.bbj(src, dst, next);
            }
            start
        })
    }

    /// Compile all variants of an object. Variant 0 is "nothing".
    pub fn build_lists(&mut self, variants: &[Spr], src: Src, rows: &Rows) -> Lists {
        let lists = Lists {
            c: self.new_dispatch(),
            pc: self.new_dispatch(),
            pr: self.new_dispatch(),
        };
        for (i, spr) in variants.iter().enumerate() {
            if spr.px.is_empty() {
                for d in [&lists.c, &lists.pc, &lists.pr] {
                    self.dispatch_set(d, i, EMPTY_LIST);
                }
                continue;
            }
            let row0 = match rows {
                Rows::Static(r) => Some(r[i]),
                Rows::Dynamic => None,
            };
            let (c, instrs) = self.emit_copy_list(spr, row0, src);
            let pc = self.emit_patch_list(spr, &instrs, true);
            let pr = match rows {
                Rows::Static(_) => EMPTY_LIST,
                Rows::Dynamic => self.emit_patch_list(spr, &instrs, false),
            };
            self.dispatch_set(&lists.c, i, c);
            self.dispatch_set(&lists.pc, i, pc);
            self.dispatch_set(&lists.pr, i, pr);
        }
        lists
    }

    /// The scrolling ground texture. Its pixels are placed by table lookups that also hide the ones
    /// outside the visible columns.
    pub fn build_ground(&mut self, art: &Art, v: &Vars, src: Src) -> GroundLists {
        let px = art.ground.clone();
        let (c, instrs) = self.in_lists(|a| {
            let start = a.pc();
            let mut instrs = Vec::new();
            for (i, g) in px.iter().enumerate() {
                let at = a.pc();
                instrs.push(at);
                let class = g.class;
                let row = Y0 + STRIP_Y + g.row;
                let next = if i + 1 == px.len() { LIST_RET } else { at + 9 };
                a.rm.bbj(src.of(class), SCREEN + (row << 8), next);
            }
            (start, instrs)
        });
        let p = self.in_lists(|a| {
            let start = a.pc();
            for (i, g) in px.iter().enumerate() {
                let at = a.pc();
                let lookup = at + 18;
                a.rm.cpy(v.gb[g.wx >> 8], lookup);
                a.rm.cpy(v.g_sl, lookup + 2);
                let next = if i + 1 == px.len() { LIST_RET } else { at + 27 };
                a.rm.bbj(((g.wx & 255) << 8) as usize, instrs[i] + 5, next);
            }
            start
        });
        GroundLists { c, p }
    }

    /// A single sprite (clouds). Returns the copy, column patch and row patch lists.
    pub fn build_one(&mut self, spr: &Spr, src: Src, rows: Option<usize>) -> (usize, usize, usize) {
        let (c, instrs) = self.emit_copy_list(spr, rows, src);
        let pc = self.emit_patch_list(spr, &instrs, true);
        let pr = match rows {
            Some(_) => EMPTY_LIST,
            None => self.emit_patch_list(spr, &instrs, false),
        };
        (c, pc, pr)
    }

    /// White columns `width..255` over the ground strip: hides the ground outside the game area
    /// while it is still opening at the start of a game.
    pub fn build_curtain(&mut self, v: &Vars) -> Dispatch {
        let d = self.new_dispatch();
        let rows: Vec<usize> = (2..12).map(|r| Y0 + STRIP_Y + r).collect();
        let starts = self.in_lists(|a| {
            let mut starts = Vec::new();
            for c in 0..HIDE_COL as usize {
                starts.push(a.pc());
                for (i, &row) in rows.iter().enumerate() {
                    let at = a.pc();
                    let last = c == HIDE_COL as usize - 1 && i == rows.len() - 1;
                    let next = if last { LIST_RET } else { at + 9 };
                    a.rm.bbj(v.col_bg, SCREEN + (row << 8) + c, next);
                }
            }
            starts
        });
        for w in 0..256 {
            let target = if w < HIDE_COL as usize { starts[w] } else { EMPTY_LIST };
            self.dispatch_set(&d, w, target);
        }
        d
    }

    /// `COLV[dx]` for dx in 0..n from the 9 bit left edge in `o_uhb`/`o_ul`.
    pub fn emit_colv_sub(&mut self, name: &str, n: usize, v: &Vars) {
        self.sub(name, |a| {
            for dx in 0..n {
                a.load3(Ix::V(v.o_uhb), Ix::C(dx as u8), Ix::V(v.o_ul), COLV + dx);
            }
        });
    }

    /// `ROWV[dy]` for dy in 0..n from the top row in `o_row`.
    pub fn emit_rowv_sub(&mut self, name: &str, n: usize, v: &Vars) {
        self.sub(name, |a| {
            a.mov(v.o_row, ROWV);
            for k in 1..n {
                a.lookup1(INC_TABLE, ROWV + k - 1, ROWV + k);
            }
        });
    }
}
