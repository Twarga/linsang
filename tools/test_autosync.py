"""Unit tests for tools/autosync.py secret/PII scanner and commit message builder."""

from __future__ import annotations

import sys
import unittest
from pathlib import Path

TOOLS_DIR = Path(__file__).resolve().parent
if str(TOOLS_DIR) not in sys.path:
    sys.path.insert(0, str(TOOLS_DIR))

import autosync  # noqa: E402


class AutosyncTests(unittest.TestCase):
    def test_1_secret_scanner_blocks_tokens_pii_and_paths(self) -> None:
        bad_token = "ghp" + "_fake12345"
        bad_email = "user" + "@gmail.com"
        bad_path = "/home/" + "twarga" + "/secret"

        self.assertTrue(autosync.scan_text("a.rs", f'let k = "{bad_token}";'))
        self.assertTrue(autosync.scan_text("b.md", f"contact {bad_email}"))
        self.assertTrue(autosync.scan_text("c.py", f'ROOT = "{bad_path}"'))
        self.assertIsNotNone(autosync.is_forbidden_path("weights/model.gguf"))
        self.assertIsNotNone(autosync.is_forbidden_path("packs/siteforge.lnsg-skill"))
        self.assertIsNotNone(autosync.is_forbidden_path(".env"))

    def test_2_secret_scanner_allows_clean_source_files(self) -> None:
        clean_rs = "pub fn answer() -> u32 { 42 }\n"
        clean_py = "def add(a: int, b: int) -> int:\n    return a + b\n"
        clean_md = "# Linsang\nMaintained by Twarga AI Labs.\n"

        self.assertEqual(autosync.scan_text("lib.rs", clean_rs), [])
        self.assertEqual(autosync.scan_text("tool.py", clean_py), [])
        self.assertEqual(autosync.scan_text("README.md", clean_md), [])
        self.assertIsNone(autosync.is_forbidden_path("crates/linsang-zeropack/src/lib.rs"))

    def test_3_commit_message_builder_formats_changed_dirs(self) -> None:
        paths = [
            "crates/linsang-zeropack/src/lib.rs",
            "crates/linsang-zeropack/src/writer.rs",
            "crates/linsang-microindex/src/lib.rs",
            "tools/autosync.py",
            "docs/LNSG-SPEC.md",
        ]
        msg = autosync.build_commit_message(paths)
        self.assertEqual(
            msg,
            "chore(autosync): checkpoint crates/linsang-zeropack, crates/linsang-microindex, tools, docs",
        )


if __name__ == "__main__":
    unittest.main()
