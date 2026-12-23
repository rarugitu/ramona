#!/usr/bin/env python3
"""Tests of the gates in this folder. Usage: python3 tools/test_gates.py"""
import json
import pathlib
import subprocess
import sys
import tempfile
import unittest

TOOLS = pathlib.Path(__file__).resolve().parent
sys.path.insert(0, str(TOOLS))
sys.dont_write_bytecode = True

from check_npm_licences import is_allowed, is_package_root  # noqa: E402


def run(script: str, *arguments: str, cwd: pathlib.Path) -> subprocess.CompletedProcess:
    return subprocess.run([sys.executable, str(TOOLS / script), *arguments], cwd=cwd, capture_output=True, text=True)


class LicenceExpressions(unittest.TestCase):
    def test_allowed(self):
        for text in ("MIT", "(MIT)", "MIT OR GPL-3.0-only", "GPL-3.0-only OR MIT", "(MIT OR Apache-2.0) AND ISC", "MIT AND (GPL-2.0-only OR BSD-3-Clause)"):
            self.assertTrue(is_allowed(text), text)

    def test_refused(self):
        for text in (
            "GPL-3.0-only", "(MIT OR Apache-2.0) AND GPL-3.0-only", "LGPL-2.1-or-later AND (MIT OR BSD-3-Clause)",
            "GPL-3.0-only AND MIT OR AGPL-3.0-only", "MIT AND (GPL-2.0-only OR LGPL-3.0-only)", "(GPL-3.0-only)", "Apache-2.0+",
            "Apache-2.0 WITH LLVM-exception", "MIT OR", "(MIT", "MIT)", "MIT Apache-2.0", "OR MIT", "()", "", "SEE LICENSE IN file", "UNLICENSED", None, 5, ["MIT"],
        ):
            self.assertFalse(is_allowed(text), text)

    def test_package_roots(self):
        for place in ("a", "@s/a", "a/node_modules/b", "@s/a/node_modules/@t/b"):
            self.assertTrue(is_package_root(tuple(place.split("/"))), place)
        for place in ("", "@s", "a/lib", "@s/a/lib", "a/node_modules/b/lib", "a/node_modules"):
            self.assertFalse(is_package_root(tuple(place.split("/")) if place else ()), place)


class NpmGate(unittest.TestCase):
    def gate(self, locked: dict, installed: dict) -> subprocess.CompletedProcess:
        with tempfile.TemporaryDirectory() as name:
            folder = pathlib.Path(name)
            packages = {"": {"name": "project"}} | {f"node_modules/{package}": {"version": "1.0.0", "license": licence} for package, licence in locked.items()}
            (folder / "package-lock.json").write_text(json.dumps({"lockfileVersion": 3, "packages": packages}))
            for package, licence in installed.items():
                place = folder / "node_modules" / package
                place.mkdir(parents=True)
                (place / "package.json").write_text(json.dumps({"name": package, "version": "1.0.0", "license": licence}))
            return run("check_npm_licences.py", ".", cwd=folder)

    def test_all_allowed(self):
        self.assertEqual(self.gate({"a": "MIT", "@s/b": "ISC"}, {"a": "MIT"}).returncode, 0)

    def test_a_package_that_is_not_installed_counts(self):
        result = self.gate({"a": "MIT", "for-another-system": "GPL-3.0-only"}, {"a": "MIT"})
        self.assertEqual(result.returncode, 1)
        self.assertIn("for-another-system", result.stdout)

    def test_the_licence_of_an_installed_package_counts(self):
        self.assertEqual(self.gate({"a": "MIT"}, {"a": "GPL-3.0-only"}).returncode, 1)

    def test_no_licence_is_refused(self):
        self.assertEqual(self.gate({"a": None}, {"a": "MIT"}).returncode, 1)


class RepositoryGate(unittest.TestCase):
    def gate(self, files: dict[str, bytes], remove: str | None = None, link: str | None = None, start: str = ".") -> subprocess.CompletedProcess:
        with tempfile.TemporaryDirectory() as name:
            folder = pathlib.Path(name)
            subprocess.run(["git", "init", "-q"], cwd=folder, check=True)
            for path, data in files.items():
                (folder / path).parent.mkdir(parents=True, exist_ok=True)
                (folder / path).write_bytes(data)
            if link is not None:
                (folder / link).symlink_to("/nowhere")
            subprocess.run(["git", "add", "-A", "-f"], cwd=folder, check=True)
            if remove is not None:
                (folder / remove).unlink()
            return run("check_repo.py", cwd=folder / start)

    def test_text_and_own_states_are_fine(self):
        state = "crates/ramona-core/tests/fixtures/states/1/a.state"
        self.assertEqual(self.gate({"a.txt": "Zażółć".encode(), state: b"RAMONAS\x1a\0\xff"}).returncode, 0)

    def test_what_must_not_be_there(self):
        state = "crates/ramona-core/tests/fixtures/states/1/a.state"
        for path, data in {
            "kick.rom": b"x", "Game.ADF": b"x", "game.zip": b"x", "game.adf.gz": b"x", "dump.bin": b"x", "rom.key": b"x",
            "disk.txt": b"a" * 901120, "a.txt": b"DOS\0" + b"a" * 9, "b.txt": b"PK\x03\x04", "picture.dat": b"\x89PNG\r\n\x1a\n\0", state: b"something\0else",
        }.items():
            result = self.gate({"fine.txt": b"fine", path: data})
            self.assertEqual(result.returncode, 1, path)
            self.assertIn(path, result.stdout)

    def test_the_whole_repository_is_checked_from_any_folder(self):
        result = self.gate({"web/a.txt": b"a", "game.adf": b"x"}, start="web")
        self.assertEqual(result.returncode, 1)
        self.assertIn("game.adf", result.stdout)

    def test_what_cannot_be_read_is_reported(self):
        self.assertEqual(self.gate({"a.txt": b"a", "b.txt": b"b"}, remove="b.txt").returncode, 1)
        self.assertEqual(self.gate({"a.txt": b"a"}, link="link").returncode, 1)


if __name__ == "__main__":
    unittest.main()
