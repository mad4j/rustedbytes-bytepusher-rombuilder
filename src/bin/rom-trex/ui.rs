//! Static drawing: score digits, high score, "game over" text and the restart icon.
//!
//! These are drawn at fixed places, so every glyph is a list of instructions with constant
//! addresses (no patching), called through a dispatch table indexed by the digit.

use crate::asm::*;
use crate::layout::*;
use crate::sprites::*;
use crate::vars::Vars;

pub const SCORE_X: usize = 190;
pub const HI_X: usize = 90;
pub const SCORE_Y: usize = 5;
pub const DIGIT_W: usize = 10;
pub const DIGIT_H: usize = 13;
pub const DIGIT_STEP: usize = 11;
pub const OVER_X: usize = 33;
pub const OVER_Y: usize = 42;
pub const RESTART_X: usize = 112;
pub const RESTART_Y: usize = 75;
pub const RESTART_W: usize = 36;
pub const RESTART_H: usize = 32;

pub struct Ui {
    pub digit: [Dispatch; 5],
    pub hdigit: [Dispatch; 5],
    pub hi_label: usize,
    /// The "game over" text and the reload icon.
    pub over_panel: usize,
    pub clear_panel: usize,
}

/// (screen row, column, source variable)
type Op = (usize, usize, usize);

fn rect(ops: &mut Vec<Op>, x0: usize, y0: usize, w: usize, h: usize, src: usize) {
    for y in 0..h {
        for x in 0..w {
            ops.push((Y0 + y0 + y, x0 + x, src));
        }
    }
}

fn sprite(ops: &mut Vec<Op>, spr: &Spr, x0: usize, y0: usize, v: &Vars) {
    for p in &spr.px {
        let src = match p.class {
            Class::Dark => v.col_fg,
            Class::Light => v.col_bg,
            Class::Gray => v.col_cl,
        };
        ops.push((Y0 + y0 + p.y, x0 + p.x, src));
    }
}

fn glyph(ops: &mut Vec<Op>, spr: &Spr, x0: usize, v: &Vars) {
    rect(ops, x0, SCORE_Y, DIGIT_W, DIGIT_H, v.col_bg);
    sprite(ops, spr, x0, SCORE_Y, v);
}

impl Asm {
    pub fn emit_static_list(&mut self, ops: &[(usize, usize, usize)]) -> usize {
        self.in_lists(|a| {
            let start = a.pc();
            for (i, &(row, col, src)) in ops.iter().enumerate() {
                let at = a.pc();
                let next = if i + 1 == ops.len() { LIST_RET } else { at + 9 };
                a.rm.bbj(src, SCREEN + (row << 8) + col, next);
            }
            start
        })
    }
}

pub fn build_ui(a: &mut Asm, art: &Art, v: &Vars) -> Ui {
    let digits = |a: &mut Asm, x_of: &dyn Fn(usize) -> usize| -> [Dispatch; 5] {
        std::array::from_fn(|p| {
            let d = a.new_dispatch();
            for value in 0..=10usize {
                let mut ops = Vec::new();
                if value == 10 {
                    rect(&mut ops, x_of(p), SCORE_Y, DIGIT_W, DIGIT_H, v.col_bg);
                } else {
                    glyph(&mut ops, &art.digits[value], x_of(p), v);
                }
                let list = a.emit_static_list(&ops);
                a.dispatch_set(&d, value, list);
            }
            d
        })
    };
    let digit = digits(a, &|p| SCORE_X + DIGIT_STEP * p);
    let hdigit = digits(a, &|p| HI_X + DIGIT_STEP * (3 + p));

    let mut ops = Vec::new();
    glyph(&mut ops, &art.digits[10], HI_X, v);
    glyph(&mut ops, &art.digits[11], HI_X + DIGIT_STEP, v);
    let hi_label = a.emit_static_list(&ops);

    let mut ops = Vec::new();
    sprite(&mut ops, &art.game_over, OVER_X, OVER_Y, v);
    sprite(&mut ops, &art.restart, RESTART_X, RESTART_Y, v);
    let over_panel = a.emit_static_list(&ops);

    let mut ops = Vec::new();
    rect(&mut ops, OVER_X, OVER_Y, art.game_over.w, art.game_over.h, v.col_bg);
    rect(&mut ops, RESTART_X, RESTART_Y, RESTART_W, RESTART_H, v.col_bg);
    let clear_panel = a.emit_static_list(&ops);

    Ui {
        digit,
        hdigit,
        hi_label,
        over_panel,
        clear_panel,
    }
}
