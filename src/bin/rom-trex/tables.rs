//! Lookup tables. Everything the game computes (the VM has no arithmetic) comes from here.

use crate::asm::Asm;
use crate::layout::*;
use crate::model::*;
use crate::sprites::*;

pub struct Tables {
    /// 64 KiB tables indexed by two bytes.
    pub add: usize,
    pub sub: usize,
    /// 1 when `a < b`.
    pub lt: usize,
    /// 1 when `a + b` overflows a byte.
    pub carry: usize,
    pub eq: usize,
    pub and: usize,
    pub or: usize,
    /// `[flag][v]`: v when flag is set, otherwise 10 (a blank digit).
    pub sel: usize,
    /// 0, 1 or 2 when `a` is smaller, equal or greater than `b`.
    pub cmp3: usize,
    /// `[state][c]`: keeps a decided comparison (`state != 1`), otherwise takes `c`.
    pub comb: usize,
    pub min: usize,
    pub andnot: usize,
    /// Column of a sprite pixel from the 9 bit left edge (table per high bit): [dx][ul].
    pub coltab: usize,
    /// Column of a ground pixel from the 10 bit texture column and scroll: [wxh*4+sh][wxl][sl].
    pub gtab: usize,
    /// Collision flags: bank `coll + cfg * 2 + ducking`, indexed [dino y][obstacle u low byte].
    /// `[cfg][ducking]` -> bank of the collision table.
    pub coll_bank: usize,
    /// Gap counters: bank `gap_h/gap_l + cfg`, indexed [speed tenth][random byte].
    pub gap_h: usize,
    pub gap_l: usize,
    pub plus_y0: usize,
    pub plus75: usize,
    pub gb_add: [usize; 4],
    /// Indexed by the speed tenth.
    pub spi: usize,
    pub spi_p: usize,
    pub spi_m: usize,
    pub v0: usize,
    pub sc_lo: usize,
    pub sc_hi: usize,
    /// Indexed by a signed jump velocity (tenths of a row).
    pub dyn_: usize,
    pub dysd: usize,
    pub vnext: usize,
    /// Night mode: level of the fade `[night][frame]`, frame at which a level is reached, and
    /// the palette (dark, background, gray) of every level.
    pub lvl: usize,
    pub lvl_frame: usize,
    pub pal_fg: usize,
    pub pal_bg: usize,
    pub pal_cl: usize,
}

impl Tables {
    pub fn new(a: &mut Asm) -> Self {
        let add = a.table2("add", |x, y| x.wrapping_add(y));
        let sub = a.table2("sub", |x, y| x.wrapping_sub(y));
        let lt = a.table2("lt", |x, y| (x < y) as u8);
        let carry = a.table2("carry", |x, y| (x as u16 + y as u16 > 255) as u8);
        let eq = a.table2("eq", |x, y| (x == y) as u8);
        let and = a.table2("and", |x, y| (x != 0 && y != 0) as u8);
        let or = a.table2("or", |x, y| (x != 0 || y != 0) as u8);
        let sel = a.table2("sel", |f, v| if f != 0 { v } else { 10 });
        let cmp3 = a.table2("cmp3", |x, y| match x.cmp(&y) {
            std::cmp::Ordering::Less => 0,
            std::cmp::Ordering::Equal => 1,
            std::cmp::Ordering::Greater => 2,
        });
        let comb = a.table2("comb", |s, c| if s == 1 { c } else { s });
        let min = a.table2("min", |x, y| x.min(y));
        let andnot = a.table2("andnot", |x, y| (x != 0 && y == 0) as u8);

        let coltab = a.alloc_banks(2);
        for uh in 0..2usize {
            for dx in 0..256usize {
                for ul in 0..256usize {
                    let col = (uh * 256 + ul) as isize + dx as isize - 75;
                    a.rm[coltab + uh * 65536 + dx * 256 + ul] =
                        if (0..HIDE_COL as isize).contains(&col) {
                            col as u8
                        } else {
                            HIDE_COL
                        };
                }
            }
        }

        let gtab = a.alloc_banks(16);
        for wxh in 0..4usize {
            for sh in 0..4usize {
                for wxl in 0..256usize {
                    for sl in 0..256usize {
                        let d = ((wxh * 256 + wxl) as isize - (sh * 256 + sl) as isize)
                            .rem_euclid(GROUND_PERIOD as isize);
                        a.rm[gtab + (wxh * 4 + sh) * 65536 + wxl * 256 + sl] =
                            if d < HIDE_COL as isize { d as u8 } else { HIDE_COL };
                    }
                }
            }
        }

        let coll = a.alloc_banks(CONFIGS * 2);
        for cfg in 0..CONFIGS {
            for duck in 0..2usize {
                let bank = coll + (cfg * 2 + duck) * 65536;
                for y in 0..=GROUND_Y as usize {
                    for ul in 0..256usize {
                        // u = x + 75 with the dinosaur at its resting column.
                        let hit = collides(DINO_X, y as i32, duck == 1, cfg, ul as i32 - 75);
                        a.rm[bank + y * 256 + ul] = hit as u8;
                    }
                }
            }
        }
        let coll_bank = a.table2("coll_bank", |cfg, duck| {
            ((coll >> 16) + cfg as usize * 2 + (duck as usize & 1)) as u8
        });

        let gap_h = a.alloc_banks(CONFIGS);
        let gap_l = a.alloc_banks(CONFIGS);
        for cfg in 0..CONFIGS {
            for t in 0..SPEED_STEPS {
                for r in 0..256usize {
                    let gap = gap_counter(cfg, t, r as u8);
                    a.rm[gap_h + cfg * 65536 + t * 256 + r] = (gap >> 8) as u8;
                    a.rm[gap_l + cfg * 65536 + t * 256 + r] = gap as u8;
                }
            }
        }

        let plus_y0 = a.table1(|v| v.wrapping_add(Y0 as u8));
        let plus75 = a.table1(|v| v.wrapping_add(75));
        let gb_add = std::array::from_fn(|k| {
            let base = (gtab >> 16) as u8 + 4 * k as u8;
            a.table1(move |v| base.wrapping_add(v))
        });

        let t_of = |v: u8| (v as usize).min(SPEED_STEPS - 1);
        let spi = a.table1(|v| pixels_per_frame(t_of(v), 0));
        let spi_p = a.table1(|v| pixels_per_frame(t_of(v), 8));
        let spi_m = a.table1(|v| pixels_per_frame(t_of(v), -8));
        let v0 = a.table1(|v| jump_velocity(t_of(v)) as u8);
        let sc_lo = a.table1(|v| score_rate(t_of(v)) as u8);
        let sc_hi = a.table1(|v| (score_rate(t_of(v)) >> 8) as u8);
        let dyn_ = a.table1(|v| jump_step(v as i8) as u8);
        let dysd = a.table1(|v| drop_step(v as i8) as u8);
        let vnext = a.table1(|v| (v as i8).saturating_add(6) as u8);

        let lvl = a.table2("lvl", |night, frame| {
            let l = night_level((frame as usize).min(NIGHT_FADE_FRAMES));
            if night != 0 { l } else { NIGHT_LEVELS as u8 - l }
        });
        let lvl_frame = a.table1(|l| night_frame_of_level((l as usize).min(NIGHT_LEVELS)));
        let pal = |a: &mut Asm, pick: fn((u8, u8, u8)) -> u8| {
            a.table1(move |l| pick(night_palette((l as usize).min(NIGHT_LEVELS))))
        };
        let pal_fg = pal(a, |p| p.0);
        let pal_bg = pal(a, |p| p.1);
        let pal_cl = pal(a, |p| p.2);

        Tables {
            add,
            sub,
            lt,
            carry,
            eq,
            and,
            or,
            sel,
            cmp3,
            comb,
            min,
            andnot,
            coltab,
            gtab,
            coll_bank,
            gap_h,
            gap_l,
            plus_y0,
            plus75,
            gb_add,
            spi,
            spi_p,
            spi_m,
            v0,
            sc_lo,
            sc_hi,
            dyn_,
            dysd,
            vnext,
            lvl,
            lvl_frame,
            pal_fg,
            pal_bg,
            pal_cl,
        }
    }
}
