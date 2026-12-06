# rustedbytes-bytepusher-rombuilder

BytePusher VM ROM Builder

## Catwalk Video ROM
[![Catwalk](screenshot_0001.png)](roms/Catwalk.BytePusher)

## Evy Image ROM
[![Catwalk](screenshot_0002.png)](roms/Random.EvyPusher)

## Random Image ROM
[![Random](screenshot_0003.png)](roms/Random.BytePusher)

## Lenna Image ROM
[![Random](screenshot_0004.png)](roms/Lenna.BytePusher)

## Animated Random Noise ROM
[![Animated Noise](screenshot_0005.png)](roms/AnimatedNoise.BytePusher)

This ROM demonstrates animated random noise patterns. The screen updates continuously with pseudo-random patterns across 4 different frames. The animation loops at approximately 3.75 FPS (4 sync operations per frame).

## T-Runner ROM
[![T-Runner](screenshot_0006.png)](roms/TRunner.BytePusher)

This ROM demonstrates the T-Runner game concept, inspired by Chrome's dinosaur game. The animation shows a running character with obstacles moving from right to left. This is an animated demo with 8 frames showing the scrolling gameplay concept.

## Snake ROM
[![Snake title](screenshot_0007.png)](roms/Snake.BytePusher)
[![Snake gameplay](screenshot_0008.png)](roms/Snake.BytePusher)
[![Snake game over](screenshot_0009.png)](roms/Snake.BytePusher)

A fully playable Snake game with a title screen and a game over screen, built with `cargo run --bin rom-snake`.

- Any key starts the game from the title and game over screens.
- Controls (hex keypad): up `2`/`5`, left `4`/`7`, right `6`/`9`, down `8` (keyboard `2`/`W`, `Q`/`A`, `E`/`D`, `S` on the usual BytePusher mapping).
- The snake moves on a 32x32 grid of 8x8 cells; eating food grows it, hitting a wall or itself ends the game.
- Only changed cells are redrawn, using a self-modifying blit routine and lookup tables for branching.
- Sound effects: a rising jingle when a game starts, a blip when eating food, and a crash plus descending tone on game over (square-wave samples generated at build time).
- Run `cargo test --bin rom-snake` to check the ROM against a small built-in BytePusher VM.
