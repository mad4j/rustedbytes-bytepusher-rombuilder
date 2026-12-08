//! Obstacles: movement, creation and collision.
//!
//! An obstacle slot keeps its left edge as a 9 bit number `u = x + 75` (high part in `uhb`, a
//! table bank number, low byte in `ul`), so that it can be moved and clipped by table lookups.

use crate::asm::*;
use crate::game::*;
use crate::model::*;
use crate::sprites::*;

/// Pixels of `u` below which an obstacle of the configuration has left the canvas:
/// `x + width <= 0`, i.e. `u < 76 - width`.
fn removal_limit(cfg: u8) -> u8 {
    (76 - ObstacleCfg::new(cfg as usize % CONFIGS).width()) as u8
}

pub fn emit_obstacle_subs(a: &mut Asm, cx: &Cx) {
    let (v, t) = (&cx.v, cx.t);
    let b0 = (t.coltab >> 16) as u8;

    // Create an obstacle in the first free slot.
    a.sub("spawn_obstacle", |a| {
        a.label("sp_retry");
        a.rand(t, v);
        a.map(v.rnd, v.t0, |r| (r as usize * 3 / 256) as u8);
        // Never three of the same kind in a row.
        a.lookup2(t.eq, v.t0, v.hist0, v.t1);
        a.lookup2(t.eq, v.t0, v.hist1, v.t2);
        a.lookup2(t.and, v.t1, v.t2, v.t1);
        // Pterodactyls only appear from speed 8.5.
        a.map(v.spd_t, v.t2, |s| (s >= 55) as u8);
        a.map(v.t0, v.t3, |ty| (ty == 2) as u8);
        a.lookup2(t.andnot, v.t3, v.t2, v.t3);
        a.lookup2(t.or, v.t1, v.t3, v.t1);
        a.when(v.t1, |x| x != 0, |a| a.jmp("sp_retry"));
        a.mov(v.hist0, v.hist1);
        a.mov(v.t0, v.hist0);
        a.switch(v.t0, |ty| ty as usize, &["sp_small", "sp_large", "sp_ptero"]);

        // Groups of several cacti only from speed 4 (small) or 7 (large).
        a.label("sp_small");
        a.rand(t, v);
        a.map(v.rnd, v.t1, |r| (r as usize * 3 / 256) as u8);
        a.map(v.spd_t, v.t2, |s| if s >= 10 { 2 } else { 0 });
        a.lookup2(t.min, v.t1, v.t2, v.sp_cfg);
        a.map(v.sp_cfg, v.sp_var, |c| OV_SMALL + c);
        a.imm(92, v.sp_ul);
        a.imm(v.spi as u8, v.sp_kind);
        a.imm(0, v.sp_h);
        a.jmp("sp_common");

        a.label("sp_large");
        a.rand(t, v);
        a.map(v.rnd, v.t1, |r| (r as usize * 3 / 256) as u8);
        a.map(v.spd_t, v.t2, |s| if s >= 40 { 2 } else { 0 });
        a.lookup2(t.min, v.t1, v.t2, v.t1);
        a.map(v.t1, v.sp_cfg, |c| CFG_LARGE as u8 + c);
        a.map(v.t1, v.sp_var, |c| OV_LARGE + c);
        a.imm(100, v.sp_ul);
        a.imm(v.spi as u8, v.sp_kind);
        a.imm(0, v.sp_h);
        a.jmp("sp_common");

        // Pterodactyls fly at one of three heights, a little faster or slower than the ground.
        a.label("sp_ptero");
        a.rand(t, v);
        a.map(v.rnd, v.sp_h, |r| (r as usize * 3 / 256) as u8);
        a.map(v.sp_h, v.sp_cfg, |h| CFG_PTERO as u8 + h);
        a.map(v.sp_h, v.sp_var, |h| OV_PTERO + 2 * h);
        a.imm(121, v.sp_ul);
        a.rand(t, v);
        let (spi_p, spi_m) = (v.spi_p as u8, v.spi_m as u8);
        a.map(v.rnd, v.sp_kind, |r| if r < 128 { spi_p } else { spi_m });

        a.label("sp_common");
        let (gap_h, gap_l) = ((t.gap_h >> 16) as u8, (t.gap_l >> 16) as u8);
        a.rand(t, v);
        a.map(v.sp_cfg, v.t1, |c| gap_h + c);
        a.load3(Ix::V(v.t1), Ix::V(v.spd_t), Ix::V(v.rnd), v.gap_h);
        a.map(v.sp_cfg, v.t1, |c| gap_l + c);
        a.load3(Ix::V(v.t1), Ix::V(v.spd_t), Ix::V(v.rnd), v.gap_l);
        a.mov(v.sp_kind, v.last_kind);
        for s in 0..3 {
            let o = v.obs[s];
            a.when(o.act, |x| x == 0, |a| {
                a.imm(1, o.act);
                a.mov(v.sp_var, o.var);
                a.mov(v.sp_cfg, o.cfg);
                a.imm(b0 + 1, o.uhb);
                a.mov(v.sp_ul, o.ul);
                a.mov(v.sp_kind, o.off);
                a.mov(v.sp_h, o.h);
                a.imm(10, o.anim);
                a.imm(0, o.fr);
                a.jmp("sp_end");
            });
        }
        a.label("sp_end");
    });

    // Move the obstacles, drop the ones that left the canvas, create the next one in time.
    a.sub("obstacles_update", |a| {
        for s in 0..3 {
            let o = v.obs[s];
            a.when(o.act, |x| x != 0, |a| {
                a.lookup1(0, o.off, v.t0);
                a.lookup2(t.lt, o.ul, v.t0, v.t1);
                a.lookup2(t.sub, o.ul, v.t0, o.ul);
                a.lookup2(t.sub, o.uhb, v.t1, o.uhb);
                // The pterodactyl flaps its wings every 10 frames.
                a.when(o.cfg, |c| c as usize >= CFG_PTERO, |a| {
                    a.dec(o.anim);
                    a.when(o.anim, |x| x == 0, |a| {
                        a.imm(10, o.anim);
                        a.map(o.var, o.var, |x| x ^ 1);
                    });
                });
                // Gone once it left the canvas. The step can jump over the narrow range of
                // `u` values of wide obstacles, in which case `u` underflows its high part.
                a.when(o.uhb, |x| x != b0 + 1, |a| {
                    a.map(o.cfg, v.t1, removal_limit);
                    a.lookup2(t.lt, o.ul, v.t1, v.t2);
                    a.map(o.uhb, v.t3, |x| (x < b0) as u8);
                    a.lookup2(t.or, v.t2, v.t3, v.t2);
                    a.when(v.t2, |x| x != 0, |a| {
                        a.imm(0, o.act);
                        a.imm(0, o.var);
                    });
                });
            });
        }

        a.lookup2(t.add, v.obs[0].act, v.obs[1].act, v.t1);
        a.lookup2(t.add, v.t1, v.obs[2].act, v.t1);
        a.if_else(
            v.t1,
            |x| x != 0,
            |a| {
                a.lookup1(0, v.last_kind, v.t0);
                a.sub16(t, v.gap_h, v.gap_l, v.t0, v.t2);
                a.when(v.gap_h, |x| x >= 0x80, |a| a.call("spawn_obstacle"));
            },
            |a| a.call("spawn_obstacle"),
        );
    });

    // Does an obstacle touch the dinosaur? The tables hold the result of the original box tests.
    a.sub("collision", |a| {
        a.imm(0, v.crashed);
        for s in 0..3 {
            let o = v.obs[s];
            a.when(o.act, |x| x != 0, |a| {
                a.when(o.uhb, |x| x == b0, |a| {
                    a.lookup2(t.coll_bank, o.cfg, v.d_duck, v.t0);
                    a.load3(Ix::V(v.t0), Ix::V(v.dy), Ix::V(o.ul), v.t1);
                    a.when(v.t1, |x| x != 0, |a| a.imm(1, v.crashed));
                });
            });
        }
    });
}
