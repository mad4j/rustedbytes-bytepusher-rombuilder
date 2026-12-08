//! Sprites cut from the Chromium offline game sprite sheet (1x resolution).
//!
//! The sheet is BSD licensed, see `resources/images/chromium-offline-sprite-LICENSE.txt`.

use image::RgbaImage;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Class {
    /// The dark gray (#535353) of the dinosaur, cacti, text...
    Dark,
    /// The white outline around sprites and the light parts of the restart icon.
    Light,
    /// Clouds, moon and stars.
    Gray,
}

#[derive(Clone, Copy, Debug)]
pub struct Px {
    pub x: usize,
    pub y: usize,
    pub class: Class,
}

/// The opaque pixels of a sprite, in row-major order.
#[derive(Clone, Debug, Default)]
pub struct Spr {
    pub w: usize,
    pub h: usize,
    pub px: Vec<Px>,
}

impl Spr {
    pub fn class_at(&self, x: usize, y: usize) -> Option<Class> {
        self.px.iter().find(|p| p.x == x && p.y == y).map(|p| p.class)
    }
}

pub struct Sheet(RgbaImage);

impl Sheet {
    pub fn load() -> Self {
        let bytes = include_bytes!("../../../resources/images/chromium-offline-sprite-1x.png");
        Sheet(
            image::load_from_memory(bytes)
                .expect("sprite sheet")
                .to_rgba8(),
        )
    }

    pub fn crop(&self, x: u32, y: u32, w: u32, h: u32) -> Spr {
        let mut px = Vec::new();
        for dy in 0..h {
            for dx in 0..w {
                let p = self.0.get_pixel(x + dx, y + dy);
                if p[3] < 128 {
                    continue;
                }
                let class = if p[0] <= 140 {
                    Class::Dark
                } else if p[0] >= 230 {
                    Class::Light
                } else {
                    Class::Gray
                };
                px.push(Px {
                    x: dx as usize,
                    y: dy as usize,
                    class,
                });
            }
        }
        Spr {
            w: w as usize,
            h: h as usize,
            px,
        }
    }
}

// Dinosaur sprite variants: 0 is "not drawn", 1 stands, 2 blinks, 3-4 run (feet alternate),
// 5-6 duck and 7 is the crashed dinosaur. Animation frames are consecutive (`base + frame`).
pub const DV_IDLE: u8 = 1;
pub const DV_BLINK: u8 = 2;
pub const DV_RUN1: u8 = 3;
pub const DV_DUCK1: u8 = 5;
pub const DV_CRASH: u8 = 7;

pub const DINO_H: usize = 47;
pub const DINO_DUCK_W: usize = 59;

/// Obstacle sprite variants: 0 is "not drawn", 1-3 small cacti (one to three together), 4-6 large
/// cacti and 8.. pterodactyls (3 heights, 2 frames each: the frame is bit 0).
pub const OV_SMALL: u8 = 1;
pub const OV_LARGE: u8 = 4;
pub const OV_PTERO: u8 = 8;
pub const OBSTACLE_VARIANTS: usize = 14;

/// Obstacle configurations used by the collision and gap tables: 0..=2 small cacti, 3..=5 large
/// cacti, 6..=8 pterodactyl at 100, 75 and 50.
pub const CFG_LARGE: usize = 3;
pub const CFG_PTERO: usize = 6;
pub const CONFIGS: usize = 9;

pub const PTERO_Y: [usize; 3] = [100, 75, 50];
pub const SMALL_Y: usize = 105;
pub const LARGE_Y: usize = 90;

/// Horizontal offsets of the moon phases in the sprite sheet (`night_mode.ts`).
pub const MOON_PHASES: [u32; 7] = [140, 120, 100, 60, 40, 20, 0];
pub const MOON_Y: usize = 30;

pub struct Art {
    pub dino: Vec<Spr>,
    pub obstacle: Vec<Spr>,
    pub cloud: Spr,
    pub digits: Vec<Spr>,
    pub game_over: Spr,
    pub restart: Spr,
    /// Moon phases (variant 0 is "not drawn") and the two kinds of stars.
    pub moon: Vec<Spr>,
    pub star: [Spr; 2],
    /// Pixels of the repeating ground texture that differ from a plain line.
    pub ground: Vec<GroundPx>,
}

#[derive(Clone, Copy, Debug)]
pub struct GroundPx {
    /// Column in the ground texture (0..GROUND_PERIOD).
    pub wx: usize,
    /// Row inside the 12 rows high ground strip.
    pub row: usize,
    /// `Light` pixels punch holes in the line, `Dark` ones are bumps and specks.
    pub class: Class,
}

pub const GROUND_PERIOD: usize = 1024;
pub const GROUND_LINE_ROW: usize = 6;
pub const STRIP_Y: usize = 127;

impl Art {
    pub fn load() -> Self {
        let sheet = Sheet::load();

        let mut dino = vec![Spr::default()];
        for i in 0..4 {
            dino.push(sheet.crop(848 + 44 * i, 2, 44, 47));
        }
        dino.push(sheet.crop(1112, 2, 59, 47));
        dino.push(sheet.crop(1171, 2, 59, 47));
        dino.push(sheet.crop(848 + 44 * 5, 2, 44, 47));
        assert_eq!(dino.len(), 8);

        let mut obstacle = vec![Spr::default()];
        for (n, x) in [228, 245, 279].into_iter().enumerate() {
            obstacle.push(sheet.crop(x, 2, 17 * (n as u32 + 1), 35));
        }
        for (n, x) in [332, 357, 407].into_iter().enumerate() {
            obstacle.push(sheet.crop(x, 2, 25 * (n as u32 + 1), 50));
        }
        // Variant 7 is unused so that the two frames of a pterodactyl differ only in bit 0.
        obstacle.push(Spr::default());
        for _ in 0..3 {
            obstacle.push(sheet.crop(134, 2, 46, 40));
            obstacle.push(sheet.crop(180, 2, 46, 40));
        }
        assert_eq!(obstacle.len(), OBSTACLE_VARIANTS);

        let digits = (0..12).map(|i| sheet.crop(655 + 10 * i, 2, 10, 13)).collect();
        // The last of the 8 frames of the restart button: the reload icon.
        let restart = sheet.crop(2 + 36 * 7, 68, 36, 32);

        // The moon changes phase every night; the full moon (index 3) is twice as wide.
        let mut moon = vec![Spr::default()];
        for (phase, x) in MOON_PHASES.into_iter().enumerate() {
            let w = if phase == 3 { 40 } else { 20 };
            moon.push(sheet.crop(484 + x, 2, w, 40));
        }
        let star = [sheet.crop(645, 2, 9, 9), sheet.crop(645, 11, 9, 9)];

        let mut ground = Vec::new();
        for (half, x0) in [(0usize, 2u32), (1, 602)] {
            let strip = sheet.crop(x0, 52, 512, 12);
            for wx in 0..512 {
                for row in 0..12 {
                    let class = strip.class_at(wx, row);
                    let entry = match (row == GROUND_LINE_ROW, class) {
                        (true, None) => Some(Class::Light),
                        (true, Some(_)) => None,
                        (false, Some(_)) => Some(Class::Dark),
                        (false, None) => None,
                    };
                    if let Some(class) = entry {
                        ground.push(GroundPx {
                            wx: half * 512 + wx,
                            row,
                            class,
                        });
                    }
                }
            }
        }

        Art {
            dino,
            obstacle,
            cloud: sheet.crop(86, 2, 46, 14),
            digits,
            game_over: sheet.crop(655, 15, 191, 11),
            restart,
            moon,
            star,
            ground,
        }
    }
}
