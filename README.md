# rustedbytes-bytepusher-rombuilder

BytePusher VM ROM Builder

## Catwalk Video ROM

[![Catwalk](screenshots/Catwalk.png)](roms/Catwalk.BytePusher)

## Evy Image ROM

[![Evy](screenshots/Evy.png)](roms/Evy.BytePusher)

## Lenna Image ROM

[![Lenna](screenshots/Lenna.png)](roms/Lenna.BytePusher)

## Random Pattern Image ROM

[![Random Pattern](screenshots/RandomPattern.png)](roms/RandomPattern.BytePusher)

## Noise Video ROM

[![Noise](screenshots/Noise.png)](roms/Noise.BytePusher)

## Animated Random Noise ROM

[![Animated Noise](screenshots/AnimatedNoise.png)](roms/AnimatedNoise.BytePusher)

This ROM demonstrates animated random noise patterns. The screen updates continuously with pseudo-random patterns across 4 different frames. The animation loops at approximately 3.75 FPS (4 sync operations per frame).

## Snake ROM

[![Snake](screenshots/Snake.png)](roms/Snake.BytePusher)
A fully playable Snake game with a title screen and a game over screen, built with `cargo run --bin rom-snake`.

- Any key starts the game from the title and game over screens.
- Controls (hex keypad): up `2`/`5`, left `4`/`7`, right `6`/`9`, down `8` (keyboard `2`/`W`, `Q`/`A`, `E`/`D`, `S` on the usual BytePusher mapping).
- The snake moves on a 32x32 grid of 8x8 cells with a plain, uniform background (no visible grid lines or dots); eating food grows it, hitting a wall or itself ends the game.
- Simple flat graphics: plain green snake segments (the head only has eyes) and a plain red ball as food.
- Only changed cells are redrawn, using a self-modifying blit routine and lookup tables for branching.
- Sound effects: a rising jingle when a game starts, a blip when eating food, and a crash plus descending tone on game over (square-wave samples generated at build time).
- Run `cargo test --bin rom-snake` to check the ROM against a small built-in BytePusher VM.

## T-Rex Runner ROM

[![T-Rex Runner](screenshots/TRex.png)](roms/TRex.BytePusher)
[![T-Rex Runner at night](screenshots/TRex-Night.png)](roms/TRex.BytePusher)

A port of the Chrome offline dinosaur game ("T-Rex runner"), built with `cargo run --release --bin rom-trex`. The graphics are cut from the original sprite sheet and the game rules follow the Chromium source code (`components/neterror/resources/dino_game`).

- Controls (hex keypad, keyboard keys in parentheses): jump `0`, `2` or `5` (`X`, `2`, `W`), duck / fall faster `8` (`S`), restart after a crash by releasing a jump key after 1.2 s or with `1`.
- The first jump starts the game: the dinosaur jumps in the 44 pixels wide start area, which opens up after it lands (0.4 s), and obstacles show up after 3 more seconds.
- Jump physics as in `trex.ts`: the initial velocity depends on the speed, releasing the key early ends the climb (short hop), `8` in the air makes the dinosaur fall 3 times faster, and `8` on the ground ducks (low sprite and low hit box).
- The canvas of the original is 600 pixels wide; the BytePusher screen is 256 pixels wide, so the game behaves as the original does on a narrow screen: it starts at 3.07 pixels per frame (`6 * 256 / 600 * 1.2`) and speeds up by 0.001 per frame up to 13.
- Small and large cacti (groups of up to 3 from speed 4 and 7), pterodactyls from speed 8.5 at three heights with a wing animation, clouds, scrolling ground with bumps, random gaps between obstacles (`min = width * speed + minGap * 0.6`, up to 1.5 times that), never 3 obstacles of the same kind in a row.
- Collisions use the original two-step box test (outer box, then the detailed boxes), pre-computed at build time into lookup tables.
- Score (distance * 0.025) with the `HI` score, flashing and a sound every 100 points, "game over" panel with the reload icon, and a blinking dinosaur on the start screen.
- Night mode every 700 points: the page is inverted with a 1.5 s fade (in 5 gray steps), with a moon that changes phase and stars, for 12 s.
- Sound effects synthesised at build time: jump, crash and the 100 points chime.
- How it fits in the VM: every frame all moving objects are erased (each sprite is a list of one copy instruction per pixel whose screen address is patched before running, so running it again with the background colour erases it) and redrawn back to front, which gives the transparency of the original sprites. Sprites are clipped at the screen edges by lookup tables, and arithmetic, physics, random numbers, collisions and the night fade are all lookup tables. The busiest frame needs about 50000 of the 65536 instructions available.
- Run `cargo test --release --bin rom-trex` to check the ROM against a built-in BytePusher VM: jump physics against the original formulas, a player that looks ahead with the original collision rules, and a comparison of the screen with an independent drawing of the game state (set `TREX_OUT` to a directory to also save screenshots).
- The sprite sheet comes from the Chromium project and is used under its BSD license, see [resources/images/chromium-offline-sprite-LICENSE.txt](resources/images/chromium-offline-sprite-LICENSE.txt).
