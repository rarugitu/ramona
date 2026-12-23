#!/usr/bin/env python3
"""Licence gate for npm packages: permissive licences only.

Checks two things against the allow list (CONTRIBUTING.md, "Dependencies"):

- every package of package-lock.json, also those for other systems, which npm
  does not install here;
- every installed package, by the licence in its own package.json.

Usage: check_npm_licences.py <directory with package-lock.json and node_modules>
"""
import json
import pathlib
import re
import sys

ALLOWED = {"MIT", "Apache-2.0", "BSD-2-Clause", "BSD-3-Clause", "ISC", "Zlib", "0BSD", "BlueOak-1.0.0", "Unicode-3.0", "CC0-1.0"}


def is_allowed(expression: object) -> bool:
    """Whether a licence expression can be met with allowed licences alone.

    The grammar is that of SPDX expressions: AND binds more tightly than OR,
    and brackets group. "A OR B" needs one allowed side, "A AND B" needs both.
    Whatever does not fit the grammar is not allowed, and neither is an
    exception (WITH) or a licence with "+", since none is on the list.
    """
    if not isinstance(expression, str):
        return False
    tokens = re.findall(r"[()]|[^\s()]+", expression)
    position = 0

    def peek() -> str | None:
        return tokens[position] if position < len(tokens) else None

    def take() -> str:
        nonlocal position
        token = peek()
        if token is None:
            raise ValueError("the expression ends too early")
        position += 1
        return token

    def term() -> bool:
        token = take()
        if token == "(":
            value = either()
            if take() != ")":
                raise ValueError("a bracket is not closed")
            return value
        if token == ")" or token.upper() in ("AND", "OR", "WITH"):
            raise ValueError(f"{token} is out of place")
        return token in ALLOWED

    def both() -> bool:
        value = term()
        while (peek() or "").upper() == "AND":
            take()
            # Not "value and term()": the right side has to be read in any case.
            right = term()
            value = value and right
        return value

    def either() -> bool:
        value = both()
        while (peek() or "").upper() == "OR":
            take()
            right = both()
            value = value or right
        return value

    try:
        value = either()
    except (ValueError, RecursionError):
        return False
    return value and peek() is None


def licence_of(manifest: dict) -> object:
    licence = manifest.get("license")
    # An old form: {"type": "MIT", "url": "..."}.
    return licence.get("type") if isinstance(licence, dict) else licence


def check_lockfile(path: pathlib.Path) -> tuple[int, list[str]]:
    packages = json.loads(path.read_text(encoding="utf-8")).get("packages")
    if not isinstance(packages, dict):
        return 0, [f"{path}: has no list of packages (lockfileVersion 2 or later is needed)"]
    problems = []
    count = 0
    for place, entry in packages.items():
        # The entry without a name is this project.
        if place == "":
            continue
        count += 1
        licence = licence_of(entry)
        if not is_allowed(licence):
            problems.append(f"{path.name}: {place}@{entry.get('version')}: licence {licence or 'not declared'}")
    return count, problems


def is_package_root(parts: tuple[str, ...]) -> bool:
    """Whether node_modules/<parts> is the folder of a package: <name> or <@scope>/<name>, also nested ones."""
    after = parts[len(parts) - parts[::-1].index("node_modules") :] if "node_modules" in parts else parts
    return len(after) == (2 if after and after[0].startswith("@") else 1)


def check_installed(root: pathlib.Path) -> tuple[int, list[str]]:
    problems = []
    count = 0
    for manifest in sorted(root.rglob("package.json")):
        parts = manifest.relative_to(root).parts[:-1]
        if not is_package_root(parts):
            continue
        name = "/".join(parts)
        count += 1
        try:
            data = json.loads(manifest.read_text(encoding="utf-8"))
        except (OSError, ValueError) as error:
            problems.append(f"{name}: its package.json cannot be read: {error}")
            continue
        licence = licence_of(data)
        if not is_allowed(licence):
            problems.append(f"{name}@{data.get('version')}: licence {licence or 'not declared'}")
    return count, problems


def main() -> None:
    folder = pathlib.Path(sys.argv[1] if len(sys.argv) > 1 else ".")
    lockfile, modules = folder / "package-lock.json", folder / "node_modules"
    if not lockfile.is_file():
        sys.exit(f"{lockfile} not found")
    if not modules.is_dir():
        sys.exit(f"{modules} not found: run npm ci first")
    locked, problems = check_lockfile(lockfile)
    installed, more = check_installed(modules)
    problems += more
    if locked == 0 or installed == 0:
        problems.append(f"nothing to check: {locked} packages locked, {installed} installed")
    for line in problems:
        print(line)
    if problems:
        sys.exit(1)
    print(f"checked {locked} locked and {installed} installed npm packages: all under allowed licences")


if __name__ == "__main__":
    main()
