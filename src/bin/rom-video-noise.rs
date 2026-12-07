use rustedbytes_bytepusher_rombuilder::rom_builder::{RomBuilder, BANK_SIZE};

const PROGRAM_ADDR: usize = 0x000100;
const AUDIO_ADDR: usize = 0x00F000;
const KERNEL_ADDR: usize = 0x000FE00;
const SCREEN_ADDR: usize = 0x020000;
const OFFSET_ADDR: usize = 0x030000;

fn main() {
    let mut romb = RomBuilder::new();

    // Initialize registers
    romb.init_regs(0x0000, PROGRAM_ADDR, SCREEN_ADDR, AUDIO_ADDR);

    // install kernel tables
    romb.org(KERNEL_ADDR)
        .install_id_table()
        .install_inc_table()
        .install_add_table();

    // ROM logic
    romb.org(PROGRAM_ADDR).sync();


     // Generate random pixels
    romb.org(SCREEN_ADDR);
    for _ in 0..BANK_SIZE {
        romb.db(rand::random::<u8>() % 216);
    }

    // Generate random offset values
    romb.org(OFFSET_ADDR);
    for _ in 0..BANK_SIZE {
        let values = [3, 7, 11, 13, 17, 23, 51];
        let v = values[(rand::random::<u32>() as usize) % values.len()];
        romb.db(v);
    }   


    // No sound dummy samples
    romb.org(AUDIO_ADDR).db_arr(&[0; 256]);

    // Save the ROM file on disk
    romb.save_to_file("roms/Noise.BytePusher")
        .expect("Failed to save ROM file");
}
