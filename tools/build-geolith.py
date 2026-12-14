#!/usr/bin/env python3
"""Build Floppy's pinned AArch64 Libretro Neo Geo core with Zig."""

import argparse
import re
import shutil
import subprocess
import sys
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

GEOLITH = "f91bfdee1e821c4078cea68187f72d7ee0f59d1b"
ZLIB = "51b7f2abdade71cd9bb0e7a373ef2610ec6f9daf"


def checkout(path, url, revision):
    if not (path / ".git").exists():
        path.mkdir(parents=True, exist_ok=True)
        subprocess.run(["git", "init", "-q", path], check=True)
        subprocess.run(["git", "-C", path, "fetch", "--depth", "1", url, revision], check=True)
        subprocess.run(["git", "-C", path, "checkout", "--detach", revision], check=True)
    head = subprocess.check_output(["git", "-C", path, "rev-parse", "HEAD"], text=True).strip()
    if head != revision:
        raise SystemExit(f"{path}: expected {revision}, found {head}")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--work", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    args = parser.parse_args()
    work = args.work.resolve()
    output = args.output.resolve()
    geo = work / "geolith-source"
    zlib = work / "zlib-source"
    checkout(geo, "https://github.com/libretro/geolith-libretro.git", GEOLITH)
    checkout(zlib, "https://github.com/madler/zlib.git", ZLIB)
    zig = [shutil.which("zig")] if shutil.which("zig") else [sys.executable, "-m", "ziglang"]
    cc = [*zig, "cc", "-target", "aarch64-linux-gnu.2.31", "-O2", "-fPIC", "-fsigned-char"]
    common = (geo / "libretro/Makefile.common").read_text()
    includes = [geo / path for path in re.findall(r"-I\$\(CORE_DIR\)/([^\s]+)", common)]
    flags = ["-D__LIBRETRO__", "-DZ7_ST", "-DNDEBUG", "-D_GNU_SOURCE"]
    flags.extend(re.findall(r"-D[A-Z0-9_]+", common))
    flags.extend("-I" + str(path) for path in [*includes, zlib])
    sources = [geo / path for path in re.findall(r"\$\(CORE_DIR\)/([^\s]+\.c)\b", common)]
    sources.extend(
        zlib / f"{name}.c" for name in
        "adler32 compress crc32 deflate gzclose gzlib gzread gzwrite infback inffast inflate inftrees trees uncompr zutil".split()
    )
    objects = work / "geolith-objects"
    objects.mkdir(exist_ok=True)

    def compile_source(item):
        i, source = item
        output = objects / f"{i}.o"
        subprocess.run([*cc, *flags, "-c", source, "-o", output], check=True)
        return output

    with ThreadPoolExecutor(max_workers=5) as pool:
        compiled = list(pool.map(compile_source, enumerate(sources)))
    output.parent.mkdir(parents=True, exist_ok=True)
    subprocess.run(
        [*cc, "-shared", "-Wl,--no-undefined", f"-Wl,--version-script={geo / 'libretro/link.T'}",
         *compiled, "-lm", "-o", output],
        check=True,
    )
    elf = output.read_bytes()
    if not elf.startswith(b"\x7fELF\x02\x01") or elf[18:20] != b"\xb7\x00":
        raise SystemExit("Geolith output is not an AArch64 ELF library")
    licenses = output.parent / "licenses"
    licenses.mkdir(exist_ok=True)
    shutil.copyfile(geo / "LICENSE", licenses / "geolith.txt")
    shutil.copyfile(zlib / "LICENSE", licenses / "geolith-zlib.txt")
    for path in (
        "deps/miniz/LICENSE", "deps/speex/COPYING", "deps/zstd/LICENSE",
        "deps/zstd/COPYING", "src/z80/LICENSE",
    ):
        notice = Path(path)
        shutil.copyfile(geo / notice, licenses / f"geolith-{notice.parent.name}-{notice.name.lower()}.txt")
    (licenses / "geolith-source.txt").write_text(
        f"https://github.com/libretro/geolith-libretro/tree/{GEOLITH}\n"
        f"https://github.com/madler/zlib/tree/{ZLIB}\n",
        encoding="utf-8",
    )
    print(output)


if __name__ == "__main__":
    main()
