//! The rules of the original game, kept as plain Rust so that the lookup tables can be generated
//! from them and the ROM can be checked against them. Numbers come from the Chromium sources
//! (`trex.ts`, `obstacle.ts`, `offline_sprite_definitions.ts`, `offline.ts`).

/// Math.round() of JavaScript (halves go up).
pub fn round_js(x: f64) -> i32 {
    (x + 0.5).floor() as i32
}

#[derive(Clone, Copy, Debug)]
pub struct BBox {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

const fn bb(x: i32, y: i32, w: i32, h: i32) -> BBox {
    BBox { x, y, w, h }
}

fn overlap(a: BBox, b: BBox) -> bool {
    a.x < b.x + b.w && a.x + a.w > b.x && a.y < b.y + b.h && a.h + a.y > b.y
}

pub const DINO_W: i32 = 44;
pub const DINO_H: i32 = 47;
pub const GROUND_Y: i32 = 93;
pub const DINO_X: i32 = 24;

const RUNNING_BOXES: [BBox; 6] = [
    bb(22, 0, 17, 16),
    bb(1, 18, 30, 9),
    bb(10, 35, 14, 8),
    bb(1, 24, 29, 5),
    bb(5, 30, 21, 4),
    bb(9, 34, 15, 4),
];
const DUCKING_BOXES: [BBox; 1] = [bb(1, 18, 55, 25)];

/// Obstacle configurations: 0..=2 small cacti (1-3), 3..=5 large cacti (1-3), 6..=8 pterodactyl
/// at the three heights.
pub struct ObstacleCfg {
    pub type_w: i32,
    pub size: i32,
    pub h: i32,
    pub y: i32,
    pub min_gap: i32,
    boxes: [BBox; 5],
    n_boxes: usize,
}

impl ObstacleCfg {
    pub fn new(cfg: usize) -> Self {
        let pad = bb(0, 0, 0, 0);
        match cfg {
            0..=5 => {
                let small = cfg < 3;
                let size = (cfg % 3) as i32 + 1;
                let (type_w, h, y, b) = if small {
                    (17, 35, 105, [bb(0, 7, 5, 27), bb(4, 0, 6, 34), bb(10, 4, 7, 14)])
                } else {
                    (25, 50, 90, [bb(0, 12, 7, 38), bb(8, 0, 7, 49), bb(13, 10, 10, 38)])
                };
                let width = type_w * size;
                let mut b = [b[0], b[1], b[2], pad, pad];
                if size > 1 {
                    b[1].w = width - b[0].w - b[2].w;
                    b[2].x = width - b[2].w;
                }
                ObstacleCfg {
                    type_w,
                    size,
                    h,
                    y,
                    min_gap: 120,
                    boxes: b,
                    n_boxes: 3,
                }
            }
            _ => ObstacleCfg {
                type_w: 46,
                size: 1,
                h: 40,
                y: [100, 75, 50][cfg - 6],
                min_gap: 150,
                boxes: [
                    bb(15, 15, 16, 5),
                    bb(18, 21, 24, 6),
                    bb(2, 14, 4, 3),
                    bb(6, 10, 4, 7),
                    bb(10, 8, 6, 9),
                ],
                n_boxes: 5,
            },
        }
    }

    pub fn width(&self) -> i32 {
        self.type_w * self.size
    }
}

/// `checkForCollision` of the original game.
pub fn collides(dino_x: i32, dino_y: i32, ducking: bool, cfg: usize, obstacle_x: i32) -> bool {
    let o = ObstacleCfg::new(cfg);
    let t_box = bb(dino_x + 1, dino_y + 1, DINO_W - 2, DINO_H - 2);
    let o_box = bb(obstacle_x + 1, o.y + 1, o.width() - 2, o.h - 2);
    if !overlap(t_box, o_box) {
        return false;
    }
    let dino_boxes: &[BBox] = if ducking { &DUCKING_BOXES } else { &RUNNING_BOXES };
    for tb in dino_boxes {
        for ob in &o.boxes[..o.n_boxes] {
            let a = bb(tb.x + t_box.x, tb.y + t_box.y, tb.w, tb.h);
            let b = bb(ob.x + o_box.x, ob.y + o_box.y, ob.w, ob.h);
            if overlap(a, b) {
                return true;
            }
        }
    }
    false
}

// ---------------------------------------------------------------------------
// Speed. The speed starts at 3.072 (6 * 256 / 600 * 1.2, see `setSpeed`) and grows by 0.001 per
// frame up to 13. The ROM tracks it in tenths (`t`) plus a counter of thousandths.
// ---------------------------------------------------------------------------

pub const SPEED_STEPS: usize = 101;
pub const START_FRACTION: u8 = 72;

/// Speed in the middle of tenth `t`.
pub fn speed_mid(t: usize) -> f64 {
    3.05 + t as f64 / 10.0
}

/// Pixels moved per frame: floor(speed + offset) for an offset in tenths.
pub fn pixels_per_frame(t: usize, offset_tenths: i32) -> u8 {
    ((30 + t as i32 + offset_tenths).div_euclid(10)).max(0) as u8
}

/// Initial jump velocity in units of 0.1 (`-10 - speed / 10`).
pub fn jump_velocity(t: usize) -> i8 {
    -(100 + round_js(speed_mid(t))) as i8
}

/// Score gained per frame in units of 1/65536 (`distance * 0.025`).
pub fn score_rate(t: usize) -> u16 {
    round_js(speed_mid(t) * 0.025 * 65536.0) as u16
}

/// Rows moved per frame by a jump at velocity `v` (tenths): Math.round(v / 10).
pub fn jump_step(v: i8) -> i8 {
    round_js(v as f64 / 10.0) as i8
}

/// The same while the speed drop is active (`jumpVelocity * speedDropCoefficient`).
pub fn drop_step(v: i8) -> i8 {
    round_js(v as f64 * 3.0 / 10.0) as i8
}

/// Distance in pixels until the next obstacle is created, counted from the moment the obstacle
/// is created at `canvas width + type width`: `type width + width + gap` where `gap` is picked
/// uniformly between `min` and `1.5 * min` using the random byte `r`.
pub fn gap_counter(cfg: usize, t: usize, r: u8) -> u16 {
    let o = ObstacleCfg::new(cfg);
    let min = round_js(o.width() as f64 * speed_mid(t) + o.min_gap as f64 * 0.6);
    let max = round_js(min as f64 * 1.5);
    let gap = min + (r as i32 * (max - min + 1)) / 256;
    (o.type_w + o.width() + gap) as u16
}

/// Width of the game area while it opens at the start of a game: the CSS animation
/// `intro .4s ease-out` (cubic-bezier(0, 0, 0.58, 1)) from the dinosaur width to the full width.
pub fn intro_width(frame: usize) -> u8 {
    let s = (frame as f64 / 24.0).min(1.0);
    // Solve x(u) = s for the bezier with control points (0,0), (0,0), (0.58,1), (1,1).
    let x = |u: f64| 3.0 * (1.0 - u) * u * u * 0.58 + u * u * u;
    let y = |u: f64| 3.0 * (1.0 - u) * u * u + u * u * u;
    let (mut lo, mut hi) = (0.0, 1.0);
    for _ in 0..40 {
        let mid = (lo + hi) / 2.0;
        if x(mid) < s {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    let p = y((lo + hi) / 2.0);
    (44.0 + (256.0 - 44.0) * p).round().min(255.0) as u8
}

/// Night mode: the page is inverted by the CSS transition `filter 1.5s cubic-bezier(0.65, 0.05,
/// 0.36, 1)`. The ROM has a 6 colour gray ramp, so the fade is done in 5 steps ("levels").
pub const NIGHT_FADE_FRAMES: usize = 90;
pub const NIGHT_LEVELS: usize = 5;
/// Night lasts `invertFadeDuration` (12 s = 720 frames); counted in 4 frame ticks.
pub const NIGHT_TICKS: u8 = 181;

/// Share of the inversion `frame` frames after the switch.
pub fn night_progress(frame: usize) -> f64 {
    let s = (frame as f64 / NIGHT_FADE_FRAMES as f64).min(1.0);
    let x = |u: f64| 3.0 * (1.0 - u) * (1.0 - u) * u * 0.65 + 3.0 * (1.0 - u) * u * u * 0.36 + u * u * u;
    let y = |u: f64| 3.0 * (1.0 - u) * (1.0 - u) * u * 0.05 + 3.0 * (1.0 - u) * u * u + u * u * u;
    let (mut lo, mut hi) = (0.0, 1.0);
    for _ in 0..50 {
        let mid = (lo + hi) / 2.0;
        if x(mid) < s {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    y((lo + hi) / 2.0)
}

pub fn night_level(frame: usize) -> u8 {
    (night_progress(frame) * NIGHT_LEVELS as f64).round() as u8
}

/// First frame of the fade at which the inversion reached `level`.
pub fn night_frame_of_level(level: usize) -> u8 {
    (0..=NIGHT_FADE_FRAMES)
        .find(|&f| night_level(f) as usize >= level)
        .unwrap_or(NIGHT_FADE_FRAMES) as u8
}

/// Palette indices (dark, background, gray) at an inversion level: the original colours
/// #535353, white and #dadada, mixed with their inverse.
pub fn night_palette(level: usize) -> (u8, u8, u8) {
    let p = level as f64 / NIGHT_LEVELS as f64;
    let mix = |c: f64| {
        let v = c * (1.0 - p) + (255.0 - c) * p;
        let i = (v / 51.0).round() as u8;
        36 * i + 6 * i + i
    };
    (mix(83.0), mix(255.0), mix(218.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn night_fade_goes_from_day_to_night() {
        assert_eq!(night_level(0), 0);
        assert_eq!(night_level(NIGHT_FADE_FRAMES), NIGHT_LEVELS as u8);
        assert!((1..=90).all(|f| night_level(f) >= night_level(f - 1)));
        assert_eq!(night_palette(0), (crate::layout::DAY_FG, crate::layout::DAY_BG, crate::layout::DAY_GRAY));
        assert_eq!(night_palette(5).1, 0);
        assert_eq!(night_frame_of_level(0), 0);
    }

    #[test]
    fn jump_matches_the_original_trajectory() {
        // speed 6: v0 = -10.6, apex of the dinosaur at row 5 or so
        let mut y = GROUND_Y;
        let mut v = -106i32;
        let mut min_y = y;
        let mut reached_min = false;
        for _ in 0..200 {
            y += jump_step(v as i8) as i32;
            v += 6;
            min_y = min_y.min(y);
            if y < 63 {
                reached_min = true;
            }
            if y < 30 && reached_min && v < -50 {
                v = -50;
            }
            if y > GROUND_Y {
                break;
            }
        }
        assert!(min_y >= 0 && min_y < 15, "apex {min_y}");
    }

    #[test]
    fn standing_dino_hits_a_cactus_in_front() {
        assert!(collides(DINO_X, GROUND_Y, false, 0, DINO_X + 20));
        assert!(!collides(DINO_X, GROUND_Y, false, 0, DINO_X + 60));
        // jumping high clears a small cactus
        assert!(!collides(DINO_X, 40, false, 0, DINO_X + 10));
    }

    #[test]
    fn intro_opens_from_the_dinosaur_width() {
        assert_eq!(intro_width(0), 44);
        assert_eq!(intro_width(24), 255);
        assert!(intro_width(12) > intro_width(6));
    }
}
