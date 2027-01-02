#!/usr/bin/env python3

import gzip
import re
import sys
import tarfile
from io import BytesIO
from pathlib import Path

PROGRAMS = ("haetty", "haetty-headless")
NAMES_ITS_COMMIT = "haetty"
NAMES = ("haetty", "haetty-headless", "LICENSE", "THIRD-PARTY-NOTICES.md")
MACHO_X86_64 = bytes.fromhex("cffaedfe07000001")
TEST_ONLY = re.compile(rb"TEST-ONLY|RWRURVNUT05M")


def file_name(version):
    return f"haetty-{version}-x86_64-macos.tar.gz"


def program_faults(name, data, commit):
    if not data.startswith(MACHO_X86_64):
        yield f"{name} is not a 64-bit Intel macOS program"
    if name == NAMES_ITS_COMMIT and commit[:12].encode() not in data:
        yield f"{name} does not name the commit {commit[:12]}"
    if TEST_ONLY.search(data):
        yield f"{name} holds the TEST-ONLY key or CA: not a release build"


def faults(path, version, commit):
    if path.name != file_name(version):
        yield f"the file is {path.name}, not {file_name(version)}"
        return
    try:
        with tarfile.open(path, "r:gz") as tar:
            members = tar.getmembers()
            if [m.name for m in members] != list(NAMES) or not all(m.isreg() for m in members):
                yield f"it holds {' '.join(m.name for m in members) or 'nothing'}, not the plain files {' '.join(NAMES)}"
                return
            for member in members[: len(PROGRAMS)]:
                yield from program_faults(member.name, tar.extractfile(member).read(), commit)
    except (OSError, EOFError, tarfile.TarError) as e:
        yield f"it cannot be read: {e}"


def pack(folder, out, epoch):
    raw = BytesIO()
    with tarfile.open(fileobj=raw, mode="w", format=tarfile.USTAR_FORMAT) as tar:
        for name in NAMES:
            data = (folder / name).read_bytes()
            entry = tarfile.TarInfo(name)
            entry.size, entry.mtime, entry.mode = len(data), epoch, 0o755 if name in PROGRAMS else 0o644
            tar.addfile(entry, BytesIO(data))
    with open(out, "wb") as f, gzip.GzipFile(filename="", mode="wb", compresslevel=9, fileobj=f, mtime=0) as z:
        z.write(raw.getvalue())


def main(argv):
    if len(argv) == 5 and argv[1] == "pack":
        pack(Path(argv[2]), Path(argv[3]), int(argv[4]))
        return 0
    if len(argv) == 5 and argv[1] == "check":
        found = list(faults(Path(argv[2]), argv[3], argv[4]))
        for fault in found:
            print(f"{argv[2]}: {fault}", file=sys.stderr)
        return 1 if found else 0
    print("usage: macos-archive.py pack FOLDER FILE EPOCH | check FILE VERSION COMMIT", file=sys.stderr)
    return 2


if __name__ == "__main__":
    sys.exit(main(sys.argv))
