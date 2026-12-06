/*
 * Snake ROM for BytePusher VM
 *
 * A fully playable Snake game with a title screen, a game over screen and
 * sound effects.
 *
 * Controls (BytePusher hex keypad, keyboard keys in parentheses):
 * - Up:    2 or 5  (2 / W)
 * - Left:  4 or 7  (Q / A)
 * - Right: 6 or 9  (E / D)
 * - Down:  8       (S)
 * - Any key starts the game from the title / game over screens
 *
 * Technical details:
 * - 256x256 display, 32x32 grid of 8x8 pixel cells (border cells are walls)
 * - The playfield is updated incrementally: only changed cells are redrawn
 *   by a self-modifying blit routine (the VM has no registers or conditionals)
 * - Conditional branches are done with lookup tables that patch the low byte
 *   of a jump address pointing into a page of trampoline jumps
 * - Screen pages: 1 = playfield, 2/3 = title (blinking prompt), 4/5 = game over
 * - Sound effects (start jingle, eating blip, game over crash and descending
 *   tone) are chains of 256-sample audio banks. The audio register selects
 *   the bank to play; every frame the current bank number is copied to it and
 *   advanced through a "next bank" table (0 = silence)
 *
 * The program is assembled in two passes to resolve forward labels.
 */

use rustedbytes_bytepusher_rombuilder::rom_builder::{
    AUDIO_REGISTER_ADDR, KEYBOARD_REGISTER_ADDR, RomBuilder, SCREEN_REGISTER_ADDR,
};
use std::collections::HashMap;

// Memory layout
const KERNEL_START: usize = 0x000100; // id table (0x100), inc table (0x200), dec table (0x300)
const DEC_TABLE: usize = 0x000300;
const PROGRAM_START: usize = 0x000400;
// Audio bank n lives at AUDIO_START + n * 256; the register high byte stays fixed
const AUDIO_START: usize = 0x100000;

const PAGE_PLAY: usize = 0x010000;
const PAGE_TITLE: usize = 0x020000;
const PAGE_TITLE_BLINK: usize = 0x030000;
const PAGE_OVER: usize = 0x040000;
const PAGE_OVER_BLINK: usize = 0x050000;

// Tables indexed as (high byte fixed, middle byte = selector, low byte = index)
const XD_TABLE: usize = 0x060000;
const YD_TABLE: usize = 0x070000;
const KEYS1_TABLE: usize = 0x080000;
const KEYS0_TABLE: usize = 0x090000;
const FILT_TABLE: usize = 0x0A0000;
const GRID: usize = 0x0B0000; // grid[y][x] at GRID + y * 256 + x
const SPRITES: usize = 0x0C0000; // sprite t at SPRITES + t * 256, 8x8 pixels

// 256-byte tables, only the low byte is patched
const ADDC_TABLE: usize = 0x0E0000; // page c holds v + c
const XR: usize = 0x0E0800; // snake body ring buffer (x)
const YR: usize = 0x0E0900; // snake body ring buffer (y)
const T1: usize = 0x0E0A00;
const T2: usize = 0x0E0B00;
const FXT: usize = 0x0E0C00;
const FYT: usize = 0x0E0D00;
const HEADT: usize = 0x0E0E00;
const MUL8: usize = 0x0E0F00;
const BLINK_T: usize = 0x0E1000;
const BLINK_G: usize = 0x0E1100;
const SND_NEXT: usize = 0x0E1200; // next audio bank to play after bank n
const SWITCH_PAGES: usize = 0x0E2000; // bump allocated switch tables / trampolines

// Variables
const DIR: usize = 0x10; // pending direction
const MDIR: usize = 0x11; // direction used by the last move
const HX: usize = 0x12;
const HY: usize = 0x13;
const NX: usize = 0x14;
const NY: usize = 0x15;
const HP: usize = 0x16; // ring buffer head pointer
const TP: usize = 0x17; // ring buffer tail pointer
const LEN: usize = 0x18;
const CNT: usize = 0x19;
const RX: usize = 0x1A;
const RY: usize = 0x1B;
const FX: usize = 0x1C;
const FY: usize = 0x1D;
const T: usize = 0x1E;
const AX: usize = 0x1F; // draw arguments
const AY: usize = 0x20;
const AT: usize = 0x21;
const TX: usize = 0x22;
const TY: usize = 0x23;
const SND: usize = 0x24; // audio bank to play on the next frame
const XC: usize = 0x30; // xc(c) = 8 * x + c
const YR_V: usize = 0x38; // yr(r) = 8 * y + r

const fn xc(c: usize) -> usize {
    XC + c
}

const fn yr(r: usize) -> usize {
    YR_V + r
}

// Directions
const UP: u8 = 0;
const DOWN: u8 = 1;
const LEFT: u8 = 2;
const RIGHT: u8 = 3;

// Cell types (also sprite pages)
const EMPTY: u8 = 0;
const WALL: u8 = 1;
const BODY: u8 = 2;
const FOOD: u8 = 3;
const HEAD: u8 = 4; // + direction

const GRID_SIZE: usize = 32;
const TICK_FRAMES: u8 = 8;
const MAX_LEN: u8 = 200;
const GAME_OVER_DELAY_FRAMES: usize = 45;

const fn rgb(r: u8, g: u8, b: u8) -> u8 {
    36 * r + 6 * g + b
}

// ---------------------------------------------------------------------------
// Graphics
// ---------------------------------------------------------------------------

type Sprite = [u8; 64];

const BG: u8 = rgb(0, 1, 0);

fn parse_sprite(rows: [&str; 8], palette: &[(char, u8)]) -> Sprite {
    let mut sprite = [0; 64];
    for (r, row) in rows.iter().enumerate() {
        for (c, ch) in row.chars().enumerate() {
            sprite[r * 8 + c] = palette
                .iter()
                .find(|(k, _)| *k == ch)
                .unwrap_or_else(|| panic!("unknown palette char {ch}"))
                .1;
        }
    }
    sprite
}

fn empty_sprite() -> Sprite {
    let mut s = [BG; 64];
    s[3 * 8 + 3] = rgb(0, 2, 0);
    s
}

fn wall_sprite() -> Sprite {
    parse_sprite(
        [
            "bbbmbbbb", "bbbmbbbb", "bbbmbbbb", "mmmmmmmm", "bbbbbbbm", "bbbbbbbm", "bbbbbbbm",
            "mmmmmmmm",
        ],
        &[('b', rgb(3, 1, 0)), ('m', rgb(2, 2, 2))],
    )
}

fn segment_sprite(border: u8, fill: u8, light: u8) -> Sprite {
    parse_sprite(
        [
            "dddddddd", "dffffffd", "dflfffdd", "dffffffd", "dffffffd", "dffffffd", "dffffffd",
            "dddddddd",
        ],
        &[('d', border), ('f', fill), ('l', light)],
    )
}

fn body_sprite() -> Sprite {
    segment_sprite(rgb(0, 2, 0), rgb(0, 4, 0), rgb(2, 5, 2))
}

fn head_sprite(dir: u8) -> Sprite {
    let mut s = segment_sprite(rgb(0, 2, 0), rgb(0, 5, 0), rgb(3, 5, 3));
    let (eyes, pupils): ([(usize, usize); 2], [(usize, usize); 2]) = match dir {
        UP => ([(2, 2), (2, 5)], [(1, 2), (1, 5)]),
        DOWN => ([(5, 2), (5, 5)], [(6, 2), (6, 5)]),
        LEFT => ([(2, 2), (5, 2)], [(2, 1), (5, 1)]),
        _ => ([(2, 5), (5, 5)], [(2, 6), (5, 6)]),
    };
    for (r, c) in eyes {
        s[r * 8 + c] = rgb(5, 5, 5);
    }
    for (r, c) in pupils {
        s[r * 8 + c] = rgb(0, 0, 0);
    }
    s
}

fn food_sprite() -> Sprite {
    parse_sprite(
        [
            "...sll..", "..rrrr..", ".rhrrrr.", ".rhrrrr.", ".rrrrrR.", ".rrrrRR.", "..rrRR..",
            "...RR...",
        ],
        &[
            ('.', BG),
            ('s', rgb(2, 1, 0)),
            ('l', rgb(0, 4, 0)),
            ('r', rgb(5, 0, 0)),
            ('R', rgb(3, 0, 0)),
            ('h', rgb(5, 3, 3)),
        ],
    )
}

fn dead_head_sprite() -> Sprite {
    let mut s = segment_sprite(rgb(1, 1, 1), rgb(3, 3, 3), rgb(4, 4, 4));
    for (r, c) in [
        (2, 1),
        (2, 3),
        (3, 2),
        (4, 1),
        (4, 3),
        (2, 4),
        (2, 6),
        (3, 5),
        (4, 4),
        (4, 6),
    ] {
        s[r * 8 + c] = rgb(5, 0, 0);
    }
    s
}

fn dead_body_sprite() -> Sprite {
    segment_sprite(rgb(1, 1, 1), rgb(3, 3, 3), rgb(4, 4, 4))
}

fn sprites() -> [Sprite; 8] {
    [
        empty_sprite(),
        wall_sprite(),
        body_sprite(),
        food_sprite(),
        head_sprite(UP),
        head_sprite(DOWN),
        head_sprite(LEFT),
        head_sprite(RIGHT),
    ]
}

fn glyph(ch: char) -> [&'static str; 7] {
    match ch {
        'A' => [
            ".###.", "#...#", "#...#", "#####", "#...#", "#...#", "#...#",
        ],
        'E' => [
            "#####", "#....", "#....", "####.", "#....", "#....", "#####",
        ],
        'G' => [
            ".####", "#....", "#....", "#.###", "#...#", "#...#", ".###.",
        ],
        'K' => [
            "#...#", "#..#.", "#.#..", "##...", "#.#..", "#..#.", "#...#",
        ],
        'M' => [
            "#...#", "##.##", "#.#.#", "#.#.#", "#...#", "#...#", "#...#",
        ],
        'N' => [
            "#...#", "##..#", "##..#", "#.#.#", "#..##", "#..##", "#...#",
        ],
        'O' => [
            ".###.", "#...#", "#...#", "#...#", "#...#", "#...#", ".###.",
        ],
        'P' => [
            "####.", "#...#", "#...#", "####.", "#....", "#....", "#....",
        ],
        'R' => [
            "####.", "#...#", "#...#", "####.", "#.#..", "#..#.", "#...#",
        ],
        'S' => [
            ".####", "#....", "#....", ".###.", "....#", "....#", "####.",
        ],
        'V' => [
            "#...#", "#...#", "#...#", "#...#", "#...#", ".#.#.", "..#..",
        ],
        'Y' => [
            "#...#", "#...#", ".#.#.", "..#..", "..#..", "..#..", "..#..",
        ],
        ' ' => ["     "; 7],
        _ => panic!("missing glyph for {ch}"),
    }
}

struct Canvas(Vec<u8>);

impl Canvas {
    fn new() -> Self {
        Canvas(vec![0; 256 * 256])
    }

    fn cell(&mut self, cx: usize, cy: usize, sprite: &Sprite) {
        for r in 0..8 {
            for c in 0..8 {
                self.0[(cy * 8 + r) * 256 + cx * 8 + c] = sprite[r * 8 + c];
            }
        }
    }

    fn field(&mut self, background: &Sprite) {
        let wall = wall_sprite();
        for cy in 0..GRID_SIZE {
            for cx in 0..GRID_SIZE {
                let border = cx == 0 || cy == 0 || cx == GRID_SIZE - 1 || cy == GRID_SIZE - 1;
                self.cell(cx, cy, if border { &wall } else { background });
            }
        }
    }

    fn text(&mut self, s: &str, x: usize, y: usize, scale: usize, color: u8) {
        for (i, ch) in s.chars().enumerate() {
            let rows = glyph(ch);
            for (r, row) in rows.iter().enumerate() {
                for (c, px) in row.chars().enumerate() {
                    if px != '#' {
                        continue;
                    }
                    for dy in 0..scale {
                        for dx in 0..scale {
                            let px_x = x + i * 6 * scale + c * scale + dx;
                            let px_y = y + r * scale + dy;
                            self.0[px_y * 256 + px_x] = color;
                        }
                    }
                }
            }
        }
    }

    fn centered_text(&mut self, s: &str, y: usize, scale: usize, color: u8, shadow: Option<u8>) {
        let width = s.chars().count() * 6 * scale - scale;
        let x = (256 - width) / 2;
        if let Some(shadow) = shadow {
            self.text(s, x + scale / 2 + 1, y + scale / 2 + 1, scale, shadow);
        }
        self.text(s, x, y, scale, color);
    }
}

fn initial_play_page() -> Canvas {
    let mut canvas = Canvas::new();
    canvas.field(&empty_sprite());
    canvas
}

fn title_page(with_prompt: bool) -> Canvas {
    let mut canvas = initial_play_page();
    canvas.centered_text("SNAKE", 36, 6, rgb(5, 5, 0), Some(rgb(3, 0, 0)));

    let body = body_sprite();
    for cx in 7..20 {
        canvas.cell(cx, 15, &body);
    }
    canvas.cell(20, 15, &head_sprite(RIGHT));
    canvas.cell(24, 15, &food_sprite());

    if with_prompt {
        canvas.centered_text("PRESS ANY KEY", 184, 2, rgb(5, 5, 5), None);
    }
    canvas
}

fn game_over_page(with_prompt: bool) -> Canvas {
    let mut canvas = Canvas::new();
    canvas.field(&parse_sprite(["........"; 8], &[('.', rgb(1, 0, 0))]));
    canvas.centered_text("GAME", 30, 6, rgb(5, 2, 0), Some(rgb(0, 0, 0)));
    canvas.centered_text("OVER", 84, 6, rgb(5, 2, 0), Some(rgb(0, 0, 0)));

    let body = dead_body_sprite();
    for cx in 9..19 {
        canvas.cell(cx, 17, &body);
    }
    canvas.cell(19, 17, &dead_head_sprite());

    if with_prompt {
        canvas.centered_text("PRESS ANY KEY", 184, 2, rgb(5, 5, 5), None);
    }
    canvas
}

// ---------------------------------------------------------------------------
// Sound
// ---------------------------------------------------------------------------

const SAMPLE_RATE: f64 = 15360.0; // 256 samples per frame at 60 frames per second

#[derive(Default)]
struct Synth {
    samples: Vec<i8>,
    phase: f64,
    noise: u32,
}

impl Synth {
    // Square wave sliding linearly from `f0` to `f1` with a decaying envelope
    fn tone(&mut self, f0: f64, f1: f64, len: usize, amp: f64) -> &mut Self {
        for i in 0..len {
            let t = i as f64 / len as f64;
            self.phase = (self.phase + (f0 + (f1 - f0) * t) / SAMPLE_RATE).fract();
            let level = amp * (1.0 - 0.5 * t);
            let value = if self.phase < 0.5 { level } else { -level };
            self.samples.push(value as i8);
        }
        self
    }

    fn noise(&mut self, len: usize, amp: f64) -> &mut Self {
        for i in 0..len {
            self.noise = self.noise.wrapping_mul(1664525).wrapping_add(1013904223);
            let level = amp * (1.0 - i as f64 / len as f64);
            let unit = ((self.noise >> 16) & 0xFF) as f64 / 127.5 - 1.0;
            self.samples.push((unit * level) as i8);
        }
        self
    }
}

struct Sounds {
    banks: Vec<[u8; 256]>,
    next: [u8; 256],
    start: u8,
    eat: u8,
    die: u8,
}

fn sounds() -> Sounds {
    let mut sounds = Sounds {
        banks: vec![[0; 256]],
        next: [0; 256],
        start: 0,
        eat: 0,
        die: 0,
    };

    let mut add = |synth: Synth| -> u8 {
        let first = sounds.banks.len();
        for chunk in synth.samples.chunks(256) {
            let mut bank = [0u8; 256];
            for (dst, &s) in bank.iter_mut().zip(chunk) {
                *dst = s as u8;
            }
            sounds.banks.push(bank);
        }
        let last = sounds.banks.len() - 1;
        assert!(last < 256);
        for n in first..last {
            sounds.next[n] = (n + 1) as u8;
        }
        first as u8
    };

    // Rising arpeggio, 2 frames per note
    let mut synth = Synth::default();
    for freq in [523.0, 659.0, 784.0, 1047.0] {
        synth.tone(freq, freq, 512, 40.0);
    }
    let start = add(synth);

    // Short two-note blip
    let mut synth = Synth::default();
    synth
        .tone(988.0, 988.0, 256, 40.0)
        .tone(1319.0, 1319.0, 512, 40.0);
    let eat = add(synth);

    // Crash followed by a descending tone
    let mut synth = Synth::default();
    synth.noise(512, 50.0).tone(440.0, 70.0, 3584, 40.0);
    let die = add(synth);

    sounds.start = start;
    sounds.eat = eat;
    sounds.die = die;
    sounds
}

// ---------------------------------------------------------------------------
// Assembler helpers
// ---------------------------------------------------------------------------

#[derive(Clone, Copy)]
enum Arg {
    Var(usize),
    Imm(u8),
    Set,
}

struct Asm {
    rm: RomBuilder,
    labels: HashMap<String, usize>,
    previous: HashMap<String, usize>,
    switch_tables: HashMap<Vec<u8>, usize>,
    next_page: usize,
    sound_start: u8,
    sound_eat: u8,
    sound_die: u8,
}

impl Asm {
    fn new(previous: HashMap<String, usize>) -> Self {
        let sounds = sounds();
        Asm {
            sound_start: sounds.start,
            sound_eat: sounds.eat,
            sound_die: sounds.die,
            rm: RomBuilder::new(),
            labels: HashMap::new(),
            previous,
            switch_tables: HashMap::new(),
            next_page: SWITCH_PAGES,
        }
    }

    fn pc(&self) -> usize {
        self.rm.get_current_addr()
    }

    fn label(&mut self, name: &str) {
        let pc = self.pc();
        self.labels.insert(name.to_string(), pc);
    }

    fn label_at(&mut self, name: &str, addr: usize) {
        self.labels.insert(name.to_string(), addr);
    }

    fn addr(&self, name: &str) -> usize {
        self.previous.get(name).copied().unwrap_or(0)
    }

    fn id_table(&self) -> usize {
        self.rm.get_id_table_addr().unwrap()
    }

    fn inc_table(&self) -> usize {
        self.rm.get_inc_table_addr().unwrap()
    }

    // Address of a byte that always holds the given value
    fn konst(&self, value: u8) -> usize {
        self.id_table() + value as usize
    }

    fn alloc_page(&mut self) -> usize {
        let page = self.next_page;
        self.next_page += 256;
        page
    }

    fn write_at(&mut self, addr: usize, f: impl FnOnce(&mut RomBuilder)) {
        let saved = self.pc();
        self.rm.org(addr);
        f(&mut self.rm);
        self.rm.org(saved);
    }

    fn jmp(&mut self, label: &str) {
        let target = self.addr(label);
        self.rm.jmp(target);
    }

    fn imm(&mut self, value: u8, dst: usize) {
        self.rm.cpyi(value, dst);
    }

    fn mov(&mut self, src: usize, dst: usize) {
        self.rm.cpy(src, dst);
    }

    // dst = table[idx]
    fn lookup1(&mut self, table: usize, idx: usize, dst: usize) {
        let a = self.pc();
        self.rm.cpy(idx, a + 9 + 2);
        self.rm.bbj(table, dst, a + 18);
    }

    // dst = table[mid][lo]
    fn lookup2(&mut self, table: usize, mid: usize, lo: usize, dst: usize) {
        let a = self.pc();
        self.rm.cpy(mid, a + 18 + 1);
        self.rm.cpy(lo, a + 18 + 2);
        self.rm.bbj(table, dst, a + 27);
    }

    // table[idx] = src
    fn store1(&mut self, src: usize, table: usize, idx: usize) {
        let a = self.pc();
        self.rm.cpy(idx, a + 9 + 5);
        self.rm.bbj(src, table, a + 18);
    }

    // table[mid][lo] = src
    fn store2(&mut self, src: usize, table: usize, mid: usize, lo: usize) {
        let a = self.pc();
        self.rm.cpy(mid, a + 18 + 4);
        self.rm.cpy(lo, a + 18 + 5);
        self.rm.bbj(src, table, a + 27);
    }

    // Jump to targets[select(value)], where value is read from `var`
    fn switch(&mut self, var: usize, select: impl Fn(u8) -> usize, targets: &[&str]) {
        assert!(targets.len() * 9 <= 256);
        let table: Vec<u8> = (0..=255u8).map(|v| (select(v) * 9) as u8).collect();
        let table_addr = match self.switch_tables.get(&table) {
            Some(&addr) => addr,
            None => {
                let addr = self.alloc_page();
                self.write_at(addr, |rm| {
                    rm.db_arr(&table);
                });
                self.switch_tables.insert(table, addr);
                addr
            }
        };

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

    fn set_arg(&mut self, arg: Arg, dst: usize) {
        match arg {
            Arg::Var(src) => self.mov(src, dst),
            Arg::Imm(value) => self.imm(value, dst),
            Arg::Set => {}
        }
    }

    // Draw sprite `t` at grid cell (x, y)
    fn draw(&mut self, x: Arg, y: Arg, t: Arg) {
        self.set_arg(x, AX);
        self.set_arg(y, AY);
        self.set_arg(t, AT);
        let return_addr = self.pc() + 27 + 9;
        let slot = self.addr("draw_slot");
        self.rm.cpyi_addr(return_addr, slot);
        self.jmp("draw");
    }

    fn emit_draw_routine(&mut self) {
        self.label("draw");
        self.lookup1(MUL8, AX, xc(0));
        self.lookup1(MUL8, AY, yr(0));
        for c in 1..8 {
            self.lookup1(ADDC_TABLE + c * 256, xc(0), xc(c));
        }
        for r in 1..8 {
            self.lookup1(ADDC_TABLE + r * 256, yr(0), yr(r));
        }

        for r in 0..8 {
            for c in 0..8 {
                let a = self.pc();
                self.rm.cpy(yr(r), a + 27 + 4);
                self.rm.cpy(xc(c), a + 27 + 5);
                self.rm.cpy(AT, a + 27 + 1);
                self.rm.bbj(SPRITES + r * 8 + c, PAGE_PLAY, a + 36);
            }
        }

        let a = self.pc();
        self.label_at("draw_slot", a + 6);
        self.rm.bbj(0, 0, 0);
    }

    fn emit_remove_tail(&mut self) {
        self.lookup1(XR, TP, TX);
        self.lookup1(YR, TP, TY);
        self.lookup1(self.inc_table(), TP, TP);
        self.store2(self.konst(EMPTY), GRID, TY, TX);
        self.draw(Arg::Var(TX), Arg::Var(TY), Arg::Imm(EMPTY));
    }

    fn emit_spawn_food(&mut self, id: &str) {
        let retry = format!("spawn_{id}");
        let ok = format!("spawn_ok_{id}");
        self.label(&retry);
        self.lookup1(T1, RX, RX);
        self.lookup1(T2, RY, RY);
        self.lookup1(FXT, RX, FX);
        self.lookup1(FYT, RY, FY);
        self.lookup2(GRID, FY, FX, T);
        self.switch(T, |t| (t != 0) as usize, &[&ok, &retry]);
        self.label(&ok);
        self.store2(self.konst(FOOD), GRID, FY, FX);
        self.draw(Arg::Var(FX), Arg::Var(FY), Arg::Imm(FOOD));
    }

    // Wait for the next frame, then queue the current audio bank and advance it
    fn frame(&mut self) {
        self.rm.sync();
        self.mov(SND, AUDIO_REGISTER_ADDR + 1);
        self.lookup1(SND_NEXT, SND, SND);
    }

    fn emit_wait_for_key(&mut self, loop_label: &str, blink_table: usize, start: &str) {
        let k0 = format!("{loop_label}_k0");
        self.label(loop_label);
        self.frame();
        self.lookup1(T1, RX, RX);
        self.lookup1(self.inc_table(), CNT, CNT);
        self.lookup1(blink_table, CNT, SCREEN_REGISTER_ADDR);
        self.switch(
            KEYBOARD_REGISTER_ADDR + 1,
            |v| (v != 0) as usize,
            &[&k0, start],
        );
        self.label(&k0);
        self.switch(
            KEYBOARD_REGISTER_ADDR,
            |v| (v != 0) as usize,
            &[loop_label, start],
        );
    }

    fn emit_data(&mut self) {
        // Kernel tables
        self.rm.org(KERNEL_START);
        self.rm.install_id_table();
        self.rm.install_inc_table();
        self.rm.org(DEC_TABLE);
        for v in 0..=255u8 {
            self.rm.db(v.wrapping_sub(1));
        }

        for d in 0..4u8 {
            let page = d as usize * 256;
            for v in 0..=255u8 {
                let i = v as usize;
                self.rm[XD_TABLE + page + i] = match d {
                    LEFT => v.wrapping_sub(1),
                    RIGHT => v.wrapping_add(1),
                    _ => v,
                };
                self.rm[YD_TABLE + page + i] = match d {
                    UP => v.wrapping_sub(1),
                    DOWN => v.wrapping_add(1),
                    _ => v,
                };
                // Keys 2/5 = up, 4/7 = left, 6 = right (keys 0-7)
                self.rm[KEYS1_TABLE + page + i] = if v & 0x24 != 0 {
                    UP
                } else if v & 0x90 != 0 {
                    LEFT
                } else if v & 0x40 != 0 {
                    RIGHT
                } else {
                    d
                };
                // Keys 8 = down, 9 = right (keys 8-F)
                self.rm[KEYS0_TABLE + page + i] = if v & 0x01 != 0 {
                    DOWN
                } else if v & 0x02 != 0 {
                    RIGHT
                } else {
                    d
                };
                // A 180 degree turn keeps the last moved direction
                self.rm[FILT_TABLE + page + i] = if v == d ^ 1 {
                    d
                } else if v < 4 {
                    v
                } else {
                    d
                };
            }
        }

        for v in 0..=255u8 {
            let i = v as usize;
            for c in 1..8 {
                self.rm[ADDC_TABLE + c * 256 + i] = v.wrapping_add(c as u8);
            }
            self.rm[T1 + i] = v.wrapping_mul(5).wrapping_add(1);
            self.rm[T2 + i] = v.wrapping_mul(13).wrapping_add(7);
            self.rm[FXT + i] = 1 + (i * (GRID_SIZE - 2) / 256) as u8;
            self.rm[FYT + i] = 1 + (i * (GRID_SIZE - 2) / 256) as u8;
            self.rm[HEADT + i] = if v < 4 { HEAD + v } else { 0 };
            self.rm[MUL8 + i] = v.wrapping_mul(8);
            self.rm[BLINK_T + i] = if (v >> 4) & 1 == 0 { 0x02 } else { 0x03 };
            self.rm[BLINK_G + i] = if (v >> 4) & 1 == 0 { 0x04 } else { 0x05 };
        }

        let sounds = sounds();
        for (n, bank) in sounds.banks.iter().enumerate() {
            for (i, &s) in bank.iter().enumerate() {
                self.rm[AUDIO_START + n * 256 + i] = s;
            }
        }
        for (i, &next) in sounds.next.iter().enumerate() {
            self.rm[SND_NEXT + i] = next;
        }

        for (t, sprite) in sprites().iter().enumerate() {
            for (i, &px) in sprite.iter().enumerate() {
                self.rm[SPRITES + t * 256 + i] = px;
            }
        }

        for y in 0..GRID_SIZE {
            for x in 0..GRID_SIZE {
                if x == 0 || y == 0 || x == GRID_SIZE - 1 || y == GRID_SIZE - 1 {
                    self.rm[GRID + y * 256 + x] = WALL;
                }
            }
        }

        for (base, canvas) in [
            (PAGE_PLAY, initial_play_page()),
            (PAGE_TITLE, title_page(true)),
            (PAGE_TITLE_BLINK, title_page(false)),
            (PAGE_OVER, game_over_page(true)),
            (PAGE_OVER_BLINK, game_over_page(false)),
        ] {
            for (i, &px) in canvas.0.iter().enumerate() {
                self.rm[base + i] = px;
            }
        }
    }

    fn emit_program(&mut self) {
        self.rm.org(PROGRAM_START);

        // Title screen
        self.label("title");
        self.imm(0x02, SCREEN_REGISTER_ADDR);
        self.imm(0, CNT);
        self.emit_wait_for_key("title_loop", BLINK_T, "start_game");

        // New game: snake of length 3 heading right
        self.label("start_game");
        self.imm(RIGHT, DIR);
        self.imm(RIGHT, MDIR);
        self.imm(0, CNT);
        self.imm(0, TP);
        self.imm(3, HP);
        self.imm(3, LEN);
        self.imm(15, HX);
        self.imm(15, HY);
        for i in 0..3u8 {
            self.imm(13 + i, XR + i as usize);
            self.imm(15, YR + i as usize);
            self.imm(BODY, GRID + 15 * 256 + 13 + i as usize);
        }
        self.draw(Arg::Imm(13), Arg::Imm(15), Arg::Imm(BODY));
        self.draw(Arg::Imm(14), Arg::Imm(15), Arg::Imm(BODY));
        self.draw(Arg::Imm(15), Arg::Imm(15), Arg::Imm(HEAD + RIGHT));
        self.imm(self.sound_start, SND);
        self.emit_spawn_food("start");
        self.imm(0x01, SCREEN_REGISTER_ADDR);

        // Main loop: read keys every frame, move the snake every TICK_FRAMES frames
        self.label("game_loop");
        self.frame();
        self.lookup2(KEYS1_TABLE, DIR, KEYBOARD_REGISTER_ADDR + 1, DIR);
        self.lookup2(KEYS0_TABLE, DIR, KEYBOARD_REGISTER_ADDR, DIR);
        self.lookup1(T1, RX, RX);
        self.lookup1(self.inc_table(), CNT, CNT);
        self.switch(CNT, |v| (v == TICK_FRAMES) as usize, &["game_loop", "tick"]);

        self.label("tick");
        self.imm(0, CNT);
        self.lookup1(T2, RY, RY);
        self.lookup2(FILT_TABLE, MDIR, DIR, DIR);
        self.mov(DIR, MDIR);
        self.lookup2(XD_TABLE, DIR, HX, NX);
        self.lookup2(YD_TABLE, DIR, HY, NY);
        self.lookup2(GRID, NY, NX, T);
        self.switch(
            T,
            |t| (t != EMPTY && t != FOOD) as usize,
            &["advance", "game_over"],
        );

        self.label("advance");
        self.draw(Arg::Var(HX), Arg::Var(HY), Arg::Imm(BODY));
        self.mov(NX, HX);
        self.mov(NY, HY);
        self.store2(self.konst(BODY), GRID, HY, HX);
        self.store1(HX, XR, HP);
        self.store1(HY, YR, HP);
        self.lookup1(self.inc_table(), HP, HP);
        self.lookup1(HEADT, DIR, AT);
        self.mov(HX, AX);
        self.mov(HY, AY);
        self.draw(Arg::Set, Arg::Set, Arg::Set);
        self.switch(T, |t| (t == FOOD) as usize, &["move", "eat"]);

        self.label("move");
        self.emit_remove_tail();
        self.jmp("game_loop");

        self.label("eat");
        self.imm(self.sound_eat, SND);
        self.lookup1(self.inc_table(), LEN, LEN);
        self.switch(LEN, |v| (v == MAX_LEN) as usize, &["eat_ok", "game_over"]);
        self.label("eat_ok");
        self.emit_spawn_food("eat");
        self.jmp("game_loop");

        // Game over: show the screen while the playfield is cleaned in the background
        self.label("game_over");
        self.imm(0x05, SCREEN_REGISTER_ADDR);
        self.imm(self.sound_die, SND);
        self.store2(self.konst(EMPTY), GRID, FY, FX);
        self.draw(Arg::Var(FX), Arg::Var(FY), Arg::Imm(EMPTY));

        self.label("clean_loop");
        self.frame();
        self.emit_remove_tail();
        self.lookup1(DEC_TABLE, LEN, LEN);
        self.switch(LEN, |v| (v == 0) as usize, &["clean_loop", "clean_done"]);

        self.label("clean_done");
        for _ in 0..GAME_OVER_DELAY_FRAMES {
            self.frame();
        }
        self.imm(0, CNT);
        self.emit_wait_for_key("over_loop", BLINK_G, "start_game");

        self.emit_draw_routine();
    }
}

fn assemble(previous: HashMap<String, usize>) -> Asm {
    let mut asm = Asm::new(previous);
    asm.rm
        .init_regs(0x0000, PROGRAM_START, PAGE_TITLE, AUDIO_START);
    asm.emit_data();
    asm.emit_program();
    asm
}

fn build() -> RomBuilder {
    let first = assemble(HashMap::new());
    let second = assemble(first.labels.clone());
    assert_eq!(first.labels, second.labels, "label layout must be stable");
    second.rm
}

fn main() {
    let rm = build();
    rm.save_to_file("roms/Snake.BytePusher")
        .expect("Failed to save ROM file");

    println!("Snake ROM created!");
    println!("Controls: 2/5 up, 4/7 left, 6/9 right, 8 down, any key to start");
}

#[cfg(test)]
mod tests {
    use super::*;

    const MEM_SIZE: usize = 16 * 1024 * 1024;

    struct Vm {
        mem: Vec<u8>,
    }

    impl Vm {
        fn new(rm: &RomBuilder) -> Self {
            Vm {
                mem: rm[0..MEM_SIZE].to_vec(),
            }
        }

        fn read24(&self, addr: usize) -> usize {
            ((self.mem[addr] as usize) << 16)
                | ((self.mem[addr + 1] as usize) << 8)
                | self.mem[addr + 2] as usize
        }

        fn frame(&mut self, keys: u16) {
            self.mem[0] = (keys >> 8) as u8;
            self.mem[1] = keys as u8;
            let mut pc = self.read24(2);
            for _ in 0..65536 {
                let source = self.read24(pc);
                let target = self.read24(pc + 3);
                let jump = self.read24(pc + 6);
                self.mem[target] = self.mem[source];
                if jump == pc {
                    break; // spinning until the end of the frame
                }
                pc = jump;
            }
        }

        fn run(&mut self, frames: usize, keys: u16) {
            for _ in 0..frames {
                self.frame(keys);
            }
        }

        fn screen_page(&self) -> usize {
            self.mem[SCREEN_REGISTER_ADDR] as usize
        }

        fn grid(&self, x: usize, y: usize) -> u8 {
            self.mem[GRID + y * 256 + x]
        }

        fn cell_pixels(&self, x: usize, y: usize) -> Sprite {
            let mut s = [0; 64];
            for r in 0..8 {
                for c in 0..8 {
                    s[r * 8 + c] = self.mem[PAGE_PLAY + (y * 8 + r) * 256 + x * 8 + c];
                }
            }
            s
        }

        fn playfield_is_consistent(&self) -> bool {
            let sprites = sprites();
            let head = (self.mem[HX] as usize, self.mem[HY] as usize);
            (0..GRID_SIZE).all(|y| {
                (0..GRID_SIZE).all(|x| {
                    let pixels = self.cell_pixels(x, y);
                    if (x, y) == head {
                        (4..8).any(|t| pixels == sprites[t])
                    } else {
                        pixels == sprites[self.grid(x, y) as usize]
                    }
                })
            })
        }
    }

    const KEY_START: u16 = 0x0001; // key 0
    const KEY_UP: u16 = 0x0004; // key 2
    const KEY_LEFT: u16 = 0x0010; // key 4
    const KEY_RIGHT: u16 = 0x0040; // key 6
    const KEY_DOWN: u16 = 0x0100; // key 8

    #[test]
    fn title_game_over_and_restart_flow() {
        let mut vm = Vm::new(&build());
        let initial_playfield = vm.mem[PAGE_PLAY..PAGE_PLAY + 65536].to_vec();

        vm.run(40, 0);
        assert!(matches!(vm.screen_page(), 2 | 3), "title screen expected");
        assert_eq!(vm.mem[LEN], 0, "game must not start without a key");

        vm.run(2, KEY_START);
        vm.run(1, 0);
        assert_eq!(vm.screen_page(), 1, "playfield expected");
        assert_eq!(vm.mem[LEN], 3);
        assert!(vm.playfield_is_consistent());

        // The snake heads right until it hits the wall
        vm.run(TICK_FRAMES as usize * 3 + 2, 0);
        assert_eq!(vm.mem[HX], 18);
        vm.run(TICK_FRAMES as usize * 14, 0);
        assert!(matches!(vm.screen_page(), 4 | 5), "game over expected");

        // The playfield is restored while the game over screen is shown
        vm.run(120, 0);
        assert_eq!(vm.mem[PAGE_PLAY..PAGE_PLAY + 65536], initial_playfield[..]);

        // Any key restarts once the game over delay elapsed
        vm.run(2, KEY_START);
        vm.run(1, 0);
        assert_eq!(vm.screen_page(), 1);
        assert_eq!(vm.mem[HX], 15);
        assert!(vm.playfield_is_consistent());
    }

    #[test]
    fn plays_sound_effects() {
        let s = sounds();
        assert!(s.banks.iter().skip(1).all(|b| b.iter().any(|&x| x != 0)));
        assert!(s.banks[0].iter().all(|&x| x == 0));

        let mut vm = Vm::new(&build());
        let mut heard = Vec::new();
        let play = |vm: &mut Vm, frames: usize, keys: u16, heard: &mut Vec<u8>| {
            for _ in 0..frames {
                vm.frame(keys);
                assert_eq!(vm.mem[AUDIO_REGISTER_ADDR], (AUDIO_START >> 16) as u8);
                heard.push(vm.mem[AUDIO_REGISTER_ADDR + 1]);
            }
        };

        play(&mut vm, 20, 0, &mut heard);
        assert!(heard.iter().all(|&b| b == 0), "title screen must be silent");

        play(&mut vm, 2, KEY_START, &mut heard);
        play(&mut vm, 20, 0, &mut heard);
        let jingle: Vec<u8> = (s.start..s.eat).collect();
        assert!(
            heard.windows(jingle.len()).any(|w| w == jingle),
            "start jingle expected, heard {heard:?}"
        );
        assert_eq!(*heard.last().unwrap(), 0, "jingle must end in silence");

        // Run into the wall
        heard.clear();
        play(&mut vm, TICK_FRAMES as usize * 20, 0, &mut heard);
        let crash: Vec<u8> = (s.die..s.banks.len() as u8).collect();
        assert!(
            heard.windows(crash.len()).any(|w| w == crash),
            "game over sound expected, heard {heard:?}"
        );
        assert!(!heard.contains(&s.eat));

        // Silence again before the game over screen accepts a key
        play(&mut vm, 120, 0, &mut heard);
        assert_eq!(*heard.last().unwrap(), 0);
    }

    #[test]
    fn turns_and_refuses_reverse() {
        let mut vm = Vm::new(&build());
        vm.run(2, KEY_START);
        vm.run(1, 0);

        // Reversing is ignored
        vm.run(1, KEY_LEFT);
        vm.run(TICK_FRAMES as usize, 0);
        assert_eq!((vm.mem[HX], vm.mem[HY]), (16, 15));

        vm.run(1, KEY_UP);
        vm.run(TICK_FRAMES as usize * 2, 0);
        assert_eq!(vm.mem[HX], 16);
        assert!(vm.mem[HY] < 15);

        vm.run(1, KEY_DOWN);
        vm.run(TICK_FRAMES as usize, 0);
        // Reversing from up to down is refused
        assert!(vm.mem[HY] < 15);
        assert!(vm.playfield_is_consistent());
    }

    #[test]
    fn bot_eats_food_and_keeps_screen_in_sync() {
        let mut vm = Vm::new(&build());
        vm.run(2, KEY_START);

        let mut max_len = 0;
        let mut heard_eat = false;
        let mut games = 0;
        for frame in 0..30000 {
            let playing = vm.screen_page() == 1;
            let keys = if !playing {
                if frame % 7 == 0 { KEY_START } else { 0 }
            } else {
                let (hx, hy) = (vm.mem[HX] as usize, vm.mem[HY] as usize);
                let (fx, fy) = (vm.mem[FX] as usize, vm.mem[FY] as usize);
                let last = vm.mem[MDIR];
                let mut wanted = Vec::new();
                if fx > hx {
                    wanted.push(RIGHT);
                }
                if fx < hx {
                    wanted.push(LEFT);
                }
                if fy > hy {
                    wanted.push(DOWN);
                }
                if fy < hy {
                    wanted.push(UP);
                }
                wanted.extend([UP, RIGHT, DOWN, LEFT]);
                let safe = |d: u8| {
                    let (x, y) = match d {
                        UP => (hx, hy - 1),
                        DOWN => (hx, hy + 1),
                        LEFT => (hx - 1, hy),
                        _ => (hx + 1, hy),
                    };
                    d != last ^ 1 && matches!(vm.grid(x, y), 0 | 3)
                };
                match wanted.into_iter().find(|&d| safe(d)) {
                    Some(UP) => KEY_UP,
                    Some(DOWN) => KEY_DOWN,
                    Some(LEFT) => KEY_LEFT,
                    Some(_) => KEY_RIGHT,
                    None => 0,
                }
            };

            let was_playing = playing;
            vm.frame(keys);
            heard_eat |= vm.mem[AUDIO_REGISTER_ADDR + 1] == sounds().eat;
            if vm.screen_page() == 1 {
                if !was_playing {
                    games += 1;
                }
                max_len = max_len.max(vm.mem[LEN]);
                if frame % 50 == 0 {
                    assert!(
                        vm.playfield_is_consistent(),
                        "screen out of sync at {frame}"
                    );
                }
            }
        }
        assert!(max_len >= 12, "bot only reached length {max_len}");
        assert!(heard_eat, "eating sound never played");
        assert!(games >= 1);
    }
}
