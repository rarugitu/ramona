#!/usr/bin/env python3
"""One version number stands for one state of the code.

The version is the one of the Cargo workspace. Every deployed version has a
tag, such as v0.1.0, on the commit that was deployed.

Usage: release_version.py check   fails if the version was deployed from another commit
       release_version.py tag     puts the tag on the current commit, if it is not there yet
"""

import re
import subprocess
import sys
from pathlib import Path


def git(*arguments: str) -> str:
    return subprocess.run(["git", *arguments], check=True, capture_output=True, text=True).stdout.strip()


def version() -> str:
    cargo = Path("Cargo.toml").read_text(encoding="utf-8")
    section = re.search(r"\[workspace\.package\]([^\[]*)", cargo)
    found = section and re.search(r'^\s*version\s*=\s*"(\d+\.\d+\.\d+)"', section.group(1), re.MULTILINE)
    if not found:
        sys.exit("Cargo.toml has no [workspace.package] version of the form 1.2.3")
    return found.group(1)


def main() -> None:
    if len(sys.argv) != 2 or sys.argv[1] not in ("check", "tag"):
        sys.exit(__doc__)
    tag = f"v{version()}"
    commit = git("rev-parse", "HEAD")
    line = git("ls-remote", "origin", f"refs/tags/{tag}")
    deployed = line.split()[0] if line else None
    if deployed not in (None, commit):
        sys.exit(
            f"{tag} was already deployed, from commit {deployed[:10]}. Raise the version in Cargo.toml "
            "and web/package.json, and describe it in web/docs/changelog.md and changelog.pl.md."
        )
    if sys.argv[1] == "check":
        print(f"{tag}: {'deployed from this commit before' if deployed else 'not deployed yet'}")
    elif deployed:
        print(f"{tag} is on this commit already")
    else:
        git("push", "origin", f"{commit}:refs/tags/{tag}")
        print(f"tagged {commit[:10]} as {tag}")


if __name__ == "__main__":
    main()
