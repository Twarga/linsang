"""Unit tests for tools/labctl.py policy, budget, firewall, and critic invariants."""

from __future__ import annotations

import datetime as dt
import json
import sys
import tempfile
import unittest
from pathlib import Path

TOOLS_DIR = Path(__file__).resolve().parent
if str(TOOLS_DIR) not in sys.path:
    sys.path.insert(0, str(TOOLS_DIR))

import labctl  # noqa: E402


class LabctlInvariantTests(unittest.TestCase):
    def setUp(self) -> None:
        self._tmp = tempfile.TemporaryDirectory()
        self.root = Path(self._tmp.name)
        self.lab_dir = self.root / ".lab"
        labctl.main(["--root", str(self.root), "init"])

        board = {
            "project": "Linsang",
            "lab": "Twarga AI Labs",
            "tasks": [
                {
                    "id": "T-ML-DATA",
                    "phase": 2,
                    "title": "Format SiteForge open dataset",
                    "category": "ml_data",
                    "status": "pending",
                    "assigned_worker": "colab",
                    "critic": "rust_verifier",
                    "real_bar": "100% valid IR",
                    "attempts": 0,
                    "best_score": None,
                    "notes": "",
                },
                {
                    "id": "T-ML-REWARD",
                    "phase": 2,
                    "title": "Score RL rollouts",
                    "category": "ml_reward",
                    "status": "pending",
                    "assigned_worker": "colab",
                    "critic": "rust_verifier",
                    "real_bar": "deterministic score",
                    "attempts": 0,
                    "best_score": None,
                    "notes": "",
                },
                {
                    "id": "T-ML-TRAIN",
                    "phase": 2,
                    "title": "Train LoRA adapter",
                    "category": "ml_train",
                    "status": "pending",
                    "assigned_worker": "colab",
                    "critic": "tlab",
                    "real_bar": ">=90% gauntlet",
                    "attempts": 0,
                    "best_score": None,
                    "notes": "",
                },
                {
                    "id": "T-RUST",
                    "phase": 1,
                    "title": "Build ZeroPack parser",
                    "category": "rust_core",
                    "status": "pending",
                    "assigned_worker": "codex",
                    "critic": "gemini",
                    "real_bar": "cargo test green",
                    "attempts": 0,
                    "best_score": None,
                    "notes": "",
                },
                {
                    "id": "T-UI",
                    "phase": 4,
                    "title": "Build SiteForge lens UI",
                    "category": "ui",
                    "status": "pending",
                    "assigned_worker": "commandcode",
                    "critic": "gemini",
                    "real_bar": "unslop clean",
                    "attempts": 0,
                    "best_score": None,
                    "notes": "",
                },
            ],
        }
        labctl.write_json(self.lab_dir / "BOARD.json", board)

    def tearDown(self) -> None:
        self._tmp.cleanup()

    def test_1_tos_firewall_blocks_ml_tasks_on_closed_and_chat_providers(self) -> None:
        board = labctl.read_json(self.lab_dir / "BOARD.json", {})
        budget = labctl.default_budget()
        budget["colab"]["balance_cu"] = 285.08

        for task_id in ("T-ML-DATA", "T-ML-REWARD", "T-ML-TRAIN"):
            for forbidden in ("codex", "commandcode", "gemini", "antigravity", "claude"):
                code, msg = labctl.evaluate_policy(board, budget, task_id, forbidden)
                self.assertEqual(code, labctl.EXIT_POLICY_BLOCK, f"{task_id}/{forbidden}: {msg}")
                self.assertIn("TOS FIREWALL BLOCK", msg)

            # Even --override-budget MUST NOT bypass the TOS firewall.
            code, msg = labctl.evaluate_policy(
                board, budget, task_id, "codex", override_budget=True
            )
            self.assertEqual(code, labctl.EXIT_POLICY_BLOCK)

            for allowed in ("colab", "tlab"):
                code, _ = labctl.evaluate_policy(board, budget, task_id, allowed)
                self.assertEqual(code, labctl.EXIT_OK, f"{task_id}/{allowed} should pass")

    def test_2_commandcode_model_whitelist(self) -> None:
        board = labctl.read_json(self.lab_dir / "BOARD.json", {})
        budget = labctl.default_budget()

        blocked_models = [
            "moonshotai/kimi-k3.1-pro",
            "qwen/qwen4-max",
            "thinkingmachines/inkling-2-mini",
            "typesafe/jev",
        ]
        for bad_model in blocked_models:
            code, msg = labctl.evaluate_policy(
                board, budget, "T-UI", "commandcode", model=bad_model
            )
            self.assertEqual(code, labctl.EXIT_POLICY_BLOCK)
            self.assertIn("MODEL WHITELIST BLOCK", msg)

        code, _ = labctl.evaluate_policy(
            board, budget, "T-UI", "commandcode", model="deepseek/deepseek-v4.1-flash"
        )
        self.assertEqual(code, labctl.EXIT_OK)

    def test_3_codex_5h_cap_and_rate_limit_detection(self) -> None:
        board = labctl.read_json(self.lab_dir / "BOARD.json", {})
        budget = labctl.default_budget()
        now = dt.datetime(2026, 12, 26, 22, 0, 0, tzinfo=dt.timezone.utc)

        # Calls 1, 2, 3 allowed.
        for i in range(3):
            code, _ = labctl.evaluate_policy(board, budget, "T-RUST", "codex", now=now)
            self.assertEqual(code, labctl.EXIT_OK, f"call {i+1} should be allowed")
            ts = now - dt.timedelta(minutes=30 * (2 - i))
            budget["codex"]["call_timestamps_iso"].append(labctl.iso_format(ts))

        # Call 4 blocked within rolling 5h window.
        code, msg = labctl.evaluate_policy(board, budget, "T-RUST", "codex", now=now)
        self.assertEqual(code, labctl.EXIT_COOLDOWN)
        self.assertIn("3/3", msg)

        # After oldest call ages past 5h, call is allowed again.
        later = now + dt.timedelta(hours=4, minutes=1)
        code, _ = labctl.evaluate_policy(board, budget, "T-RUST", "codex", now=later)
        self.assertEqual(code, labctl.EXIT_OK)

        # Cooldown timestamp blocks immediately.
        budget["codex"]["cooling_until_iso"] = labctl.iso_format(
            now + dt.timedelta(hours=2)
        )
        code, msg = labctl.evaluate_policy(board, budget, "T-RUST", "codex", now=now)
        self.assertEqual(code, labctl.EXIT_COOLDOWN)
        self.assertIn("COOLDOWN", msg)

        # Rate-limit detector catches common limit messages.
        self.assertTrue(labctl.detect_rate_limit("HTTP 429 Too Many Requests"))
        self.assertTrue(labctl.detect_rate_limit("You hit your 5-hour usage limit."))
        self.assertFalse(labctl.detect_rate_limit("Compiled cleanly with 0 warnings."))

    def test_4_commandcode_soft_cap(self) -> None:
        board = labctl.read_json(self.lab_dir / "BOARD.json", {})
        budget = labctl.default_budget()
        budget["commandcode"]["spent_usd"] = 7.50

        code, msg = labctl.evaluate_policy(
            board, budget, "T-UI", "commandcode", model="deepseek/deepseek-v4.1-flash"
        )
        self.assertEqual(code, labctl.EXIT_POLICY_BLOCK)
        self.assertIn("BUDGET BLOCK", msg)

        # Explicit override allows budget cap bypass (still obeys whitelist & TOS).
        code, _ = labctl.evaluate_policy(
            board,
            budget,
            "T-UI",
            "commandcode",
            model="deepseek/deepseek-v4.1-flash",
            override_budget=True,
        )
        self.assertEqual(code, labctl.EXIT_OK)

        # Cost estimation parses cached/uncached tokens from JSON output.
        ndjson = json.dumps(
            {
                "type": "result",
                "usage": {"input_tokens": 1000000, "cached_tokens": 900000, "output_tokens": 100000},
            }
        )
        # (100k * 0.15 + 900k * 0.003 + 100k * 0.60) / 1M = 0.015 + 0.0027 + 0.06 = 0.0777
        self.assertAlmostEqual(labctl.estimate_commandcode_cost(ndjson), 0.0777, places=5)

        # Also parses camelCase keys emitted by Command Code CLI JSON results.
        camel = json.dumps(
            {
                "type": "result",
                "usage": {
                    "inputTokens": 801282,
                    "cacheReadTokens": 622592,
                    "outputTokens": 90298,
                },
            }
        )
        self.assertAlmostEqual(labctl.estimate_commandcode_cost(camel), 0.08285, places=5)

    def test_5_cross_family_critic_gate(self) -> None:
        rc = labctl.main(
            [
                "--root",
                str(self.root),
                "record-critic",
                "--task",
                "T-UI",
                "--builder",
                "deepseek",
                "--critic",
                "deepseek",
                "--verdict",
                "PASS",
                "--note",
                "self-grade attempt",
            ]
        )
        self.assertEqual(rc, labctl.EXIT_POLICY_BLOCK)

        rc = labctl.main(
            [
                "--root",
                str(self.root),
                "record-critic",
                "--task",
                "T-UI",
                "--builder",
                "deepseek",
                "--critic",
                "gemini",
                "--verdict",
                "REJECT",
                "--note",
                "needs tighter spacing",
            ]
        )
        self.assertEqual(rc, labctl.EXIT_OK)
        board = labctl.read_json(self.lab_dir / "BOARD.json", {})
        task = labctl.find_task(board, "T-UI")
        assert task is not None
        self.assertEqual(task["status"], "in_progress")
        self.assertEqual(task["attempts"], 1)

        rc = labctl.main(
            [
                "--root",
                str(self.root),
                "record-critic",
                "--task",
                "T-UI",
                "--builder",
                "deepseek",
                "--critic",
                "gemini",
                "--verdict",
                "PASS",
                "--note",
                "clean after pass 2",
            ]
        )
        self.assertEqual(rc, labctl.EXIT_OK)
        board = labctl.read_json(self.lab_dir / "BOARD.json", {})
        task = labctl.find_task(board, "T-UI")
        assert task is not None
        self.assertEqual(task["status"], "done")
        self.assertEqual(task["attempts"], 2)

    def test_6_colab_usage_parser_and_reserve_floor(self) -> None:
        sample = (
            "Current balance: 285.08 compute units\n"
            "Usage rate: 0.00/hr\n"
            "Active assignments: 0\n"
        )
        self.assertAlmostEqual(labctl.parse_colab_usage(sample), 285.08, places=2)

        with self.assertRaises(ValueError):
            labctl.parse_colab_usage("unexpected response")

        board = labctl.read_json(self.lab_dir / "BOARD.json", {})
        budget = labctl.default_budget()
        budget["colab"]["balance_cu"] = 49.99

        code, msg = labctl.evaluate_policy(board, budget, "T-ML-TRAIN", "colab")
        self.assertEqual(code, labctl.EXIT_POLICY_BLOCK)
        self.assertIn("BUDGET BLOCK", msg)

        budget["colab"]["balance_cu"] = 50.00
        code, _ = labctl.evaluate_policy(board, budget, "T-ML-TRAIN", "colab")
        self.assertEqual(code, labctl.EXIT_OK)

    def test_7_worktree_path_and_commandcode_flags(self) -> None:
        wt = labctl.worktree_path_for(self.root, "P1-MICROINDEX")
        self.assertEqual(wt, self.root / ".lab" / "worktrees" / "P1-MICROINDEX")

        ro_cmd = labctl.build_commandcode_cmd("hi", "deepseek/deepseek-v4.1-flash", True)
        self.assertIn("--permission-mode", ro_cmd)
        self.assertIn("plan", ro_cmd)
        self.assertNotIn("yolo", ro_cmd)

        rw_cmd = labctl.build_commandcode_cmd("hi", "deepseek/deepseek-v4.1-flash", False)
        self.assertIn("-t", rw_cmd)
        self.assertIn("--permission-mode", rw_cmd)
        self.assertIn("yolo", rw_cmd)

    def test_8_commandcode_cooldown(self) -> None:
        board = labctl.read_json(self.lab_dir / "BOARD.json", {})
        budget = labctl.default_budget()
        now = dt.datetime(2026, 12, 26, 23, 0, 0, tzinfo=dt.timezone.utc)

        budget["commandcode"]["cooling_until_iso"] = labctl.iso_format(
            now + dt.timedelta(minutes=15)
        )
        code, msg = labctl.evaluate_policy(
            board,
            budget,
            "T-UI",
            "commandcode",
            model="deepseek/deepseek-v4.1-flash",
            now=now,
        )
        self.assertEqual(code, labctl.EXIT_COOLDOWN)
        self.assertIn("COOLDOWN", msg)

        budget["commandcode"]["cooling_until_iso"] = labctl.iso_format(
            now - dt.timedelta(minutes=1)
        )
        code, _ = labctl.evaluate_policy(
            board,
            budget,
            "T-UI",
            "commandcode",
            model="deepseek/deepseek-v4.1-flash",
            now=now,
        )
        self.assertEqual(code, labctl.EXIT_OK)


if __name__ == "__main__":
    unittest.main()
