"""Create a tiny, silent GDI for an emulator startup test, with no external assets."""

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
    # Nodosumi's HLE boot starts at this address within the first 16 sectors.
    track[0x300:0x304] = IDLE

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
