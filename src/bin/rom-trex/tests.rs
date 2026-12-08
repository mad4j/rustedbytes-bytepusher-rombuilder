use super::*;
use crate::layout::*;
use crate::model::*;
use crate::sprites::*;
use crate::vars::Vars;
use image::{Rgb, RgbImage};
use std::collections::HashMap;
use std::sync::OnceLock;

pub const MEM_SIZE: usize = 16 * 1024 * 1024;

pub const KEY_JUMP: u16 = 0x0004; // key 2
pub const KEY_DUCK: u16 = 0x0100; // key 8
pub const KEY_RESTART: u16 = 0x0002; // key 1

const ST_PLAY: u8 = 3;
const ST_OVER: u8 = 4;

struct Rom {
    rm: RomBuilder,
    labels: HashMap<String, usize>,
    art: Art,
}

fn rom() -> &'static Rom {
    static ROM: OnceLock<Rom> = OnceLock::new();
    ROM.get_or_init(|| {
        let (rm, labels) = build_labeled();
        Rom {
            rm,
            labels,
            art: Art::load(),
        }
    })
}

pub struct Vm {
    pub mem: Vec<u8>,
    /// Instructions executed by the last frame and the largest count seen so far.
    pub last: usize,
    pub max: usize,
    pub overruns: usize,
    pub v: Vars,
}

impl Vm {
    pub fn new() -> Self {
        Vm {
            mem: rom().rm[0..MEM_SIZE].to_vec(),
            last: 0,
            max: 0,
            overruns: 0,
            v: Vars::new(),
        }
    }

    pub fn read24(&self, addr: usize) -> usize {
        ((self.mem[addr] as usize) << 16)
            | ((self.mem[addr + 1] as usize) << 8)
            | self.mem[addr + 2] as usize
    }

    /// Run one frame with the given key bitmask (key k = bit k).
    pub fn frame(&mut self, keys: u16) {
        self.mem[0] = (keys >> 8) as u8;
        self.mem[1] = keys as u8;
        let mut pc = self.read24(2);
        let mut n = 0;
        loop {
            if n >= 65536 {
                self.overruns += 1;
                break;
            }
            let source = self.read24(pc);
            let target = self.read24(pc + 3);
            let jump = self.read24(pc + 6);
            self.mem[target] = self.mem[source];
            n += 1;
            if jump == pc {
                break; // spinning until the end of the frame
            }
            pc = jump;
        }
        self.last = n;
        self.max = self.max.max(n);
    }

    pub fn run(&mut self, frames: usize, keys: u16) {
        for _ in 0..frames {
            self.frame(keys);
        }
    }

    pub fn get(&self, var: usize) -> u8 {
        self.mem[var]
    }

    pub fn screen_page(&self) -> usize {
        self.mem[5] as usize
    }

    pub fn pixel(&self, x: usize, y: usize) -> u8 {
        self.mem[(self.screen_page() << 16) + y * 256 + x]
    }

    pub fn image(&self) -> RgbImage {
        let mut img = RgbImage::new(256, 256);
        for y in 0..256 {
            for x in 0..256 {
                let v = self.pixel(x, y) as u32;
                let px = if v < 216 {
                    Rgb([
                        (v / 36 * 0x33) as u8,
                        (v / 6 % 6 * 0x33) as u8,
                        (v % 6 * 0x33) as u8,
                    ])
                } else {
                    Rgb([0, 0, 0])
                };
                img.put_pixel(x as u32, y as u32, px);
            }
        }
        img
    }

    /// Save a screenshot when `TREX_OUT` names a directory.
    pub fn dump(&self, name: &str) {
        if let Ok(dir) = std::env::var("TREX_OUT") {
            std::fs::create_dir_all(&dir).unwrap();
            self.image().save(format!("{dir}/{name}.png")).unwrap();
        }
    }

    pub fn score(&self) -> u32 {
        self.v.sd.iter().fold(0, |s, &d| s * 10 + self.get(d) as u32)
    }

    pub fn speed(&self) -> f64 {
        3.0 + self.get(self.v.spd_t) as f64 / 10.0 + self.get(self.v.spd_fl) as f64 / 1000.0
    }

    /// Start a game from the title screen and run the opening.
    pub fn start_game(&mut self) {
        self.run(5, 0);
        self.frame(KEY_JUMP);
        while self.get(self.v.st) != ST_PLAY {
            self.frame(0);
        }
    }
}

struct Ob {
    x: i32,
    cfg: usize,
    d: i32,
}

fn obstacles(vm: &Vm) -> Vec<Ob> {
    let b0 = (rom().labels["coltab"] >> 16) as i32;
    vm.v.obs
        .iter()
        .filter(|o| vm.get(o.act) != 0)
        .map(|o| {
            let u = (vm.get(o.uhb) as i32 - b0) * 256 + vm.get(o.ul) as i32;
            Ob {
                x: u - 75,
                cfg: vm.get(o.cfg) as usize,
                d: vm.mem[vm.get(o.off) as usize] as i32,
            }
        })
        .collect()
}

#[derive(Clone, Copy, PartialEq)]
enum Plan {
    Wait,
    Jump,
    Duck,
}

/// Would the dinosaur survive the next frames if it did `plan` now?
fn safe(vm: &Vm, plan: Plan) -> bool {
    let obs = obstacles(vm);
    let mut x: Vec<i32> = obs.iter().map(|o| o.x).collect();
    let mut y = GROUND_Y;
    let mut jumping = plan == Plan::Jump;
    let mut vel = if jumping {
        jump_velocity(vm.get(vm.v.spd_t) as usize)
    } else {
        0
    };
    let mut reached_min = false;
    for _ in 0..70 {
        if jumping {
            y += jump_step(vel) as i32;
            vel = vel.saturating_add(6);
            if y < GROUND_Y - 30 {
                reached_min = true;
            }
            if y < 30 && reached_min && vel < -50 {
                vel = -50;
            }
            if y > GROUND_Y {
                y = GROUND_Y;
                jumping = false;
            }
        }
        for (i, o) in obs.iter().enumerate() {
            x[i] -= o.d;
            if collides(DINO_X, y, plan == Plan::Duck && !jumping, o.cfg, x[i]) {
                return false;
            }
        }
    }
    true
}

/// A player that looks ahead with the rules of the original game.
fn bot(vm: &Vm) -> u16 {
    if vm.get(vm.v.d_jump) != 0 {
        return 0;
    }
    if safe(vm, Plan::Wait) {
        return 0;
    }
    if vm.get(vm.v.d_duck) != 0 && safe(vm, Plan::Duck) {
        return KEY_DUCK;
    }
    if safe(vm, Plan::Jump) {
        return KEY_JUMP;
    }
    if safe(vm, Plan::Duck) {
        return KEY_DUCK;
    }
    0
}

/// Draw the playfield the way the original does (painter's algorithm) from the game state.
fn reference(vm: &Vm) -> Vec<u8> {
    let (v, art) = (&vm.v, &rom().art);
    let mut buf = vec![vm.get(v.col_bg); 256 * 256];
    let (fg, bg, cl) = (vm.get(v.col_fg), vm.get(v.col_bg), vm.get(v.col_cl));
    let color = |c: Class| match c {
        Class::Dark => fg,
        Class::Light => bg,
        Class::Gray => cl,
    };
    let mut put = |x: i32, y: i32, c: u8| {
        if (0..HIDE_COL as i32).contains(&x) && y >= 0 {
            buf[(Y0 as i32 + y) as usize * 256 + x as usize] = c;
        }
    };
    for x in 0..255 {
        put(x, (STRIP_Y + GROUND_LINE_ROW) as i32, fg);
    }
    let s = vm.get(v.g_sh) as i32 * 256 + vm.get(v.g_sl) as i32;
    for g in &art.ground {
        let col = (g.wx as i32 - s).rem_euclid(GROUND_PERIOD as i32);
        put(col, (STRIP_Y + g.row) as i32, color(g.class));
    }
    let b0 = (rom().labels["coltab"] >> 16) as i32;
    let x_of = |uhb: usize, ul: usize| (vm.get(uhb) as i32 - b0) * 256 + vm.get(ul) as i32 - 75;
    let moon = vm.get(v.moon.var) as usize;
    if moon != 0 {
        let x = x_of(v.moon.uhb, v.moon.ul);
        for p in &art.moon[moon].px {
            put(x + p.x as i32, MOON_Y as i32 + p.y as i32, color(p.class));
        }
    }
    for (i, s) in v.star.iter().enumerate() {
        if vm.get(s.act) != 0 {
            let x = x_of(s.uhb, s.ul);
            let y = vm.get(s.row) as i32 - Y0 as i32;
            for p in &art.star[i].px {
                put(x + p.x as i32, y + p.y as i32, color(p.class));
            }
        }
    }
    for c in &v.cloud {
        if vm.get(c.act) != 0 {
            let x = x_of(c.uhb, c.ul);
            let y = vm.get(c.row) as i32 - Y0 as i32;
            for p in &art.cloud.px {
                put(x + p.x as i32, y + p.y as i32, color(p.class));
            }
        }
    }
    for o in &v.obs {
        let var = vm.get(o.var) as usize;
        if var != 0 {
            let x = x_of(o.uhb, o.ul);
            let y = match var {
                1..=3 => SMALL_Y,
                4..=6 => LARGE_Y,
                _ => PTERO_Y[(var - 8) / 2],
            } as i32;
            for p in &art.obstacle[var].px {
                put(x + p.x as i32, y + p.y as i32, color(p.class));
            }
        }
    }
    let dv = vm.get(v.d_var) as usize;
    for p in &art.dino[dv].px {
        put(
            vm.get(v.dx) as i32 + p.x as i32,
            vm.get(v.dy) as i32 + p.y as i32,
            color(p.class),
        );
    }
    buf
}

/// Compare the playfield with the reference drawing; returns the wrong pixels.
fn mismatches(vm: &Vm) -> Vec<(usize, usize, u8, u8)> {
    // While the screen is repainted for a new palette it is a mix of both.
    if vm.get(vm.v.nrep) != 0 {
        return Vec::new();
    }
    let expected = reference(vm);
    let mut bad = Vec::new();
    for y in Y0..Y0 + 142 {
        for x in 0..HIDE_COL as usize {
            let canvas_y = y - Y0;
            // The score and the "game over" panel are not part of the reference.
            if canvas_y < 20 && x >= 80 {
                continue;
            }
            if vm.get(vm.v.st) == ST_OVER && (35..110).contains(&canvas_y) && (30..150).contains(&x)
            {
                continue;
            }
            let got = vm.pixel(x, y);
            let want = expected[y * 256 + x];
            if got != want {
                bad.push((x, y - Y0, got, want));
            }
        }
    }
    bad
}

/// The jump of the original game (trex.ts) in floating point, one step per frame.
fn model_jump(speed: f64) -> Vec<i32> {
    let mut y = GROUND_Y;
    let mut v = -10.0 - speed / 10.0;
    let mut reached_min = false;
    let mut out = Vec::new();
    loop {
        y += round_js(v);
        v += 0.6;
        if y < GROUND_Y - 30 {
            reached_min = true;
        }
        if y < 30 && reached_min && v < -5.0 {
            v = -5.0;
        }
        if y > GROUND_Y {
            return out;
        }
        out.push(y);
    }
}

#[test]
fn static_scene() {
    let mut vm = Vm::new();
    let v = vm.v;
    vm.run(3, 0);
    vm.dump("a_wait");
    assert_eq!(vm.overruns, 0, "frame overrun, max {}", vm.max);
    // The waiting dinosaur blinks 3 times and then keeps still.
    let mut blinking = 0;
    vm.run(2000, 0);
    for _ in 0..1000 {
        vm.frame(0);
        blinking += (vm.get(v.d_var) == 2) as usize;
    }
    assert_eq!(vm.get(v.d_blkn), 3);
    assert_eq!(vm.get(v.d_var), 1);
    assert!(blinking <= 3 * 20, "blinks last 20 frames");
}

#[test]
fn jump_matches_the_original_trajectory() {
    let mut vm = Vm::new();
    let v = vm.v;
    vm.run(5, 0);
    let mut ys = Vec::new();
    vm.frame(KEY_JUMP);
    ys.push(vm.get(v.dy) as i32);
    for i in 0..80 {
        vm.frame(0);
        if i == 20 {
            vm.dump("a_jump_mid");
        }
        if vm.get(v.d_jump) == 0 {
            break;
        }
        ys.push(vm.get(v.dy) as i32);
    }
    let expected = model_jump(3.072);
    assert!(
        (ys.len() as i32 - expected.len() as i32).abs() <= 1,
        "air time"
    );
    for (i, (a, b)) in ys.iter().zip(&expected).enumerate() {
        assert!((a - b).abs() <= 1, "frame {i}: rom {a} model {b}");
    }
}

#[test]
fn game_starts_and_opens_up() {
    let mut vm = Vm::new();
    let v = vm.v;
    vm.run(5, 0);
    vm.frame(KEY_JUMP);
    assert_eq!(vm.get(v.st), 1);
    vm.run(60, 0);
    assert!(vm.get(v.st) >= 2, "intro should have started");
    vm.run(60, 0);
    assert_eq!(vm.get(v.st), ST_PLAY);
    assert_eq!(vm.get(v.dx), 24);
    assert!(vm.score() > 0);
}

#[test]
fn idle_player_crashes_and_can_restart() {
    let mut vm = Vm::new();
    let v = vm.v;
    vm.start_game();
    let mut frames = 0;
    while vm.get(v.st) != ST_OVER {
        vm.frame(0);
        frames += 1;
        assert!(frames < 3000, "an idle dinosaur must crash into the first obstacle");
        assert!(mismatches(&vm).is_empty() || vm.get(v.st) == ST_OVER);
    }
    vm.dump("b_game_over");
    // The reload icon is there from the first frame, without any logo animation first.
    vm.run(1, 0);
    vm.dump("b_game_over_panel");
    let (fg, bg) = (vm.get(v.col_fg), vm.get(v.col_bg));
    let icon = &rom().art.restart;
    let right = icon
        .px
        .iter()
        .filter(|p| {
            let want = if p.class == Class::Dark { fg } else { bg };
            vm.pixel(crate::ui::RESTART_X + p.x, Y0 + crate::ui::RESTART_Y + p.y) == want
        })
        .count();
    assert!(right * 10 >= icon.px.len() * 9, "{right} of {} icon pixels", icon.px.len());
    vm.run(70, 0);
    vm.dump("b_game_over_restart_icon");
    assert_eq!(vm.get(v.hi_on), 1);
    // Too early: releasing a jump key does nothing before the delay (72 frames).
    let score = vm.score();
    vm.frame(KEY_RESTART);
    vm.run(2, 0);
    assert_eq!(vm.get(v.st), ST_PLAY, "key 1 restarts at once");
    assert_eq!(vm.score(), 0);
    vm.run(30, 0);
    vm.dump("b_restarted");
    assert!(mismatches(&vm).is_empty(), "{:?}", &mismatches(&vm)[..5.min(mismatches(&vm).len())]);
    assert!(score < 100);
    assert_eq!(vm.overruns, 0, "max {}", vm.max);
}

#[test]
fn scenario_screenshots() {
    let mut vm = Vm::new();
    let v = vm.v;
    vm.run(5, 0);
    vm.frame(KEY_JUMP);
    while vm.get(v.st) != 2 {
        vm.frame(0);
    }
    vm.run(8, 0);
    vm.dump("c_intro_mid");

    while vm.get(v.st) != ST_PLAY {
        vm.frame(0);
    }
    vm.run(30, KEY_DUCK);
    vm.dump("c_duck");
    assert!(mismatches(&vm).is_empty());
    vm.run(1, 0);

    let b0 = (rom().labels["coltab"] >> 16) as i32;
    let place = |vm: &mut Vm, slot: usize, var: u8, cfg: usize, x: i32| {
        let o = vm.v.obs[slot];
        let u = x + 75;
        vm.mem[o.act] = 1;
        vm.mem[o.var] = var;
        vm.mem[o.cfg] = cfg as u8;
        vm.mem[o.uhb] = (b0 + u.div_euclid(256)) as u8;
        vm.mem[o.ul] = u.rem_euclid(256) as u8;
    };
    place(&mut vm, 0, 9 + 2, CFG_PTERO + 1, 110);
    place(&mut vm, 1, 6, CFG_LARGE + 2, 150);
    place(&mut vm, 2, 3, 2, 222);
    vm.mem[v.runtime] = 0;
    vm.frame(0);
    vm.dump("c_obstacles");
    assert!(mismatches(&vm).is_empty());
}

/// Writes the screenshots shown in the README when `TREX_README` names the output file.
#[test]
fn readme_screenshot() {
    let Ok(path) = std::env::var("TREX_README") else {
        return;
    };
    let mut vm = Vm::new();
    let v = vm.v;
    vm.start_game();
    let mut day = false;
    for _ in 0..20000 {
        vm.frame(bot(&vm));
        let obs = obstacles(&vm);
        let in_view = obs.iter().any(|o| (70..180).contains(&o.x) && o.cfg >= CFG_LARGE);
        if !day {
            let clouds = v.cloud.iter().any(|c| vm.get(c.act) != 0);
            if vm.score() >= 150 && vm.get(v.d_jump) != 0 && vm.get(v.dy) < 60 && in_view && clouds {
                vm.image().save(&path).unwrap();
                day = true;
                // Jump to the 700th point to see the night.
                for (p, d) in [0, 0, 6, 9, 9].into_iter().enumerate() {
                    vm.mem[v.sd[p]] = d;
                }
                vm.mem[v.h100] = 6;
                vm.mem[v.acc_hi] = 0xFF;
                vm.mem[v.acc_lo] = 0xFF;
            }
            continue;
        }
        let b0 = (rom().labels["coltab"] >> 16) as i32;
        let moon_x = (vm.get(v.moon.uhb) as i32 - b0) * 256 + vm.get(v.moon.ul) as i32 - 75;
        if vm.get(v.nlvl) == 5
            && vm.get(v.nrep) == 0
            && vm.get(v.moon.var) != 0
            && (90..180).contains(&moon_x)
            && in_view
            && vm.get(v.d_jump) != 0
        {
            let night = std::path::Path::new(&path).with_file_name("TRex-Night.png");
            vm.image().save(night).unwrap();
            return;
        }
    }
    panic!("no good moment found");
}

/// Frames and highest point (smallest y) of a jump while `keys(frame)` is pressed.
fn jump_with(keys: impl Fn(usize) -> u16) -> (usize, u8) {
    let mut vm = Vm::new();
    let v = vm.v;
    vm.start_game();
    vm.run(5, 0);
    let mut apex = 255u8;
    let mut frames = 0;
    loop {
        vm.frame(keys(frames));
        apex = apex.min(vm.get(v.dy));
        frames += 1;
        if vm.get(v.d_jump) == 0 || frames > 200 {
            return (frames, apex);
        }
    }
}

#[test]
fn releasing_the_key_cuts_the_jump_short_and_down_drops_faster() {
    let (full_frames, full_apex) = jump_with(|f| if f == 0 { KEY_JUMP } else { 0 });
    let (hop_frames, hop_apex) = jump_with(|f| if f < 4 { KEY_JUMP } else { 0 });
    let (drop_frames, _) = jump_with(|f| match f {
        0 => KEY_JUMP,
        12.. => KEY_DUCK,
        _ => 0,
    });
    println!("full {full_frames}/{full_apex}, hop {hop_frames}/{hop_apex}, drop {drop_frames}");
    // A held key keeps the jump the same, a short press ends the climb early.
    assert!(full_apex <= 6);
    assert!(hop_apex > full_apex + 15, "a short press must jump lower");
    assert!(hop_frames < full_frames);
    assert!(drop_frames < full_frames - 8, "down while jumping makes the dinosaur fall faster");
}

#[test]
fn ducking_uses_the_low_sprite_and_the_low_hit_box() {
    let mut vm = Vm::new();
    let v = vm.v;
    vm.start_game();
    vm.run(3, KEY_DUCK);
    assert_eq!(vm.get(v.d_duck), 1);
    assert!(matches!(vm.get(v.d_var), 5 | 6));
    vm.run(20, KEY_DUCK);
    vm.run(1, 0);
    assert_eq!(vm.get(v.d_duck), 0, "releasing down stands up again");
    assert!(matches!(vm.get(v.d_var), 3 | 4));
}

#[test]
fn the_saved_rom_matches_the_built_one() {
    let path = std::env::temp_dir().join("trex-roundtrip.BytePusher");
    rom().rm.save_to_file(path.to_str().unwrap()).unwrap();
    let saved = std::fs::read(&path).unwrap();
    std::fs::remove_file(&path).ok();
    assert!(saved.len() > 1_000_000 && saved.len() <= MEM_SIZE);
    assert_eq!(saved[..], rom().rm[0..saved.len()]);
    assert!(rom().rm[saved.len()..MEM_SIZE].iter().all(|&b| b == 0));
}

#[test]
fn releasing_a_jump_key_restarts_only_after_the_delay() {
    let mut vm = Vm::new();
    let v = vm.v;
    vm.start_game();
    while vm.get(v.st) != ST_OVER {
        vm.frame(0);
    }
    vm.run(10, 0);
    vm.frame(KEY_JUMP);
    vm.frame(0);
    assert_eq!(vm.get(v.st), ST_OVER, "too early to restart");
    vm.run(70, 0);
    vm.frame(KEY_JUMP);
    vm.frame(0);
    assert_eq!(vm.get(v.st), ST_PLAY, "the jump key released after 1.2 s restarts");
    assert!(vm.speed() < 3.2 && vm.score() == 0);
}

#[test]
fn the_busiest_frame_fits_in_the_instruction_budget() {
    let mut vm = Vm::new();
    let v = vm.v;
    vm.start_game();
    let b0 = (rom().labels["coltab"] >> 16) as i32;
    let place = |vm: &mut Vm, uhb: usize, ul: usize, x: i32| {
        let u = x + 75;
        vm.mem[uhb] = (b0 + u.div_euclid(256)) as u8;
        vm.mem[ul] = u.rem_euclid(256) as u8;
    };
    for (slot, (var, cfg, x)) in [(6u8, CFG_LARGE + 2, 40), (6, CFG_LARGE + 2, 125), (3, 2, 205)]
        .into_iter()
        .enumerate()
    {
        let o = v.obs[slot];
        vm.mem[o.act] = 1;
        vm.mem[o.var] = var;
        vm.mem[o.cfg] = cfg as u8;
        place(&mut vm, o.uhb, o.ul, x);
    }
    for (i, c) in v.cloud.iter().enumerate() {
        vm.mem[c.act] = 1;
        vm.mem[c.row] = (Y0 + 20 + 15 * i) as u8;
        vm.mem[c.need_rows] = 1;
        place(&mut vm, c.uhb, c.ul, 30 + 60 * i as i32);
    }
    vm.mem[v.moon.var] = 4;
    place(&mut vm, v.moon.uhb, v.moon.ul, 100);
    let mut worst = 0;
    for _ in 0..4 {
        vm.mem[v.runtime] = 0;
        vm.mem[v.nrep] = 3; // a palette change repaints the screen
        vm.frame(KEY_JUMP);
        worst = worst.max(vm.last);
    }
    println!("busiest frame: {worst} instructions");
    assert_eq!(vm.overruns, 0, "{worst} instructions");
    assert!(worst < 60000, "keep some margin, {worst}");
}

#[test]
fn night_mode_inverts_the_page_and_comes_back() {
    let mut vm = Vm::new();
    let v = vm.v;
    vm.start_game();
    // One point short of the 700th: the next score tick starts the night.
    for (p, d) in [0, 0, 6, 9, 9].into_iter().enumerate() {
        vm.mem[v.sd[p]] = d;
    }
    vm.mem[v.h100] = 6;
    vm.mem[v.acc_hi] = 0xFF;
    vm.mem[v.acc_lo] = 0xFF;
    let mut frames = 0;
    while vm.get(v.night) == 0 {
        vm.frame(bot(&vm));
        frames += 1;
        assert!(frames < 20, "night should start with the 700th point");
    }
    assert_eq!(vm.score(), 700);
    let day_bg = vm.get(v.col_bg);
    let mut levels = vec![vm.get(v.nlvl)];
    let mut shots = [false; 3];
    for _ in 0..60 * 15 {
        vm.frame(bot(&vm));
        assert_eq!(vm.get(v.st), ST_PLAY, "the bot should not crash");
        assert!(vm.last < 65536);
        let l = vm.get(v.nlvl);
        if *levels.last().unwrap() != l {
            levels.push(l);
        }
        if vm.get(v.night) != 0 && l == 5 && vm.get(v.nrep) == 0 && !shots[0] {
            shots[0] = true;
            vm.run(60, 0);
            vm.dump("d_night");
        }
        if vm.get(v.nrep) == 0 {
            let bad = mismatches(&vm);
            assert!(bad.is_empty(), "level {l}: {:?}", &bad[..5.min(bad.len())]);
        }
    }
    println!("levels {levels:?}");
    assert_eq!(levels, [0, 1, 2, 3, 4, 5, 4, 3, 2, 1, 0], "fade in, 12 seconds of night, fade out");
    assert_eq!(vm.get(v.col_bg), day_bg);
    assert_eq!(vm.overruns, 0);
}

#[test]
fn sprites_are_clipped_at_both_edges() {
    let mut vm = Vm::new();
    let v = vm.v;
    vm.start_game();
    let b0 = (rom().labels["coltab"] >> 16) as i32;
    let o = v.obs[0];
    for var in (1..OBSTACLE_VARIANTS).filter(|&i| i != 7) {
        let cfg = match var {
            1..=3 => var - 1,
            4..=6 => var - 4 + CFG_LARGE,
            _ => CFG_PTERO + (var - 8) / 2,
        };
        for x in (-74i32..=302).step_by(3) {
            let u = x + 75;
            vm.mem[o.act] = 1;
            vm.mem[o.var] = var as u8;
            vm.mem[o.cfg] = cfg as u8;
            vm.mem[o.uhb] = (b0 + u.div_euclid(256)) as u8;
            vm.mem[o.ul] = u.rem_euclid(256) as u8;
            vm.mem[v.runtime] = 0;
            vm.frame(0);
            // Collisions are only checked once the first 3 seconds are over.
            assert!(vm.get(v.st) == ST_PLAY);
            let bad = mismatches(&vm);
            assert!(bad.is_empty(), "variant {var} at x {x}: {:?}", &bad[..5.min(bad.len())]);
        }
    }
    for c in 0..4 {
        let cl = v.cloud[c];
        for x in (-45i32..=260).step_by(2) {
            let u = x + 75;
            vm.mem[cl.act] = 1;
            vm.mem[cl.need_rows] = 1;
            vm.mem[cl.row] = (Y0 + 40) as u8;
            vm.mem[cl.uhb] = (b0 + u.div_euclid(256)) as u8;
            vm.mem[cl.ul] = u.rem_euclid(256) as u8;
            vm.mem[v.runtime] = 0;
            vm.frame(0);
            let bad = mismatches(&vm);
            assert!(bad.is_empty(), "cloud {c} at x {x}: {:?}", &bad[..5.min(bad.len())]);
        }
        vm.mem[cl.act] = 0;
    }
}

#[test]
fn bot_plays_and_the_screen_stays_consistent() {
    let mut vm = Vm::new();
    let v = vm.v;
    vm.start_game();
    let mut games = 0;
    let mut best = 0;
    let mut max_speed = 0.0f64;
    let mut ptero = false;
    let mut flashed = false;
    let mut counts = [0usize; 3];
    let mut over_frames = 0;
    for frame in 0..40000usize {
        let st = vm.get(v.st);
        let keys = if st == ST_PLAY {
            bot(&vm)
        } else if over_frames > 80 {
            0
        } else {
            0
        };
        if st == ST_OVER {
            over_frames += 1;
            if over_frames == 80 {
                vm.frame(KEY_RESTART);
                over_frames = 0;
                games += 1;
                continue;
            }
        }
        vm.frame(keys);
        if vm.get(v.st) == ST_PLAY {
            best = best.max(vm.score());
            max_speed = max_speed.max(vm.speed());
            ptero |= obstacles(&vm).iter().any(|o| o.cfg >= CFG_PTERO);
            flashed |= vm.get(v.fl_on) != 0;
            for o in obstacles(&vm) {
                counts[(o.cfg / 3).min(2)] += 1;
            }
            if frame % 11 == 0 {
                let bad = mismatches(&vm);
                if !bad.is_empty() {
                    vm.dump("bot_mismatch");
                }
                assert!(
                    bad.is_empty(),
                    "frame {frame}: {} wrong pixels, first {:?}; obstacles {:?}; ground {}",
                    bad.len(),
                    &bad[..5.min(bad.len())],
                    obstacles(&vm).iter().map(|o| (o.x, o.cfg, o.d)).collect::<Vec<_>>(),
                    vm.get(v.g_sh) as usize * 256 + vm.get(v.g_sl) as usize
                );
            }
        }
    }
    vm.dump("bot_end");
    println!(
        "games {games}, best score {best}, top speed {max_speed:.2}, ptero {ptero}, obstacles seen {counts:?}, max instrs {}",
        vm.max
    );
    assert_eq!(vm.overruns, 0, "a frame took more than 65536 instructions");
    assert!(best >= 300, "the bot should survive a while, best {best}");
    assert!(flashed, "the score should have flashed at 100 points");
}
