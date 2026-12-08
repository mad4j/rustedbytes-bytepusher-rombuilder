//! The game program: states, input, the dinosaur and the scrolling world.

use crate::asm::*;
use crate::layout::*;
use crate::model::{
    GROUND_Y, NIGHT_FADE_FRAMES, NIGHT_LEVELS, NIGHT_TICKS, SPEED_STEPS, START_FRACTION,
    intro_width,
};
use crate::render::*;
use crate::sound::{Sounds, sounds};
use crate::sprites::*;
use crate::tables::Tables;
use crate::ui::*;
use crate::vars::Vars;
use crate::world::emit_obstacle_subs;

pub const ST_WAIT: u8 = 0;
pub const ST_PRE: u8 = 1;
pub const ST_INTRO: u8 = 2;
pub const ST_PLAY: u8 = 3;
pub const ST_OVER: u8 = 4;

/// Frames of the opening animation (0.4 s) and of the delay before obstacles show up (3 s).
pub const INTRO_FRAMES: u8 = 24;
pub const CLEAR_FRAMES: u8 = 180;
/// Frames before a crashed game can be restarted with the jump key (1.2 s).
pub const RESTART_DELAY: u8 = 72;

pub struct Cx<'a> {
    pub v: Vars,
    pub t: &'a Tables,
    pub ui: &'a Ui,
    pub snd: &'a Sounds,
}

fn nz(x: u8) -> bool {
    x != 0
}

fn z(x: u8) -> bool {
    x == 0
}

pub fn emit(a: &mut Asm) {
    let v = Vars::new();
    let art = Art::load();
    a.emit_list_stubs();
    for i in 0..65536 {
        a.rm[SCREEN + i] = DAY_BG;
    }
    let t = Tables::new(a);
    a.label_at("coltab", t.coltab);
    let w = build_world(a, &art, &v);
    let ui = build_ui(a, &art, &v);
    let snd = sounds();
    for (n, bank) in snd.banks.iter().enumerate() {
        for (i, &s) in bank.iter().enumerate() {
            a.rm[AUDIO_START + n * 256 + i] = s;
        }
    }
    let snd_next = a.page_from(snd.next.to_vec());
    let cx = Cx {
        v,
        t: &t,
        ui: &ui,
        snd: &snd,
    };

    a.org(PROGRAM_START);
    emit_boot(a, &cx);

    a.label("main_loop");
    a.frame(v.snd, snd_next);
    a.call("input");
    a.inc(v.fc);
    a.switch(
        v.st,
        |s| s as usize,
        &["st_wait", "st_pre", "st_intro", "st_play", "st_over"],
    );

    a.label("st_wait");
    emit_wait(a, &cx);
    a.jmp("frame_end");

    a.label("st_pre");
    a.call("dino_update");
    a.when(v.d_land, nz, |a| {
        a.imm(0, v.d_land);
        a.imm(ST_INTRO, v.st);
        a.imm(0, v.tm);
    });
    a.jmp("frame_end");

    a.label("st_intro");
    emit_intro(a, &cx);
    a.jmp("frame_end");

    a.label("st_play");
    emit_play(a, &cx);
    a.jmp("frame_end");

    a.label("game_over");
    emit_game_over(a, &cx);
    a.jmp("frame_end");

    a.label("st_over");
    emit_over(a, &cx);
    a.jmp("frame_end");

    a.label("frame_end");
    a.call("render");
    a.call("ui");
    a.jmp("main_loop");

    emit_input(a, &cx);
    emit_dino_update(a, &cx);
    emit_score(a, &cx);
    emit_night(a, &cx);
    emit_ui(a, &cx);
    emit_obstacle_subs(a, &cx);
    emit_render(a, &v, &t, &w);
    assert!(a.pc() < PROGRAM_END, "program region overflow");
}

fn emit_boot(a: &mut Asm, cx: &Cx) {
    let (v, t) = (&cx.v, cx.t);
    a.imm(DAY_FG, v.col_fg);
    a.imm(DAY_BG, v.col_bg);
    a.imm(DAY_GRAY, v.col_cl);
    a.imm(ST_WAIT, v.st);
    a.imm(1, v.ra);
    a.imm(2, v.rb);
    a.imm(0, v.dx);
    a.imm(GROUND_Y as u8, v.dy);
    a.imm(DV_IDLE, v.d_var);
    a.imm(5, v.d_tim);
    a.imm(44, v.width);
    for k in 0..4 {
        a.imm(((t.gtab >> 16) + 4 * k) as u8, v.gb[k]);
    }
    for p in 0..5 {
        a.imm(255, v.shown[p]);
        a.imm(255, v.hshown[p]);
    }
    a.call("reset_game");
    a.rand(t, v);
    a.map(v.rnd, v.d_blk, |r| (r as usize * 211 / 256) as u8);
    spawn_cloud(a, cx, 0);
    a.imm(1, v.moon.phase);
    a.imm((t.coltab >> 16) as u8, v.moon.uhb);
    a.imm(75, v.moon.ul);
    a.call("place_stars");
    a.jmp("boot_done");

    // State shared by the first game and every restart.
    a.sub("reset_game", |a| {
        a.imm(0, v.runtime);
        a.imm(0, v.spd_t);
        a.imm(START_FRACTION, v.spd_fl);
        set_speeds(a, cx);
        a.imm(0, v.g_sh);
        a.imm(0, v.g_sl);
        a.imm(0, v.acc_lo);
        a.imm(0x80, v.acc_hi);
        for p in 0..5 {
            a.imm(0, v.sd[p]);
        }
        a.imm(0, v.fl_on);
        a.imm(0, v.fl_tm);
        a.imm(0, v.fl_it);
        for o in v.obs {
            a.imm(0, o.act);
            a.imm(0, o.var);
        }
        a.imm(0, v.gap_h);
        a.imm(0, v.gap_l);
        a.imm(255, v.hist0);
        a.imm(255, v.hist1);
        a.imm(v.spi as u8, v.last_kind);
    });
    a.label("boot_done");
}

/// Recompute the pixels per frame from the speed tenth.
fn set_speeds(a: &mut Asm, cx: &Cx) {
    let (v, t) = (&cx.v, cx.t);
    a.lookup1(t.spi, v.spd_t, v.spi);
    a.lookup1(t.spi_p, v.spd_t, v.spi_p);
    a.lookup1(t.spi_m, v.spd_t, v.spi_m);
}

fn emit_input(a: &mut Asm, cx: &Cx) {
    let v = &cx.v;
    let t = cx.t;
    a.sub("input", |a| {
        // Jump: keys 0, 2 and 5. Duck: key 8. Restart: key 1.
        a.map(1, v.key_j, |b| (b & 0x25 != 0) as u8);
        a.map(0, v.key_d, |b| (b & 0x01 != 0) as u8);
        a.map(1, v.key_r, |b| (b & 0x02 != 0) as u8);
        a.lookup2(t.andnot, v.prev_j, v.key_j, v.ev_jr);
        a.lookup2(t.andnot, v.prev_d, v.key_d, v.ev_dr);
        a.mov(v.key_j, v.prev_j);
        a.mov(v.key_d, v.prev_d);
    });
}

fn set_duck(a: &mut Asm, v: &Vars) {
    a.imm(1, v.d_duck);
    a.imm(DV_DUCK1, v.d_var);
    a.imm(0, v.d_fr);
}

fn unduck(a: &mut Asm, v: &Vars) {
    a.imm(0, v.d_duck);
    a.imm(DV_RUN1, v.d_var);
    a.imm(0, v.d_fr);
}

fn start_jump(a: &mut Asm, cx: &Cx) {
    let (v, t) = (&cx.v, cx.t);
    a.lookup1(t.v0, v.spd_t, v.dv);
    a.imm(1, v.d_jump);
    a.imm(0, v.d_min);
    a.imm(0, v.d_sd);
    a.imm(DV_IDLE, v.d_var);
    a.imm(0, v.d_fr);
    a.imm(cx.snd.press, v.snd);
}

/// A key release (or the end of the climb) turns the ascent into a fall at -5.
fn end_jump(a: &mut Asm, cx: &Cx) {
    let (v, t) = (&cx.v, cx.t);
    a.map(v.dv, v.t0, |x| ((x as i8) < -50) as u8);
    a.lookup2(t.and, v.d_min, v.t0, v.t1);
    a.when(v.t1, nz, |a| a.imm(-50i8 as u8, v.dv));
}

fn emit_dino_update(a: &mut Asm, cx: &Cx) {
    let (v, t) = (&cx.v, cx.t);
    a.sub("dino_update", |a| {
        a.when(v.key_j, nz, |a| {
            a.lookup2(t.or, v.d_jump, v.d_duck, v.t0);
            a.when(v.t0, z, |a| start_jump(a, cx));
        });
        a.when(v.key_d, nz, |a| {
            a.if_else(
                v.d_jump,
                nz,
                |a| {
                    a.when(v.d_sd, z, |a| {
                        a.imm(1, v.d_sd);
                        a.imm(10, v.dv);
                    });
                },
                |a| a.when(v.d_duck, z, |a| set_duck(a, v)),
            );
        });
        a.when(v.ev_dr, nz, |a| {
            a.imm(0, v.d_sd);
            a.when(v.d_duck, nz, |a| unduck(a, v));
        });
        a.when(v.ev_jr, nz, |a| a.when(v.d_jump, nz, |a| end_jump(a, cx)));

        a.when(v.d_jump, nz, |a| {
            a.if_else(
                v.d_sd,
                nz,
                |a| a.lookup1(t.dysd, v.dv, v.t0),
                |a| a.lookup1(t.dyn_, v.dv, v.t0),
            );
            a.lookup2(t.add, v.dy, v.t0, v.dy);
            a.lookup1(t.vnext, v.dv, v.dv);

            // Minimum height reached (or falling fast): the jump may now be cut short.
            a.map(v.dy, v.t0, |y| (y < (GROUND_Y - 30) as u8) as u8);
            a.lookup2(t.or, v.t0, v.d_sd, v.t1);
            a.when(v.t1, nz, |a| a.imm(1, v.d_min));
            // Maximum height reached.
            a.map(v.dy, v.t0, |y| (y < 30) as u8);
            a.lookup2(t.or, v.t0, v.d_sd, v.t1);
            a.when(v.t1, nz, |a| end_jump(a, cx));
            // Back on the ground.
            a.when(v.dy, |y| y > GROUND_Y as u8, |a| {
                a.imm(GROUND_Y as u8, v.dy);
                a.imm(0, v.dv);
                a.imm(0, v.d_jump);
                a.imm(0, v.d_duck);
                a.imm(0, v.d_sd);
                a.imm(1, v.d_land);
                a.imm(DV_RUN1, v.d_var);
                a.imm(0, v.d_fr);
                a.when(v.key_d, nz, |a| set_duck(a, v));
            });
        });

        // Running and ducking animations.
        a.when(v.d_jump, z, |a| {
            a.dec(v.d_tim);
            a.when(v.d_tim, z, |a| {
                a.map(v.d_fr, v.d_fr, |x| x ^ 1);
                a.map(v.d_duck, v.d_tim, |x| if x != 0 { 8 } else { 5 });
                a.map(v.d_duck, v.t0, |x| if x != 0 { DV_DUCK1 } else { DV_RUN1 });
                a.lookup2(t.add, v.t0, v.d_fr, v.d_var);
            });
        });
    });
}

fn emit_wait(a: &mut Asm, cx: &Cx) {
    let v = &cx.v;
    // The dinosaur blinks a few times at random moments while it waits.
    a.when(v.d_blkn, |n| n < 3, |a| {
        a.if_else(
            v.d_blkt,
            nz,
            |a| {
                a.dec(v.d_blkt);
                a.when(v.d_blkt, z, |a| {
                    a.imm(DV_IDLE, v.d_var);
                    a.inc(v.d_blkn);
                    a.rand(cx.t, v);
                    a.map(v.rnd, v.d_blk, |r| (r as usize * 211 / 256) as u8);
                });
            },
            |a| {
                a.map(v.fc, v.t0, |f| f & 1);
                a.when(v.t0, z, |a| a.dec(v.d_blk));
                a.when(v.d_blk, z, |a| {
                    a.imm(20, v.d_blkt);
                    a.imm(DV_BLINK, v.d_var);
                });
            },
        );
    });
    // The first jump starts the game.
    a.when(v.key_j, nz, |a| {
        a.mov(v.fc, v.rb);
        a.imm(ST_PRE, v.st);
        a.jmp("st_pre");
    });
}

fn emit_intro(a: &mut Asm, cx: &Cx) {
    let v = &cx.v;
    a.call("dino_update");
    a.map(v.dx, v.dx, |x| if x < 24 { x + 1 } else { x });
    a.map(v.tm, v.width, |tm| intro_width(tm as usize));
    a.call("speed_tick");
    a.call("score_tick");
    a.inc(v.tm);
    a.when(v.tm, |x| x == INTRO_FRAMES, |a| {
        a.imm(ST_PLAY, v.st);
        a.imm(0, v.runtime);
        a.imm(255, v.width);
    });
}

fn spawn_cloud(a: &mut Asm, cx: &Cx, s: usize) {
    let (v, t) = (&cx.v, cx.t);
    let c = v.cloud[s];
    a.rand(t, v);
    a.map(v.rnd, c.row, |r| (Y0 + 30 + r as usize * 42 / 256) as u8);
    a.imm((t.coltab >> 16) as u8 + 1, c.uhb);
    a.imm(75, c.ul);
    a.imm(1, c.act);
    a.imm(1, c.need_rows);
    a.rand(t, v);
    a.map(v.rnd, v.cl_gap_h, |r| ((100 + r as usize * 301 / 256) >> 8) as u8);
    a.map(v.rnd, v.cl_gap_l, |r| (100 + r as usize * 301 / 256) as u8);
    a.imm(0, v.cl_since_h);
    a.imm(0, v.cl_since_l);
}

fn emit_clouds(a: &mut Asm, cx: &Cx) {
    let (v, t) = (&cx.v, cx.t);
    let b0 = (t.coltab >> 16) as u8;
    for s in 0..4 {
        let c = v.cloud[s];
        a.when(c.act, nz, |a| {
            a.when(c.ul, z, |a| a.dec(c.uhb));
            a.dec(c.ul);
            a.when(c.uhb, |x| x == b0, |a| a.when(c.ul, |x| x < 30, |a| a.imm(0, c.act)));
        });
    }
    a.inc(v.cl_since_l);
    a.when(v.cl_since_l, z, |a| a.inc(v.cl_since_h));

    // Number of clouds on the stage.
    a.lookup2(t.add, v.cloud[0].act, v.cloud[1].act, v.t0);
    a.lookup2(t.add, v.cloud[2].act, v.cloud[3].act, v.t1);
    a.lookup2(t.add, v.t0, v.t1, v.t0);
    let id = a.uid();
    let done = format!("cloud_done{id}");
    let slots = format!("cloud_slots{id}");
    let more = format!("cloud_more{id}");
    // None: add one. Otherwise add one when the last one moved far enough, at random.
    a.switch(v.t0, |n| (n != 0) as usize, &[&slots, &more]);
    a.label(&more);
    a.lookup2(t.cmp3, v.cl_since_h, v.cl_gap_h, v.t1);
    a.lookup2(t.cmp3, v.cl_since_l, v.cl_gap_l, v.t2);
    a.lookup2(t.comb, v.t1, v.t2, v.t1);
    a.rand(t, v);
    a.map(v.rnd, v.t2, |r| (r < 128) as u8);
    a.map(v.t1, v.t1, |c| (c == 2) as u8);
    a.lookup2(t.and, v.t1, v.t2, v.t1);
    a.switch(v.t1, |f| f as usize, &[&done, &slots]);
    a.label(&slots);
    for s in 0..4 {
        a.when(v.cloud[s].act, z, |a| {
            spawn_cloud(a, cx, s);
            a.jmp(&done);
        });
    }
    a.label(&done);
}

fn emit_play(a: &mut Asm, cx: &Cx) {
    let (v, t) = (&cx.v, cx.t);
    a.call("dino_update");
    a.when(v.d_land, nz, |a| a.imm(0, v.d_land));
    a.when(v.runtime, |x| x != 255, |a| a.inc(v.runtime));

    // Ground scroll.
    a.lookup2(t.carry, v.g_sl, v.spi, v.t0);
    a.lookup2(t.add, v.g_sl, v.spi, v.g_sl);
    a.lookup2(t.add, v.g_sh, v.t0, v.g_sh);
    a.map(v.g_sh, v.g_sh, |x| x & 3);

    emit_clouds(a, cx);

    a.imm(0, v.crashed);
    a.when(v.runtime, |x| x > CLEAR_FRAMES, |a| {
        a.call("obstacles_update");
        a.call("collision");
    });
    a.when(v.crashed, nz, |a| a.jmp("game_over"));

    a.call("speed_tick");
    a.call("score_tick");
    a.call("night_update");
}

fn emit_game_over(a: &mut Asm, cx: &Cx) {
    let (v, t) = (&cx.v, cx.t);
    a.imm(ST_OVER, v.st);
    a.imm(0, v.tm);
    a.imm(DV_CRASH, v.d_var);
    // A ducking dinosaur is drawn standing up, one pixel to the right.
    a.when(v.d_duck, nz, |a| a.inc(v.dx));
    a.imm(cx.snd.hit, v.snd);
    a.imm(1, v.hi_on);
    a.imm(1, v.t1);
    for p in 0..5 {
        a.lookup2(t.cmp3, v.sd[p], v.hi[p], v.t0);
        a.lookup2(t.comb, v.t1, v.t0, v.t1);
    }
    a.when(v.t1, |x| x == 2, |a| {
        for p in 0..5 {
            a.mov(v.sd[p], v.hi[p]);
        }
    });
}

fn emit_over(a: &mut Asm, cx: &Cx) {
    let (v, t) = (&cx.v, cx.t);
    a.when(v.tm, z, |a| a.call_list(cx.ui.over_panel));
    a.when(v.tm, |x| x != 255, |a| a.inc(v.tm));

    // Restart: the jump key released after a delay, or key 1.
    a.map(v.tm, v.t0, |tm| (tm >= RESTART_DELAY) as u8);
    a.lookup2(t.and, v.ev_jr, v.t0, v.t1);
    a.lookup2(t.or, v.t1, v.key_r, v.t1);
    a.when(v.t1, nz, |a| {
        a.call_list(cx.ui.clear_panel);
        a.call("reset_game");
        a.imm(24, v.dx);
        a.imm(GROUND_Y as u8, v.dy);
        a.imm(0, v.dv);
        a.imm(0, v.d_jump);
        a.imm(0, v.d_duck);
        a.imm(0, v.d_sd);
        a.imm(0, v.d_min);
        a.imm(DV_RUN1, v.d_var);
        a.imm(0, v.d_fr);
        a.imm(5, v.d_tim);
        a.imm(0, v.d_land);
        a.imm(cx.snd.press, v.snd);
        a.imm(ST_PLAY, v.st);
        // The page fades back to day.
        a.imm(0, v.night);
        a.imm(0, v.inv_tm);
        a.imm(0, v.inv_sub);
        a.imm(0, v.h100);
        a.map(v.nlvl, v.t0, |l| NIGHT_LEVELS as u8 - l);
        a.lookup1(t.lvl_frame, v.t0, v.nfade);
    });
}

fn emit_score(a: &mut Asm, cx: &Cx) {
    let (v, t) = (&cx.v, cx.t);

    // Speed: +0.001 per frame up to 13.
    a.sub("speed_tick", |a| {
        a.inc(v.spd_fl);
        a.when(v.spd_fl, |x| x == 100, |a| {
            a.imm(0, v.spd_fl);
            a.when(v.spd_t, |x| (x as usize) < SPEED_STEPS - 1, |a| {
                a.inc(v.spd_t);
                set_speeds(a, cx);
            });
        });
    });

    // Distance: the score is the distance * 0.025, accumulated as a 16 bit fraction.
    a.sub("score_tick", |a| {
        a.lookup1(t.sc_lo, v.spd_t, v.t0);
        a.lookup1(t.sc_hi, v.spd_t, v.t1);
        a.lookup2(t.carry, v.acc_lo, v.t0, v.t2);
        a.lookup2(t.add, v.acc_lo, v.t0, v.acc_lo);
        a.lookup2(t.carry, v.acc_hi, v.t1, v.t3);
        a.lookup2(t.add, v.acc_hi, v.t1, v.acc_hi);
        a.lookup2(t.carry, v.acc_hi, v.t2, v.t4);
        a.lookup2(t.add, v.acc_hi, v.t2, v.acc_hi);
        a.lookup2(t.or, v.t3, v.t4, v.t3);
        a.when(v.t3, nz, |a| {
            let inc10 = |x: u8| if x >= 9 { 0 } else { x + 1 };
            a.map(v.sd[4], v.sd[4], inc10);
            a.when(v.sd[4], z, |a| {
                a.map(v.sd[3], v.sd[3], inc10);
                a.when(v.sd[3], z, |a| {
                    a.map(v.sd[2], v.sd[2], inc10);
                    a.when(v.sd[2], z, |a| {
                        a.map(v.sd[1], v.sd[1], inc10);
                        a.when(v.sd[1], z, |a| a.map(v.sd[0], v.sd[0], inc10));
                    });
                });
            });
            // Every 100 points: flash the score and play a sound. Every 700: night.
            a.lookup2(t.or, v.sd[3], v.sd[4], v.t0);
            a.when(v.t0, z, |a| {
                a.inc(v.h100);
                a.when(v.h100, |x| x == 7, |a| {
                    a.imm(0, v.h100);
                    a.when(v.night, z, |a| {
                        a.imm(1, v.night);
                        a.imm(0, v.inv_tm);
                        a.imm(0, v.inv_sub);
                        a.lookup1(t.lvl_frame, v.nlvl, v.nfade);
                        a.map(v.moon.phase, v.moon.phase, |p| if p >= 7 { 1 } else { p + 1 });
                    });
                });
                a.when(v.fl_on, z, |a| {
                    a.imm(1, v.fl_on);
                    a.imm(0, v.fl_tm);
                    a.imm(0, v.fl_it);
                    for p in 0..5 {
                        a.mov(v.sd[p], v.fz[p]);
                    }
                    a.imm(cx.snd.score, v.snd);
                });
            });
        });
    });
}

fn emit_ui(a: &mut Asm, cx: &Cx) {
    let (v, t, ui) = (&cx.v, cx.t, cx.ui);
    a.sub("ui", |a| {
        // The score is hidden while the game area is still opening, and frozen after a crash.
        a.when(v.st, |s| s != ST_OVER, |a| {
            a.map(v.width, v.fl_vis, |w| (w >= 240) as u8);
            a.when(v.fl_on, nz, |a| {
                a.if_else(
                    v.fl_it,
                    |x| x <= 3,
                    |a| {
                        a.inc(v.fl_tm);
                        a.when(v.fl_tm, |x| x < 15, |a| a.imm(0, v.fl_vis));
                        a.when(v.fl_tm, |x| x > 30, |a| {
                            a.imm(0, v.fl_tm);
                            a.inc(v.fl_it);
                        });
                    },
                    |a| {
                        a.imm(0, v.fl_on);
                        a.imm(0, v.fl_it);
                        a.imm(0, v.fl_tm);
                    },
                );
            });
            a.when(v.fl_on, z, |a| {
                for p in 0..5 {
                    a.mov(v.sd[p], v.fz[p]);
                }
            });
        });
        for p in 0..5 {
            a.lookup2(t.sel, v.fl_vis, v.fz[p], v.t0);
            a.lookup2(t.sub, v.t0, v.shown[p], v.t1);
            a.when(v.t1, nz, |a| {
                a.call_dispatch(&ui.digit[p], v.t0);
                a.mov(v.t0, v.shown[p]);
            });
        }
        a.when(v.hi_on, nz, |a| {
            a.when(v.hi_lbl, z, |a| {
                a.call_list(ui.hi_label);
                a.imm(1, v.hi_lbl);
            });
            for p in 0..5 {
                a.lookup2(t.sub, v.hi[p], v.hshown[p], v.t1);
                a.when(v.t1, nz, |a| {
                    a.call_dispatch(&ui.hdigit[p], v.hi[p]);
                    a.mov(v.hi[p], v.hshown[p]);
                });
            }
        });
    });
}

/// A new inversion level (in `t0`): switch the palette, repaint, show or hide moon and stars.
fn apply_level(a: &mut Asm, cx: &Cx) {
    let (v, t) = (&cx.v, cx.t);
    a.mov(v.t0, v.nlvl);
    a.lookup1(t.pal_fg, v.nlvl, v.col_fg);
    a.lookup1(t.pal_bg, v.nlvl, v.col_bg);
    a.lookup1(t.pal_cl, v.nlvl, v.col_cl);
    // The repaint wipes the score: it has to be drawn again.
    for p in 0..5 {
        a.imm(255, v.shown[p]);
        a.imm(255, v.hshown[p]);
    }
    a.imm(0, v.hi_lbl);
    a.imm(3, v.nrep);
    a.map(v.nlvl, v.t1, |l| (l != 0) as u8);
    a.mov(v.t1, v.star[0].act);
    a.mov(v.t1, v.star[1].act);
    a.if_else(
        v.t1,
        nz,
        |a| a.mov(v.moon.phase, v.moon.var),
        |a| {
            a.imm(0, v.moon.var);
            a.call("place_stars");
        },
    );
}

/// Move a 9 bit position one pixel to the left, wrapping to the right edge (`updateXpos`).
fn drift(a: &mut Asm, cx: &Cx, uhb: usize, ul: usize) {
    let b0 = (cx.t.coltab >> 16) as u8;
    a.when(ul, z, |a| a.dec(uhb));
    a.dec(ul);
    // x < -20
    a.when(uhb, |x| x == b0, |a| {
        a.when(ul, |x| x < 55, |a| {
            a.imm(b0 + 1, uhb);
            a.imm(75, ul);
        });
    });
}

fn emit_night(a: &mut Asm, cx: &Cx) {
    let (v, t) = (&cx.v, cx.t);
    let b0 = (t.coltab >> 16) as u8;

    // Two stars at random places, one in each half of the sky.
    a.sub("place_stars", |a| {
        for (i, s) in v.star.iter().enumerate() {
            let x = move |r: u8| 128 * i + r as usize * 129 / 256 + 75;
            a.rand(t, v);
            a.map(v.rnd, s.row, |r| (Y0 + r as usize * 71 / 256) as u8);
            a.rand(t, v);
            a.map(v.rnd, s.ul, move |r| x(r) as u8);
            a.map(v.rnd, s.uhb, move |r| b0 + (x(r) / 256) as u8);
            a.imm(1, s.need_rows);
        }
    });

    a.sub("night_update", |a| {
        a.when(v.night, nz, |a| {
            a.inc(v.inv_sub);
            a.when(v.inv_sub, |x| x == 4, |a| {
                a.imm(0, v.inv_sub);
                a.inc(v.inv_tm);
                // 12 seconds later the day comes back.
                a.when(v.inv_tm, |x| x == NIGHT_TICKS, |a| {
                    a.imm(0, v.night);
                    a.map(v.nlvl, v.t0, |l| NIGHT_LEVELS as u8 - l);
                    a.lookup1(t.lvl_frame, v.t0, v.nfade);
                });
            });
        });
        a.when(v.nfade, |x| x < NIGHT_FADE_FRAMES as u8, |a| a.inc(v.nfade));
        a.lookup2(t.lvl, v.night, v.nfade, v.t0);
        a.lookup2(t.sub, v.t0, v.nlvl, v.t1);
        a.when(v.t1, nz, |a| apply_level(a, cx));

        // The moon drifts 0.25 pixels and the stars 0.3 pixels per frame.
        a.when(v.nlvl, nz, |a| {
            a.inc(v.moon.c);
            a.when(v.moon.c, |x| x == 4, |a| {
                a.imm(0, v.moon.c);
                drift(a, cx, v.moon.uhb, v.moon.ul);
            });
            a.inc(v.star_c);
            a.map(v.star_c, v.t0, |c| matches!(c, 4 | 7 | 10) as u8);
            a.when(v.star_c, |x| x == 10, |a| a.imm(0, v.star_c));
            a.when(v.t0, nz, |a| {
                for s in v.star {
                    drift(a, cx, s.uhb, s.ul);
                }
            });
        });
    });
}
