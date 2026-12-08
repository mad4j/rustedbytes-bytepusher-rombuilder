//! Drawing of the whole scene: erase everything that was drawn, then draw it again.

use crate::asm::*;
use crate::engine::*;
use crate::layout::*;
use crate::sprites::*;
use crate::tables::Tables;
use crate::vars::Vars;

#[derive(Clone, Copy)]
pub struct CloudLists {
    pub c: usize,
    pub pc: usize,
    pub pr: usize,
}

/// Compiled sprite lists of all objects.
pub struct World {
    pub dino: Lists,
    pub ground: GroundLists,
    pub curtain: Dispatch,
    pub cloud: [CloudLists; 4],
    pub obs: [Lists; 3],
    pub moon: Lists,
    pub star: [CloudLists; 2],
    /// Three fills of the whole screen (a third each) with the background colour.
    pub repaint: Dispatch,
}

pub const BASE_ROW: usize = Y0 + STRIP_Y + GROUND_LINE_ROW;
pub const CLOUD_W: usize = 46;
pub const CLOUD_H: usize = 14;
pub const OBSTACLE_MAX_W: usize = 75;
pub const REPAIR_ROWS: usize = 142;

fn obstacle_rows() -> Vec<usize> {
    (0..OBSTACLE_VARIANTS)
        .map(|i| match i {
            1..=3 => Y0 + SMALL_Y,
            4..=6 => Y0 + LARGE_Y,
            8..=13 => Y0 + PTERO_Y[(i - 8) / 2],
            _ => 0,
        })
        .collect()
}

pub fn build_world(a: &mut Asm, art: &Art, v: &Vars) -> World {
    let src = Src {
        dark: v.reg_fg,
        light: v.col_bg,
        gray: v.reg_cl,
    };
    let dino = a.build_lists(&art.dino, src, &Rows::Dynamic);
    let ground = a.build_ground(art, v, src);
    let curtain = a.build_curtain(v);
    let cloud = std::array::from_fn(|_| {
        let (c, pc, pr) = a.build_one(&art.cloud, src, None);
        CloudLists { c, pc, pr }
    });
    let rows = Rows::Static(obstacle_rows());
    let obs = std::array::from_fn(|_| a.build_lists(&art.obstacle, src, &rows));
    let moon = a.build_lists(&art.moon, src, &Rows::Static(vec![Y0 + MOON_Y; art.moon.len()]));
    let star = std::array::from_fn(|i| {
        let (c, pc, pr) = a.build_one(&art.star[i], src, None);
        CloudLists { c, pc, pr }
    });
    let repaint = a.new_dispatch();
    for (k, rows) in [0..86, 86..172, 172..256].into_iter().enumerate() {
        let mut ops = Vec::new();
        for row in rows {
            for col in 0..256 {
                ops.push((row, col, v.col_bg));
            }
        }
        let list = a.emit_static_list(&ops);
        a.dispatch_set(&repaint, k, list);
    }
    World {
        dino,
        ground,
        curtain,
        cloud,
        obs,
        moon,
        star,
        repaint,
    }
}

pub fn emit_render(a: &mut Asm, v: &Vars, t: &Tables, w: &World) {
    a.emit_colv_sub("colv46", CLOUD_W, v);
    a.emit_colv_sub("colv59", DINO_DUCK_W, v);
    a.emit_colv_sub("colv75", OBSTACLE_MAX_W, v);
    a.emit_rowv_sub("rowv47", DINO_H, v);
    a.emit_rowv_sub("rowv14", CLOUD_H, v);

    a.sub("render", |a| {
        // A new palette: the whole screen is repainted, a third per frame.
        a.when(v.nrep, |x| x != 0, |a| {
            a.map(v.nrep, v.t0, |n| 3 - n);
            a.call_dispatch(&w.repaint, v.t0);
            a.dec(v.nrep);
        });

        // Erase pass: everything is repainted with the background colour.
        a.mov(v.col_bg, v.reg_fg);
        a.mov(v.col_bg, v.reg_cl);
        a.call_list(w.ground.c);
        a.when(v.moon.var_old, |x| x != 0, |a| a.call_dispatch(&w.moon.c, v.moon.var_old));
        for s in 0..2 {
            a.when(v.star[s].drawn, |x| x != 0, |a| a.call_list(w.star[s].c));
        }
        for s in 0..4 {
            a.when(v.cloud[s].drawn, |x| x != 0, |a| a.call_list(w.cloud[s].c));
        }
        for s in 0..3 {
            let o = v.obs[s];
            a.when(o.var_old, |x| x != 0, |a| a.call_dispatch(&w.obs[s].c, o.var_old));
        }
        a.when(v.d_var_old, |x| x != 0, |a| a.call_dispatch(&w.dino.c, v.d_var_old));

        // The ground line is repainted in full, then the texture on top of it.
        for c in 0..HIDE_COL as usize {
            a.mov(v.col_fg, SCREEN + (BASE_ROW << 8) + c);
        }

        // Draw pass, back to front.
        a.mov(v.col_fg, v.reg_fg);
        a.mov(v.col_cl, v.reg_cl);
        for k in 0..4 {
            a.lookup1(t.gb_add[k], v.g_sh, v.gb[k]);
        }
        a.call_list(w.ground.p);
        a.call_list(w.ground.c);
        a.call_dispatch(&w.curtain, v.width);

        // Moon and stars are behind the clouds.
        let m = v.moon;
        a.when(m.var, |x| x != 0, |a| {
            a.mov(m.uhb, v.o_uhb);
            a.mov(m.ul, v.o_ul);
            a.call("colv46");
            a.call_dispatch(&w.moon.pc, m.var);
            a.call_dispatch(&w.moon.c, m.var);
        });
        a.mov(m.var, m.var_old);
        for s in 0..2 {
            let c = v.star[s];
            let l = w.star[s];
            a.when(c.act, |x| x != 0, |a| {
                a.mov(c.uhb, v.o_uhb);
                a.mov(c.ul, v.o_ul);
                a.call("colv46");
                a.call_list(l.pc);
                a.when(c.need_rows, |x| x != 0, |a| {
                    a.mov(c.row, v.o_row);
                    a.call("rowv14");
                    a.call_list(l.pr);
                    a.imm(0, c.need_rows);
                });
                a.call_list(l.c);
            });
            a.mov(c.act, c.drawn);
        }

        for s in 0..4 {
            let c = v.cloud[s];
            let l = w.cloud[s];
            a.when(c.act, |x| x != 0, |a| {
                a.mov(c.uhb, v.o_uhb);
                a.mov(c.ul, v.o_ul);
                a.call("colv46");
                a.call_list(l.pc);
                a.when(c.need_rows, |x| x != 0, |a| {
                    a.mov(c.row, v.o_row);
                    a.call("rowv14");
                    a.call_list(l.pr);
                    a.imm(0, c.need_rows);
                });
                a.call_list(l.c);
            });
            a.mov(c.act, c.drawn);
        }

        for s in 0..3 {
            let o = v.obs[s];
            a.when(o.var, |x| x != 0, |a| {
                a.mov(o.uhb, v.o_uhb);
                a.mov(o.ul, v.o_ul);
                a.call("colv75");
                a.call_dispatch(&w.obs[s].pc, o.var);
                a.call_dispatch(&w.obs[s].c, o.var);
            });
            a.mov(o.var, o.var_old);
        }

        a.when(v.d_var, |x| x != 0, |a| {
            a.lookup1(t.plus_y0, v.dy, v.o_row);
            a.call("rowv47");
            a.call_dispatch(&w.dino.pr, v.d_var);
            a.imm((t.coltab >> 16) as u8, v.o_uhb);
            a.lookup1(t.plus75, v.dx, v.o_ul);
            a.call("colv59");
            a.call_dispatch(&w.dino.pc, v.d_var);
            a.call_dispatch(&w.dino.c, v.d_var);
        });
        a.mov(v.d_var, v.d_var_old);

        // The last column collects the pixels of clipped sprites. It also holds the last pixel
        // of the ground line once the game area is fully open.
        for r in 0..REPAIR_ROWS {
            let row = Y0 + r;
            let addr = SCREEN + (row << 8) + HIDE_COL as usize;
            if row == BASE_ROW {
                a.if_else(
                    v.width,
                    |w| w == 255,
                    |a| a.mov(v.col_fg, addr),
                    |a| a.mov(v.col_bg, addr),
                );
            } else {
                a.mov(v.col_bg, addr);
            }
        }
    });
}
