"""Create a tiny, silent GDI that draws an original test pattern during HLE boot."""

import argparse
import struct
from pathlib import Path


SECTOR = 2048
DATA_LBA = 45000
ROOT_SECTOR = 20
BOOT_SECTOR = 21
BOOT_NAME = b'FLOPPY.BIN'
# SH-4: branch to self, followed by a NOP in the delay slot.
IDLE = struct.pack('<HH', 0xAFFE, 0x0009)
WIDTH, HEIGHT = 48, 32
BOOT_OFFSET = 0x300
PATTERN_OFFSET = 0x400


def bootstrap():
    # SH-4 position-dependent code at 0xac008300. Loads use the aligned PC plus four.
    instructions = []
    literals = []

    def load(register, value):
        literals.append((len(instructions), register, value))
        instructions.append(0)

    load(0, 0xAC008000 + PATTERN_OFFSET)
    load(1, 0xA5000000)  # 32-bit sequential access to VRAM.
    load(2, WIDTH * HEIGHT)
    instructions.extend([
        0x6306,  # mov.l @r0+,r3
        0x2132,  # mov.l r3,@r1
        0x7104,  # add #4,r1
        0x4210,  # dt r2
        0x8BFA,  # bf to mov.l @r0+,r3
    ])
    settings = [
        (0xA05F805C, (1 << 20) | ((HEIGHT - 1) << 10) | (WIDTH - 1)),  # FB_R_SIZE
        (0xA05F80E8, 0x100),  # VO_CONTROL, clear video blanking.
        (0xA05F8044, 13),  # FB_R_CTRL, enable 32-bit RGB readout.
    ]
    for address, value in settings:
        load(1, address)
        load(3, value)
        instructions.append(0x2132)  # mov.l r3,@r1
    instructions.extend([0xAFFE, 0x0009])
    if len(instructions) % 2:
        instructions.append(0x0009)

    data = bytearray()
    for index, register, value in literals:
        position = len(instructions) * 2 + len(data)
        displacement = (position - ((index * 2 + 4) & ~3)) // 4
        assert 0 <= displacement <= 255
        instructions[index] = 0xD000 | (register << 8) | displacement
        data.extend(struct.pack('<I', value))
    return struct.pack(f'<{len(instructions)}H', *instructions) + data


def pattern():
    pixels = bytearray()
    for y in range(HEIGHT):
        for x in range(WIDTH):
            rgb = 0x122139
            if 4 <= x < 44 and 4 <= y < 28:
                colors = ((0xF1674D, 0x63C7D6), (0xF0C45C, 0x75AD85))
                rgb = colors[y >= 16][x >= 24]
            if 10 <= x < 13 and 7 <= y < 10:
                rgb = 0xFFFFFF
            pixels.extend(struct.pack('<I', rgb))
    return pixels


def both16(value):
    return struct.pack('<H', value) + struct.pack('>H', value)


def both32(value):
    return struct.pack('<I', value) + struct.pack('>I', value)


def directory_entry(sector, size, name, flags):
    length = 33 + len(name) + (len(name) % 2 == 0)
    date = bytes([126, 1, 1, 0, 0, 0, 0])
    return bytes([length, 0]) + both32(DATA_LBA + sector) + both32(size) + date + bytes([
        flags, 0, 0,
    ]) + both16(1) + bytes([len(name)]) + name + bytes(len(name) % 2 == 0)


def data_track():
    track = bytearray(32 * SECTOR)
    fields = [
        (16, b'SEGA SEGAKATANA'), (16, b'FLOPPY LAB'), (16, b'0000 GD-ROM1/1'),
        (8, b'JUE'), (8, b'0000000'), (10, b'FLOPPYLAB'), (6, b'V1.000'),
        (16, b'20260101'), (16, BOOT_NAME), (16, b'FLOPPY LAB'), (128, b'FLOPPY STARTUP TEST'),
    ]
    metadata = b''.join(value.ljust(width, b' ') for width, value in fields)
    track[:len(metadata)] = metadata
    # Nodosumi's HLE boot starts here, before the ISO data track's volume descriptor.
    code = bootstrap()
    pixels = pattern()
    assert BOOT_OFFSET + len(code) <= PATTERN_OFFSET
    track[BOOT_OFFSET:BOOT_OFFSET + len(code)] = code
    track[PATTERN_OFFSET:PATTERN_OFFSET + len(pixels)] = pixels

    root = directory_entry(ROOT_SECTOR, SECTOR, b'\0', 2)
    parent = directory_entry(ROOT_SECTOR, SECTOR, b'\1', 2)
    file_entry = directory_entry(BOOT_SECTOR, len(IDLE), BOOT_NAME + b';1', 0)
    pvd = memoryview(track)[16 * SECTOR:17 * SECTOR]
    pvd[:7] = b'\x01CD001\x01'
    pvd[8:40] = b'FLOPPY LAB'.ljust(32, b' ')
    pvd[40:72] = b'FLOPPY STARTUP TEST'.ljust(32, b' ')
    pvd[80:88] = both32(DATA_LBA + len(track) // SECTOR)
    pvd[120:124] = both16(1)
    pvd[124:128] = both16(1)
    pvd[128:132] = both16(SECTOR)
    pvd[156:156 + len(root)] = root
    pvd[881] = 1
    track[17 * SECTOR:17 * SECTOR + 7] = b'\xffCD001\x01'
    entries = root + parent + file_entry
    track[ROOT_SECTOR * SECTOR:ROOT_SECTOR * SECTOR + len(entries)] = entries
    track[BOOT_SECTOR * SECTOR:BOOT_SECTOR * SECTOR + len(IDLE)] = IDLE
    return track


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('directory', type=Path)
    destination = parser.parse_args().directory
    destination.mkdir(parents=True, exist_ok=True)
    (destination / 'boot-demo.gdi').write_text(
        '3\n1 0 4 2048 low.bin 0\n2 300 0 2352 silent.raw 0\n3 45000 4 2048 data.bin 0\n',
        encoding='ascii',
    )
    (destination / 'low.bin').write_bytes(bytes(SECTOR))
    (destination / 'silent.raw').write_bytes(bytes(2352))
    (destination / 'data.bin').write_bytes(data_track())


if __name__ == '__main__':
    main()
