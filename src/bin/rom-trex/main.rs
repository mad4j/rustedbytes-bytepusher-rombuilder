/*
 * T-Rex runner ROM for BytePusher VM
 *
 * A port of the Chrome offline dinosaur game ("T-Rex runner"). The graphics are cut from the
 * original sprite sheet and the game logic (jump physics, obstacle generation, speed, scoring,
 * collision boxes, game over, restart and night mode) follows the original source code.
 *
 * Controls (BytePusher hex keypad, keyboard keys in parentheses):
 * - Jump:  0, 2 or 5 (X, 2, W)
 * - Duck / fast drop: 8 (S)
 * - Restart after a crash: release a jump key (after 1.2 s), or press 1
 *
 * Source layout:
 * - asm.rs      macro assembler: indexed loads, branches, calls through self-modifying code
 * - sprites.rs  sprites cut from the sprite sheet
 * - engine.rs   sprite lists: one copy instruction per pixel, erased by running them again
 * - render.rs   the frame: erase everything, draw everything back to front
 * - model.rs    the game rules in plain Rust, used to build the lookup tables and in the tests
 * - tables.rs   lookup tables (arithmetic, collisions, gaps, speed, night palette)
 * - game.rs, world.rs, ui.rs, sound.rs   the program itself
 *
 * The program is assembled in two passes to resolve forward labels.
 */

mod asm;
mod engine;
mod game;
mod layout;
mod model;
mod ops;
mod render;
mod sound;
mod sprites;
mod tables;
mod ui;
mod vars;
mod world;

#[cfg(test)]
mod tests;

use asm::Asm;
use layout::*;
use rustedbytes_bytepusher_rombuilder::rom_builder::RomBuilder;
use std::collections::HashMap;

fn assemble(previous: HashMap<String, usize>) -> Asm {
    let mut a = Asm::new(previous);
    a.org(0);
    a.rm.init_regs(0x0000, PROGRAM_START, SCREEN, AUDIO_START);
    game::emit(&mut a);
    a
}

pub fn build_labeled() -> (RomBuilder, HashMap<String, usize>) {
    let first = assemble(HashMap::new());
    let second = assemble(first.labels.clone());
    assert_eq!(first.labels, second.labels, "label layout must be stable");
    (second.rm, second.labels)
}

pub fn build() -> RomBuilder {
    build_labeled().0
}

fn main() {
    let rm = build();
    rm.save_to_file("roms/TRex.BytePusher")
        .expect("Failed to save ROM file");

    println!("T-Rex ROM created!");
    println!("Controls: 0/2/5 jump, 8 duck");
}
