#!/usr/bin/env python3
"""Licence gate for npm packages: permissive licences only.

Reads the licence that every installed package declares in its package.json
and fails on anything outside the allow list (CONTRIBUTING.md, "Dependencies").
Usage: check_npm_licences.py <directory that contains node_modules>
"""
import json
import pathlib
import re
import sys

ALLOWED = {"MIT", "Apache-2.0", "BSD-2-Clause", "BSD-3-Clause", "ISC", "Zlib", "0BSD", "BlueOak-1.0.0", "Unicode-3.0", "CC0-1.0"}

root = pathlib.Path(sys.argv[1] if len(sys.argv) > 1 else ".") / "node_modules"
if not root.is_dir():
    sys.exit(f"{root} not found: run npm ci first")

problems = []
count = 0
for manifest in sorted(root.rglob("package.json")):
    parts = manifest.relative_to(root).parts
    # Only package roots: node_modules/<name>/package.json and scoped or nested ones.
    if parts[-2] == "node_modules" or len(parts) < 2:
        continue
    parent = parts[:-1]
    is_root = parent[-1] != "node_modules" and (len(parent) == 1 or parent[-2] == "node_modules" or (parent[-2].startswith("@") and (len(parent) == 2 or parent[-3] == "node_modules")))
    if not is_root:
        continue
    try:
        data = json.loads(manifest.read_text(encoding="utf-8"))
    except (OSError, ValueError):
        continue
    if "name" not in data or "version" not in data:
        continue
    count += 1
    licence = data.get("license")
    if isinstance(licence, dict):
        licence = licence.get("type")
    text = str(licence or "")
    # An expression such as "(MIT OR Apache-2.0)" passes if one alternative is allowed;
    # "A AND B" passes only if all parts are allowed.
    alternatives = [a.strip(" ()") for a in re.split(r"\s+OR\s+", text)]
    ok = any(all(p.strip(" ()") in ALLOWED for p in re.split(r"\s+AND\s+", a)) for a in alternatives if a)
    if not ok:
        problems.append(f"{data['name']}@{data['version']}: licence {text or 'not declared'}")

for line in problems:
    print(line)
if problems:
    sys.exit(1)
print(f"checked {count} npm packages: all under allowed licences")
