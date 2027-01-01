pub fn header(title: &[u8]) -> [u8; 0x150] {
    let mut rom = [0; 0x150];
    rom[0x134..0x134 + title.len()].copy_from_slice(title);
    rom[0x14a] = 1;
    rom[0x14d] = rom[0x134..0x14d]
        .iter()
        .fold(0u8, |sum, &byte| sum.wrapping_sub(byte).wrapping_sub(1));
    rom
}

// Synthetic SRAM containing only the fields read by the report. No game save is distributed.
pub fn save(second_generation: bool) -> Vec<u8> {
    let mut ram = vec![0u8; 0x8000];
    let (party, record_len, level, current_box) = if second_generation {
        ram[0x23e4] = 0b0011_1011;
        ram[0x23e5] = 0b0000_0011;
        ram[0x2053..0x2057].copy_from_slice(&[0, 5, 6, 9]);
        (0x288a, 48, 31, 0x2d6c)
    } else {
        ram[0x2602] = 0b0011_1011;
        ram[0x2ced..0x2cf1].copy_from_slice(&[5, 0, 6, 9]);
        (0x2f2c, 44, 33, 0x30c0)
    };
    ram[current_box + 1] = 0xff;
    ram[party..party + 5].copy_from_slice(&[3, 25, 16, 7, 0xff]);
    let names = [
        [0x82, 0xa4, 0xa3, 0xa0, 0xb1, 0x50],
        [0x81, 0xab, 0xb4, 0xa4, 0x50, 0x50],
        [0x85, 0xab, 0xa8, 0xad, 0xb3, 0x50],
    ];
    for (index, species) in [25, 16, 7].into_iter().enumerate() {
        let start = party + 8 + record_len * index;
        ram[start] = species;
        ram[start + level] = 14 + index as u8;
        let nickname = party + 8 + 6 * (record_len + 11) + 11 * index;
        ram[nickname..nickname + 6].copy_from_slice(&names[index]);
    }
    if second_generation {
        let sum: u16 = ram[0x2009..0x2d69]
            .iter()
            .map(|&byte| u16::from(byte))
            .sum();
        ram[0x2d69..0x2d6b].copy_from_slice(&sum.to_le_bytes());
    } else {
        ram[0x3523] = !ram[0x2598..0x3523]
            .iter()
            .copied()
            .fold(0u8, u8::wrapping_add);
    }
    ram
}
