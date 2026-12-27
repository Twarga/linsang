"""Unit tests verifying unconditional zero-closed-LLM provenance guards in ml/ scripts."""

from __future__ import annotations

import ast
import json
import sys
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
ML_DIR = ROOT / "ml"


def load_functions(rel_path: str, names: set[str], extra_globals: dict | None = None) -> dict:
    """Parse & exec pure helper definitions without importing torch/transformers."""
    src = (ML_DIR / rel_path).read_text(encoding="utf-8")
    tree = ast.parse(src, filename=rel_path)
    ns: dict = dict(extra_globals or {})
    ns.update({"json": json, "Path": Path})
    wanted = []
    for node in tree.body:
        if isinstance(node, ast.Assign):
            targets = {t.id for t in node.targets if isinstance(t, ast.Name)}
            if targets & names:
                wanted.append(node)
        elif isinstance(node, ast.FunctionDef) and node.name in names:
            wanted.append(node)
    mod = ast.Module(body=wanted, type_ignores=[])
    exec(compile(mod, rel_path, "exec"), ns)
    return ns


class ProvenanceGuardTests(unittest.TestCase):
    def test_build_humanvoice_dpo_allowlist_and_rejections(self) -> None:
        ns = load_functions(
            "build_humanvoice_dataset.py",
            {"CLOSED_LLM_TOKENS", "PERMITTED_DPO_SOURCES", "is_closed_llm_source", "validate_dpo_source"},
        )
        validate = ns["validate_dpo_source"]
        self.assertEqual(validate("ai_writer_v3"), "ai_writer_v3")
        self.assertEqual(validate("ai_writer_v4"), "ai_writer_v4")
        for bad in ("", "   ", "ai_opus_casual", "ai_opus_std", "gpt-5", "gemini_pro", "unknown_src"):
            with self.assertRaises(ValueError, msg=bad):
                validate(bad)

    def test_humanpulse_v2_cached_and_combined_validators(self) -> None:
        ns = load_functions(
            "train_humanpulse_v2.py",
            {
                "CLOSED_LLM_TOKENS",
                "PERMITTED_TRAIN_SOURCES",
                "PERMITTED_NEG_SOURCES",
                "is_closed_llm_source",
                "validate_permitted_train_rows",
            },
        )
        validate = ns["validate_permitted_train_rows"]
        counts = validate(
            [
                {"label": 1, "source": "human"},
                {"label": 0, "source": "ai_writer_v3"},
                {"label": 0, "source": "ai_lfm3_raw"},
            ]
        )
        self.assertEqual(counts, {"ai_lfm3_raw": 1, "ai_writer_v3": 1, "human": 1})
        for bad_rows in (
            [{"label": 0}],  # missing source
            [{"label": 0, "source": ""}],
            [{"label": 0, "source": "ai_opus_casual"}],
            [{"label": 0, "source": "claude_sonnet"}],
            [{"label": 0, "source": "mystery_ai"}],
        ):
            with self.assertRaises(ValueError):
                validate(bad_rows)
        # Cached LFM3 negatives must ONLY allow ai_lfm3_raw.
        with self.assertRaises(ValueError):
            validate([{"label": 0, "source": "ai_writer_v3"}], ns["PERMITTED_NEG_SOURCES"])

    def test_train_lora_dpo_and_hp_checkpoint_guards(self) -> None:
        ns = load_functions(
            "train_lora_lens.py",
            {
                "CLOSED_LLM_TOKENS",
                "PERMITTED_HV_DPO_SOURCES",
                "CLEAN_HP_VERSION",
                "validate_hv_dpo_rows",
                "verify_clean_hp_checkpoint",
            },
        )
        val_dpo = ns["validate_hv_dpo_rows"]
        self.assertEqual(
            val_dpo([{"rejected_source": "ai_writer_v3"}, {"source": "ai_lfm3_raw"}], "test"),
            {"ai_lfm3_raw": 1, "ai_writer_v3": 1},
        )
        for bad in ({}, {"rejected_source": "ai_opus_std"}, {"source": "ai_opus_casual"}, {"source": "unknown"}):
            with self.assertRaises(ValueError):
                val_dpo([bad], "test")

        verify_hp = ns["verify_clean_hp_checkpoint"]
        with tempfile.TemporaryDirectory() as td:
            p = Path(td)
            with self.assertRaises(ValueError):
                verify_hp(p)
            (p / "temperature.json").write_text(json.dumps({"version": "v2_with_lfm3_hard_negs", "temperature": 3.0}))
            with self.assertRaises(ValueError):
                verify_hp(p)
            (p / "temperature.json").write_text(json.dumps({"version": "v2_clean_zero_closed_llm", "temperature": 0.84}))
            self.assertAlmostEqual(verify_hp(p), 0.84)


if __name__ == "__main__":
    unittest.main()
