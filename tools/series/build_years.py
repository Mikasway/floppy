#!/usr/bin/env -S python3 -I
"""Build crates/slot-store/data/years.txt, the release years of series games.

Offline build step, run by hand (always with -I); the generated table is committed.
Standard library only.

    python -I tools/series/build_years.py [--work DIR] [--all] [--out FILE]
    python -I tools/series/build_years.py --self-test

--self-test checks the normalisation and series matching against tools/series/parity.txt,
which the Rust tests check too, and downloads nothing.

Sources (libretro-database at the commit pinned in RAW, fetched over HTTPS as raw files;
redirects only to https, every file and the whole run bounded in size and time):
  GB, GBC, GBA, NES, SNES, MD, PSP  metadat/releaseyear/<System>.dat  (comment + releaseyear)
  NDS                               dat/Nintendo - Nintendo DS.dat + metadat/releaseyear/...
  PS1                               metadat/Sony - PlayStation.dat     (name + releaseyear)
  NEOGEO                            metadat/fbneo-split/FBNeo - Arcade Games.dat, keyed on
                                    the romset name (cards hold "mslug.zip"), limited to the
                                    sets listed in dat/SNK - Neo Geo.dat

The downloaded files are untrusted data: they go to a new empty directory outside the
repository (a fresh temporary one unless --work names one). Regular files already in --work
are reused, so a run can be repeated offline on the same downloads; a symlink there is
refused and new files are created exclusively. Files are only parsed, never run, and every value read is checked (title length, no control
characters, a four-digit year between 1970 and 2030).

Only games of a series of crates/slot-store/data/series.txt are kept, unless --all; the
series is decided exactly as series.rs does (whole words, ^ anchors, ! exclusions, longest
keyword wins). Neo Geo games are matched on their romset name only, as on the card.
When a title has several years (regions, revisions), the earliest is kept; demos, betas,
prototypes and other pre-release dumps are skipped, their years are often wrong.

Normalisation must stay identical to crates/slot-store/src/series.rs:
 1. Unicode NFD; combining marks U+0300..U+036F dropped.
 2. Anything inside ( ) or [ ] dropped.
 3. & read as the word "and"; any other character that is not an ASCII letter or digit is
    a word break; letters lowercased.
 4. The word "the" dropped.
 5. Roman numerals i..xx except x read as numbers.
 6. A trailing "disc N" / "disk N" / "cd N" dropped.
The key is the words joined with nothing between them, except a "-" between two numbers
in a row ("Final Fantasy I+II" -> "finalfantasy1-2", not "finalfantasy12").
"""

import argparse
import os
import re
import sys
import tempfile
import time
import unicodedata
import urllib.parse
import urllib.request
from pathlib import Path

# libretro-database master on 2026-12-18 (the files years.txt was built from).
RAW = (
    "https://raw.githubusercontent.com/libretro/libretro-database/"
    "2e90a30e1d9c97d254d4a8cf1a73c0c92a33c6d8/"
)
MAX_FILE = 40 * 1024 * 1024
MAX_NAME = 300
YEAR_MIN, YEAR_MAX = 1970, 2030
TIMEOUT = 60
TOTAL_TIME = 900
DEADLINE = time.monotonic() + TOTAL_TIME

RELEASEYEAR = {
    "GB": "Nintendo - Game Boy",
    "GBC": "Nintendo - Game Boy Color",
    "GBA": "Nintendo - Game Boy Advance",
    "NES": "Nintendo - Nintendo Entertainment System",
    "SNES": "Nintendo - Super Nintendo Entertainment System",
    "MD": "Sega - Mega Drive - Genesis",
    "PSP": "Sony - PlayStation Portable",
    "NDS": "Nintendo - Nintendo DS",
}
FULL = {
    "NDS": "dat/Nintendo - Nintendo DS.dat",
    "PS1": "metadat/Sony - PlayStation.dat",
}
NEOGEO_YEARS = "metadat/fbneo-split/FBNeo - Arcade Games.dat"
NEOGEO_SETS = "dat/SNK - Neo Geo.dat"

ROMAN = {
    "i": "1", "ii": "2", "iii": "3", "iv": "4", "v": "5", "vi": "6", "vii": "7",
    "viii": "8", "ix": "9", "xi": "11", "xii": "12", "xiii": "13", "xiv": "14",
    "xv": "15", "xvi": "16", "xvii": "17", "xviii": "18", "xix": "19", "xx": "20",
}


def title_words(title):
    plain = []
    depth = 0
    for c in unicodedata.normalize("NFD", title):
        if c in "([":
            depth += 1
            plain.append(" ")
        elif c in ")]":
            depth = max(0, depth - 1)
            plain.append(" ")
        elif depth > 0:
            pass
        elif "̀" <= c <= "ͯ":
            pass
        elif c == "&":
            plain.append(" and ")
        elif c.isascii() and c.isalnum():
            plain.append(c.lower())
        else:
            plain.append(" ")
    words = [ROMAN.get(w, w) for w in "".join(plain).split(" ") if w and w != "the"]
    if len(words) >= 2 and words[-2] in ("disc", "disk", "cd") and words[-1].isdigit():
        words = words[:-2]
    return words


def join_key(words):
    key = ""
    for i, w in enumerate(words):
        if i > 0 and words[i - 1].isdigit() and w.isdigit():
            key += "-"
        key += w
    return key


def game_key(title):
    return join_key(title_words(title))


def parse_series(text):
    """series.txt as [(name, [(words, anchored, negative)])], as series.rs reads it."""
    out = []
    for line in text.splitlines():
        line = line.strip()
        if not line or line.startswith("#") or "=" not in line:
            continue
        name, keys = line.split("=", 1)
        name = name.strip()
        keywords = []
        for k in keys.split(";"):
            k = k.strip()
            negative = k.startswith("!")
            k = k[1:] if negative else k
            anchored = k.startswith("^")
            words = title_words(k[1:] if anchored else k)
            if words:
                keywords.append((words, anchored, negative))
        if name and any(not neg for _, _, neg in keywords):
            out.append((name, keywords))
    return out


def keyword_matches(words, kw, anchored):
    n = len(kw)
    if anchored:
        return words[:n] == kw
    return any(words[i:i + n] == kw for i in range(len(words) - n + 1))


def series_of(words, rules):
    best = None
    for name, keywords in rules:
        if any(neg and keyword_matches(words, kw, a) for kw, a, neg in keywords):
            continue
        for kw, a, neg in keywords:
            if not neg and keyword_matches(words, kw, a) and (best is None or len(kw) > best[0]):
                best = (len(kw), name)
    return best[1] if best else None


def safe_name(s):
    return (
        isinstance(s, str)
        and 0 < len(s) <= MAX_NAME
        and not any(ord(c) < 32 or 0x7F <= ord(c) <= 0x9F for c in s)
    )


def safe_year(s):
    if not isinstance(s, str) or not re.fullmatch(r"[0-9]{4}", s):
        return None
    y = int(s)
    return y if YEAR_MIN <= y <= YEAR_MAX else None


PRERELEASE = {"demo", "kiosk", "beta", "proto", "prototype", "sample", "preview", "debug",
              "pirate", "trial", "promo"}


def prerelease(name):
    """A demo, beta or prototype dump, by the words of its ( ) and [ ] tags."""
    tags = " ".join(re.findall(r"[(\[]([^)\]]*)[)\]]", name)).lower()
    return not PRERELEASE.isdisjoint(re.split(r"[^a-z0-9]+", tags))


TOKEN = re.compile(r'"([^"\n]*)"|(\()|(\))|([^\s()"]+)')


def blocks(text):
    """Top-level `game ( ... )` blocks of a clrmamepro dat as dicts of their fields; a
    nested block (rom) becomes a dict too. Repeated keys keep the first value."""
    stack = [[]]
    for m in TOKEN.finditer(text):
        quoted, open_, close, bare = m.groups()
        if open_:
            stack.append([])
        elif close:
            if len(stack) > 1:
                done = stack.pop()
                stack[-1].append(done)
        else:
            stack[-1].append(quoted if quoted is not None else bare)
        if len(stack) > 8:
            raise ValueError("nesting too deep")
    top = stack[0]
    for i in range(len(top) - 1):
        if top[i] == "game" and isinstance(top[i + 1], list):
            yield to_dict(top[i + 1])


def to_dict(items):
    out = {}
    for i in range(0, len(items) - 1, 2):
        k, v = items[i], items[i + 1]
        if isinstance(k, str) and k not in out:
            out[k] = to_dict(v) if isinstance(v, list) else v
    return out


class HttpsOnly(urllib.request.HTTPRedirectHandler):
    def redirect_request(self, req, fp, code, msg, headers, newurl):
        if not newurl.startswith("https://"):
            raise ValueError(f"redirect away from https refused: {newurl}")
        return super().redirect_request(req, fp, code, msg, headers, newurl)


OPENER = urllib.request.build_opener(HttpsOnly)


def fetch(work, rel):
    dest = work / rel.replace("/", "__")
    if dest.is_symlink():
        raise ValueError(f"{dest}: symlink refused")
    if not dest.exists():
        url = RAW + urllib.parse.quote(rel)
        if not url.startswith("https://"):
            raise ValueError("not https")
        chunks, size = [], 0
        with OPENER.open(url, timeout=TIMEOUT) as r:
            while True:
                if time.monotonic() > DEADLINE:
                    raise TimeoutError("downloads took too long")
                chunk = r.read(1 << 20)
                if not chunk:
                    break
                size += len(chunk)
                if size > MAX_FILE:
                    raise ValueError(f"{rel}: too big")
                chunks.append(chunk)
        with open(dest, "xb") as f:
            f.write(b"".join(chunks))
    if not dest.is_file() or dest.stat().st_size > MAX_FILE:
        raise ValueError(f"{rel}: too big")
    return dest.read_text(encoding="utf-8", errors="replace")


def add(table, console, key, year):
    if not key or not re.fullmatch(r"[a-z0-9-]+", key):
        return
    t = table.setdefault(console, {})
    t[key] = min(year, t.get(key, year))


def collect(work, keep):
    table = {}

    def take(console, rel, field):
        for g in blocks(fetch(work, rel)):
            name, year = g.get(field), safe_year(g.get("releaseyear"))
            if year and safe_name(name) and not prerelease(name):
                words = title_words(name)
                if keep(words):
                    add(table, console, join_key(words), year)

    for console, system in RELEASEYEAR.items():
        take(console, f"metadat/releaseyear/{system}.dat", "comment")
    for console, rel in FULL.items():
        take(console, rel, "name")

    sets = set()
    for g in blocks(fetch(work, NEOGEO_SETS)):
        rom = g.get("rom")
        name = rom.get("name") if isinstance(rom, dict) else None
        if safe_name(name) and "." in name:
            sets.add(name.rsplit(".", 1)[0].lower())
    for g in blocks(fetch(work, NEOGEO_YEARS)):
        rom, year, name = g.get("rom"), safe_year(g.get("releaseyear")), g.get("name")
        romset = rom.get("name") if isinstance(rom, dict) else None
        if not (year and safe_name(romset) and romset.lower().endswith(".zip")):
            continue
        if safe_name(name) and prerelease(name):
            continue
        stem = romset[:-4].lower()
        if stem not in sets:
            continue
        words = title_words(stem)
        if keep(words):
            add(table, "NEOGEO", join_key(words), year)
    return table


def write(table, out, filtered):
    lines = [
        "# Release years of games, generated by tools/series/build_years.py from",
        "# libretro-database (metadat/releaseyear, the PlayStation and Nintendo DS metadata,",
        "# FBNeo for Neo Geo romsets). Do not edit by hand: run the script again.",
        "#",
        "# [CONSOLE] starts the games of a console folder (GB, PS1, NEOGEO...). Each line under",
        "# it is `key year`: the key is the title normalised as series.rs and the script",
        "# describe it, words run together (a - between two numbers); the year is the",
        "# earliest release known.",
        "# " + ("Only games of a series in series.txt are listed." if filtered else "Every game is listed."),
        "# Blank lines, lines starting with # and malformed lines are ignored.",
    ]
    for console in sorted(table):
        lines.append("")
        lines.append(f"[{console}]")
        for key in sorted(table[console]):
            lines.append(f"{key} {table[console][key]}")
    out.write_text("\n".join(lines) + "\n", encoding="utf-8", newline="\n")


def main():
    repo = Path(__file__).resolve().parents[2]
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("--work", type=Path, help="download directory, outside the repository")
    ap.add_argument("--all", action="store_true", help="keep every game, not only series")
    ap.add_argument("--out", type=Path, default=repo / "crates/slot-store/data/years.txt")
    ap.add_argument("--self-test", action="store_true", help="check parity.txt and stop")
    args = ap.parse_args()

    rules = parse_series((repo / "crates/slot-store/data/series.txt").read_text(encoding="utf-8"))
    if args.self_test:
        sys.exit(self_test(repo, rules))

    if args.work is None:
        work = Path(tempfile.mkdtemp(prefix="libretro-db-"))
    else:
        work = Path(os.path.abspath(args.work))
        if work.is_symlink():
            sys.exit("the download directory must not be a symlink")
        work = work.resolve()
        if work == repo or repo in work.parents:
            sys.exit("the download directory must be outside the repository")
        work.mkdir(parents=True, exist_ok=True)
    if work == repo or repo in work.parents:
        sys.exit("the download directory must be outside the repository")
    out = args.out.resolve()
    if out == work or work in out.parents:
        sys.exit("--out must not be inside the download directory")

    keep = (lambda words: True) if args.all else (lambda words: series_of(words, rules) is not None)
    table = collect(work, keep)
    write(table, out, not args.all)
    total = sum(len(t) for t in table.values())
    print(f"{total} titles, {os.path.getsize(args.out)} bytes -> {args.out} (downloads in {work})")
    for console in sorted(table):
        print(f"  {console}: {len(table[console])}")


def self_test(repo, rules):
    """Exit code: 0 when every line of parity.txt gives its key and series."""
    failures, checked = 0, 0
    text = (repo / "tools/series/parity.txt").read_text(encoding="utf-8")
    for line in text.splitlines():
        if not line.strip() or line.startswith("#"):
            continue
        title, key, series = (line.split("\t") + ["", ""])[:3]
        got_key, got_series = game_key(title), series_of(title_words(title), rules) or ""
        checked += 1
        if (got_key, got_series) != (key, series):
            failures += 1
            print(f"FAIL {title!r}: {got_key!r} {got_series!r}, want {key!r} {series!r}")
    print(f"self-test: {checked - failures}/{checked} ok")
    return 1 if failures or not checked else 0


if __name__ == "__main__":
    main()
