#!/usr/bin/env python3
"""Fails if the repository contains material that must never be in it.

The rule is in CONTRIBUTING.md: no Kickstart ROMs, no AROS ROM, no disk images,
no games. This check looks at the files that git tracks: at their names, their
sizes and their content. What it cannot check, it reports: a binary file is
allowed only if it is on the list below.
"""
import fnmatch
import os
import subprocess
import sys

FORBIDDEN_SUFFIXES = (
    # ROMs, and images of floppy and hard disks
    ".rom", ".adf", ".adz", ".dms", ".ipf", ".hdf", ".hdz", ".rp9", ".scp", ".img", ".iso", ".bin",
    # archives, which can hold any of them
    ".zip", ".gz", ".tgz", ".tar", ".bz2", ".xz", ".zst", ".7z", ".rar", ".lha", ".lzh", ".lzx",
)
FORBIDDEN_NAMES = ("rom.key",)
# Sizes of plain Kickstart images and of double-density and high-density disk images.
SUSPICIOUS_SIZES = {262144, 524288, 1048576, 901120, 1802240}
# How forbidden files start, whatever their names say.
FORBIDDEN_STARTS = {
    b"AMIROMTYPE1": "an encoded ROM",
    b"DOS\0": "a disk image",
    b"DMS!": "a DMS disk image",
    b"CAPS": "an IPF disk image",
    b"PK\x03\x04": "a ZIP archive",
    b"\x1f\x8b": "a gzip file",
}
# The binary files that belong here, with what they start with. Saved states of
# Ramona itself, made by its tests with a test ROM of their own.
ALLOWED_BINARIES = {
    "crates/ramona-core/tests/fixtures/states/*/*.state": b"RAMONAS\x1a",
}


def problem_with(path: str, mode: str, data: bytes) -> str | None:
    """What is wrong with a file, or None."""
    lower = path.lower()
    if lower.endswith(FORBIDDEN_SUFFIXES) or lower.rsplit("/", 1)[-1] in FORBIDDEN_NAMES:
        return "file type that must not be in the repository"
    if mode not in ("100644", "100755"):
        return f"not a plain file (mode {mode}), so its content cannot be checked"
    if len(data) in SUSPICIOUS_SIZES:
        return f"has the exact size of a ROM or disk image ({len(data)} bytes)"
    for start, what in FORBIDDEN_STARTS.items():
        if data.startswith(start):
            return f"looks like {what}"
    for pattern, start in ALLOWED_BINARIES.items():
        if fnmatch.fnmatchcase(path, pattern) and data.startswith(start):
            return None
    try:
        is_text = "\0" not in data.decode("utf-8")
    except UnicodeDecodeError:
        is_text = False
    return None if is_text else "binary file that is not on the list in tools/check_repo.py"


def main() -> None:
    # From any folder, the whole repository is checked: git lists only what is below the current one.
    top = subprocess.run(["git", "rev-parse", "--show-toplevel"], check=True, capture_output=True).stdout.removesuffix(b"\n")
    os.chdir(top)
    listing = subprocess.run(["git", "ls-files", "--stage", "-z"], check=True, capture_output=True).stdout
    problems = []
    count = 0
    for entry in listing.split(b"\0"):
        if not entry:
            continue
        count += 1
        about, raw = entry.split(b"\t", 1)
        mode = about.split()[0].decode()
        path = os.fsdecode(raw)
        try:
            data = b""
            if mode in ("100644", "100755"):
                with open(raw, "rb") as handle:
                    data = handle.read()
        except OSError as error:
            problems.append(f"{path}: cannot be read, so it was not checked: {error.strerror}")
            continue
        problem = problem_with(path, mode, data)
        if problem is not None:
            problems.append(f"{path}: {problem}")
    if count == 0:
        problems.append("git lists no files: run this in the repository")
    for line in problems:
        print(line)
    if problems:
        sys.exit(1)
    print(f"checked {count} tracked files: nothing forbidden found")


if __name__ == "__main__":
    main()
