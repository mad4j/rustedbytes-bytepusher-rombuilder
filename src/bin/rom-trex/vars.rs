//! Variables of the game, all living in the zero page (0x10..0xFF).

struct Alloc(usize);

impl Alloc {
    fn next(&mut self) -> usize {
        let a = self.0;
        self.0 += 1;
        assert!(self.0 <= 0x100, "zero page is full");
        a
    }
}

/// State of one obstacle slot.
#[derive(Clone, Copy)]
pub struct Obs {
    pub act: usize,
    /// Sprite variant to draw (0 = nothing) and the variant currently on the screen.
    pub var: usize,
    pub var_old: usize,
    /// Left edge as a 9 bit number biased by +75: `uhb` is the high part as a table bank.
    pub uhb: usize,
    pub ul: usize,
    /// Configuration used by the collision, gap and removal tables.
    pub cfg: usize,
    /// Pterodactyl animation timer, frame and height (0..2), and speed offset sign.
    pub anim: usize,
    pub fr: usize,
    pub h: usize,
    pub off: usize,
}

impl Obs {
    fn new(n: &mut Alloc) -> Self {
        Obs {
            act: n.next(),
            var: n.next(),
            var_old: n.next(),
            uhb: n.next(),
            ul: n.next(),
            cfg: n.next(),
            anim: n.next(),
            fr: n.next(),
            h: n.next(),
            off: n.next(),
        }
    }
}

#[derive(Clone, Copy)]
pub struct Cloud {
    pub act: usize,
    pub uhb: usize,
    pub ul: usize,
    pub row: usize,
    /// 1 when the cloud is on the screen (needs erasing).
    pub drawn: usize,
    /// 1 when the rows of the sprite list must be patched.
    pub need_rows: usize,
}

impl Cloud {
    fn new(n: &mut Alloc) -> Self {
        Cloud {
            act: n.next(),
            uhb: n.next(),
            ul: n.next(),
            row: n.next(),
            drawn: n.next(),
            need_rows: n.next(),
        }
    }
}

#[derive(Clone, Copy)]
pub struct Moon {
    /// Phase variant to draw (0 = nothing) and the one on the screen; phase 1..=7.
    pub var: usize,
    pub var_old: usize,
    pub phase: usize,
    pub uhb: usize,
    pub ul: usize,
    /// Counts frames: the moon moves one pixel every four.
    pub c: usize,
}

impl Moon {
    fn new(n: &mut Alloc) -> Self {
        Moon {
            var: n.next(),
            var_old: n.next(),
            phase: n.next(),
            uhb: n.next(),
            ul: n.next(),
            c: n.next(),
        }
    }
}

#[derive(Clone, Copy)]
pub struct Vars {
    pub fc: usize,
    pub ra: usize,
    pub rb: usize,
    pub rnd: usize,
    pub st: usize,
    pub tm: usize,
    pub t0: usize,
    pub t1: usize,
    pub t2: usize,
    pub t3: usize,
    pub t4: usize,
    pub snd: usize,

    // Palette (day/night) and the colours used by the current erase/draw pass.
    pub col_fg: usize,
    pub col_bg: usize,
    pub col_cl: usize,
    pub reg_fg: usize,
    pub reg_cl: usize,

    // Arguments of the sprite helper routines.
    pub o_uhb: usize,
    pub o_ul: usize,
    pub o_row: usize,

    // Keys and key events.
    pub key_j: usize,
    pub key_d: usize,
    pub key_r: usize,
    pub prev_j: usize,
    pub prev_d: usize,
    pub ev_jr: usize,
    pub ev_dr: usize,

    // Dinosaur.
    pub dx: usize,
    pub dy: usize,
    pub dv: usize,
    pub d_jump: usize,
    pub d_duck: usize,
    pub d_sd: usize,
    pub d_min: usize,
    pub d_var: usize,
    pub d_var_old: usize,
    pub d_tim: usize,
    pub d_fr: usize,
    pub d_blk: usize,
    pub d_blkn: usize,
    pub d_blkt: usize,
    pub d_land: usize,

    // Speed: `spd_t` counts tenths above the initial 3.0, `spd_fl` thousandths in a tenth / 10.
    pub spd_t: usize,
    pub spd_fl: usize,
    pub spi: usize,
    pub spi_p: usize,
    pub spi_m: usize,

    // Distance and score.
    pub acc_lo: usize,
    pub acc_hi: usize,
    pub sd: [usize; 5],
    pub fz: [usize; 5],
    pub shown: [usize; 5],
    pub hi: [usize; 5],
    pub hshown: [usize; 5],
    pub hi_on: usize,
    pub hi_lbl: usize,
    pub fl_on: usize,
    pub fl_tm: usize,
    pub fl_it: usize,
    pub fl_vis: usize,
    pub crashed: usize,
    pub sp_var: usize,
    pub sp_cfg: usize,
    pub sp_ul: usize,
    pub sp_kind: usize,
    pub sp_h: usize,

    // World.
    pub runtime: usize,
    pub g_sh: usize,
    pub g_sl: usize,
    pub gb: [usize; 4],
    pub gap_h: usize,
    pub gap_l: usize,
    pub hist0: usize,
    pub hist1: usize,
    pub last_kind: usize,
    pub cl_since_h: usize,
    pub cl_since_l: usize,
    pub cl_gap_h: usize,
    pub cl_gap_l: usize,
    pub obs: [Obs; 3],
    pub cloud: [Cloud; 4],

    // Game over and intro.
    pub width: usize,

    // Night mode: `night` is set while the page is (becoming) inverted, `nlvl` is the current
    // inversion level, `nfade` the frame of the fade, `nrep` the repaint chunks still to do.
    pub night: usize,
    pub inv_tm: usize,
    pub inv_sub: usize,
    pub nlvl: usize,
    pub nfade: usize,
    pub nrep: usize,
    pub h100: usize,
    pub moon: Moon,
    pub star: [Cloud; 2],
    pub star_c: usize,
}

impl Vars {
    pub fn new() -> Self {
        let mut n = Alloc(0x10);
        Vars {
            fc: n.next(),
            ra: n.next(),
            rb: n.next(),
            rnd: n.next(),
            st: n.next(),
            tm: n.next(),
            t0: n.next(),
            t1: n.next(),
            t2: n.next(),
            t3: n.next(),
            t4: n.next(),
            snd: n.next(),
            col_fg: n.next(),
            col_bg: n.next(),
            col_cl: n.next(),
            reg_fg: n.next(),
            reg_cl: n.next(),
            o_uhb: n.next(),
            o_ul: n.next(),
            o_row: n.next(),
            key_j: n.next(),
            key_d: n.next(),
            key_r: n.next(),
            prev_j: n.next(),
            prev_d: n.next(),
            ev_jr: n.next(),
            ev_dr: n.next(),
            dx: n.next(),
            dy: n.next(),
            dv: n.next(),
            d_jump: n.next(),
            d_duck: n.next(),
            d_sd: n.next(),
            d_min: n.next(),
            d_var: n.next(),
            d_var_old: n.next(),
            d_tim: n.next(),
            d_fr: n.next(),
            d_blk: n.next(),
            d_blkn: n.next(),
            d_blkt: n.next(),
            d_land: n.next(),
            spd_t: n.next(),
            spd_fl: n.next(),
            spi: n.next(),
            spi_p: n.next(),
            spi_m: n.next(),
            acc_lo: n.next(),
            acc_hi: n.next(),
            sd: std::array::from_fn(|_| n.next()),
            fz: std::array::from_fn(|_| n.next()),
            shown: std::array::from_fn(|_| n.next()),
            hi: std::array::from_fn(|_| n.next()),
            hshown: std::array::from_fn(|_| n.next()),
            hi_on: n.next(),
            hi_lbl: n.next(),
            fl_on: n.next(),
            fl_tm: n.next(),
            fl_it: n.next(),
            fl_vis: n.next(),
            crashed: n.next(),
            sp_var: n.next(),
            sp_cfg: n.next(),
            sp_ul: n.next(),
            sp_kind: n.next(),
            sp_h: n.next(),
            runtime: n.next(),
            g_sh: n.next(),
            g_sl: n.next(),
            gb: std::array::from_fn(|_| n.next()),
            gap_h: n.next(),
            gap_l: n.next(),
            hist0: n.next(),
            hist1: n.next(),
            last_kind: n.next(),
            cl_since_h: n.next(),
            cl_since_l: n.next(),
            cl_gap_h: n.next(),
            cl_gap_l: n.next(),
            obs: std::array::from_fn(|_| Obs::new(&mut n)),
            cloud: std::array::from_fn(|_| Cloud::new(&mut n)),
            width: n.next(),
            night: n.next(),
            inv_tm: n.next(),
            inv_sub: n.next(),
            nlvl: n.next(),
            nfade: n.next(),
            nrep: n.next(),
            h100: n.next(),
            moon: Moon::new(&mut n),
            star: std::array::from_fn(|_| Cloud::new(&mut n)),
            star_c: n.next(),
        }
    }
}
