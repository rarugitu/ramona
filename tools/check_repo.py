#!/usr/bin/env python3
"""Fails if the repository contains material that must never be in it.

The rule is in CONTRIBUTING.md: no Kickstart ROMs, no AROS ROM, no disk images,
no games. This check looks at the files that git tracks, by name and by size.
"""
import subprocess
import sys

FORBIDDEN_SUFFIXES = (".rom", ".adf", ".adz", ".dms", ".ipf", ".hdf", ".rp9", ".lha", ".lzx")
FORBIDDEN_NAMES = ("rom.key",)
# Sizes of plain Kickstart images and of a double-density disk image.
SUSPICIOUS_SIZES = {262144, 524288, 1048576, 901120}

problems = []
files = subprocess.run(["git", "ls-files", "-z"], check=True, capture_output=True).stdout.split(b"\0")
for raw in files:
    if not raw:
        continue
    path = raw.decode("utf-8", "replace")
    lower = path.lower()
    if lower.endswith(FORBIDDEN_SUFFIXES) or lower.rsplit("/", 1)[-1] in FORBIDDEN_NAMES:
        problems.append(f"{path}: file type that must not be in the repository")
        continue
    try:
        with open(path, "rb") as handle:
            data = handle.read(max(SUSPICIOUS_SIZES) + 1)
    except OSError:
        continue
    if len(data) in SUSPICIOUS_SIZES:
        problems.append(f"{path}: has the exact size of a ROM or disk image ({len(data)} bytes)")
    if data.startswith(b"AMIROMTYPE1"):
        problems.append(f"{path}: looks like an encoded ROM")

for line in problems:
    print(line)
if problems:
    sys.exit(1)
print(f"checked {len(files) - 1} tracked files: nothing forbidden found")
