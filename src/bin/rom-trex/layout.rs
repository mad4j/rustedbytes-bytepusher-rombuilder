//! Memory map and palette of the T-Rex ROM.

pub const ID_TABLE: usize = 0x000100;
pub const INC_TABLE: usize = 0x000200;
pub const DEC_TABLE: usize = 0x000300;

/// Scratch arrays holding the per-frame patch values of the sprite being drawn.
pub const COLV: usize = 0x000400;
pub const ROWV: usize = 0x000500;

pub const SCREEN: usize = 0x010000;

/// 64 KiB aligned lookup tables (two byte indices) are allocated from here.
pub const BANKS_START: usize = 0x020000;
pub const BANKS_END: usize = 0x500000;

/// Audio banks: bank n lives at `AUDIO_START + n * 256`, the register keeps the high byte.
pub const AUDIO_START: usize = 0x500000;

/// 256 byte aligned pages (one byte lookup tables, switch tables, trampolines).
pub const PAGES_START: usize = 0x510000;
pub const PAGES_END: usize = 0x600000;

/// Shared return trampoline of the sprite lists (its jump target is patched before each call).
pub const LIST_RET: usize = 0x600000;
pub const PROGRAM_START: usize = 0x600100;
pub const PROGRAM_END: usize = 0x700000;
pub const LISTS_START: usize = 0x700000;

/// Screen row of the canvas top. The original canvas is 150 rows high.
pub const Y0: usize = 53;
/// The last screen column absorbs the pixels of clipped sprites and is repainted every frame.
pub const HIDE_COL: u8 = 255;

pub const fn rgb(r: u8, g: u8, b: u8) -> u8 {
    36 * r + 6 * g + b
}

pub const DAY_FG: u8 = rgb(2, 2, 2);
pub const DAY_BG: u8 = rgb(5, 5, 5);
pub const DAY_GRAY: u8 = rgb(4, 4, 4);
