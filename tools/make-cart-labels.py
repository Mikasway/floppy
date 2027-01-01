#!/usr/bin/env python3
"""Make the System/*-labels.txt picture lists from the LaunchBox Games Database.

Adapted from Slot. for the TrimUI Brick's brick/make-cart-labels.py
(github.com/LordNordyx/slot-brick, GPL-3.0), which made the NES, Famicom, SNES and PlayStation
lists Floppy ships; this adds the PSP's UMDs and the Sega carts.

Fetch Missing Art finds a game in these lists by name and cuts its label out of LaunchBox's
whole-cart (or disc) photo, so the console never downloads the 100 MB metadata itself.
Each list keeps the pictures of one cart shape: the regions that shape was sold in.

The download is untrusted input: it is parsed with the standard library's expat (2.4+
guards against entity expansion), and only names without control characters and file names
of plain characters make it into the list, which slot checks again before any request.

Usage: python3 tools/make-cart-labels.py OUT_DIR CONSOLE... [--metadata Metadata.zip]
       [--samples N]   (also saves N sample pictures per list under OUT_DIR/samples/)
"""
import argparse, pathlib, random, sys, tempfile, urllib.request, zipfile
import xml.etree.ElementTree as ET

URL = 'https://gamesdb.launchbox-app.com/Metadata.zip'
PHOTOS = 'https://images.launchbox-app.com/'
AMERICAS = {'North America': 'USA', 'United States': 'USA', 'Canada': 'Canada', 'World': 'World',
            'Brazil': 'Brazil', '': ''}
EUROPE = {'Europe': 'Europe', 'United Kingdom': 'UK', 'Germany': 'Germany', 'France': 'France',
          'Spain': 'Spain', 'Italy': 'Italy', 'Australia': 'Australia', 'Sweden': 'Sweden',
          'Netherlands': 'Netherlands'}
JAPAN = {'Japan': 'Japan', 'Asia': 'Asia', 'Korea': 'Korea'}
# list name: (LaunchBox platform, regions, picture type, kind)
CONSOLES = {
    'nes': ('Nintendo Entertainment System', {**AMERICAS, **EUROPE}, 'Cart - Front', 'cart'),
    'famicom': ('Nintendo Entertainment System', {'Japan': 'Japan'}, 'Cart - Front', 'cart'),
    'snes': ('Super Nintendo Entertainment System', AMERICAS, 'Cart - Front', 'cart'),
    'snes-pal': ('Super Nintendo Entertainment System', {**JAPAN, **EUROPE}, 'Cart - Front', 'cart'),
    'ps1': ('Sony Playstation', {**JAPAN, **AMERICAS, **EUROPE}, 'Disc', 'disc'),
    'dc': ('Sega Dreamcast', {**JAPAN, **AMERICAS, **EUROPE}, 'Disc', 'disc'),
    'psp': ('Sony PSP', {**JAPAN, **AMERICAS, **EUROPE}, 'Disc', 'umd'),
    'md': ('Sega Genesis', {**AMERICAS, **EUROPE}, 'Cart - Front', 'cart'),
    'md-jp': ('Sega Genesis', JAPAN, 'Cart - Front', 'cart'),
    'sms': ('Sega Master System', {**AMERICAS, **EUROPE}, 'Cart - Front', 'cart'),
    'gg': ('Sega Game Gear', {**JAPAN, **AMERICAS, **EUROPE}, 'Cart - Front', 'cart'),
}
SAFE = set('abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789-_.')
UA = {'User-Agent': 'floppy make-cart-labels'}


def metadata(path):
    if path:
        return zipfile.ZipFile(path)
    tmp = tempfile.NamedTemporaryFile(suffix='.zip', delete=False)
    with urllib.request.urlopen(urllib.request.Request(URL, headers=UA), timeout=900) as r:
        while chunk := r.read(1 << 20):
            tmp.write(chunk)
    tmp.close()
    return zipfile.ZipFile(tmp.name)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument('out')
    ap.add_argument('consoles', nargs='+', choices=sorted(CONSOLES))
    ap.add_argument('--metadata')
    ap.add_argument('--samples', type=int, default=0)
    args = ap.parse_args()
    out = pathlib.Path(args.out)
    out.mkdir(parents=True, exist_ok=True)
    platforms = {CONSOLES[c][0] for c in args.consoles}
    images = {CONSOLES[c][2] for c in args.consoles}

    games, names, pics = {}, {}, {}
    with metadata(args.metadata).open('Metadata.xml') as f:
        for _, el in ET.iterparse(f):
            if el.tag == 'Game':
                platform = el.findtext('Platform')
                if platform in platforms:
                    games[el.findtext('DatabaseID')] = (platform, el.findtext('Name'))
                el.clear()
            elif el.tag == 'GameAlternateName':
                names.setdefault(el.findtext('DatabaseID'), []).append(
                    (el.findtext('AlternateName') or '', el.findtext('Region') or ''))
                el.clear()
            elif el.tag == 'GameImage':
                kind = el.findtext('Type')
                if kind in images:
                    pics.setdefault(el.findtext('DatabaseID'), []).append(
                        (kind, el.findtext('FileName') or '', el.findtext('Region') or ''))
                el.clear()

    rng = random.Random(7)
    for console in args.consoles:
        platform, regions, image, kind = CONSOLES[console]
        lines, files = set(), []
        for gid, (gplatform, name) in games.items():
            if gplatform != platform:
                continue
            for pkind, file, region in pics.get(gid, []):
                if pkind != image or region not in regions or not file.endswith('.png') \
                        or not set(file) <= SAFE or len(file) > 64:
                    continue
                tag = regions[region]
                files.append((name, tag, file))
                for title, alt_region in [(name, '')] + names.get(gid, []):
                    if (alt_region in regions or not alt_region) and title \
                            and not any(ord(c) < 32 for c in title):
                        lines.add(f'{title} ({tag})\t{file}' if tag else f'{title}\t{file}')
        path = out / f'{console}-{kind}-labels.txt'
        header = f'# {platform} {kind} pictures from the LaunchBox Games Database ({URL}): name (region), file\n'
        path.write_text(header + '\n'.join(sorted(lines)) + '\n')
        print(f'{console}: {len(lines)} names, {len(files)} pictures -> {path}', file=sys.stderr)
        if args.samples and files:
            sdir = out / 'samples' / console
            sdir.mkdir(parents=True, exist_ok=True)
            index = []
            for i, (name, tag, file) in enumerate(rng.sample(sorted(files), min(args.samples, len(files)))):
                try:
                    with urllib.request.urlopen(urllib.request.Request(PHOTOS + file, headers=UA), timeout=60) as r:
                        (sdir / f'{i:02}.png').write_bytes(r.read())
                    index.append(f'{i:02}.png\t{name} ({tag})\t{file}')
                except Exception as e:  # a missing sample is no reason to fail the lists
                    print(f'  sample {file}: {e}', file=sys.stderr)
            (sdir / 'index.txt').write_text('\n'.join(index) + '\n')


if __name__ == '__main__':
    main()
