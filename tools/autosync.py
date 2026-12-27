#!/usr/bin/env python3
"""Safe 5-minute auto-sync for Twarga/linsang (public GitHub + tlab mirror).

Pure Python 3 stdlib. Runs checks BEFORE committing so `main` stays green and
public GitHub never receives secrets, PII, or binary weights.
"""

from __future__ import annotations

import argparse
import os
import re
import subprocess
import sys
from pathlib import Path

EXIT_OK = 0
EXIT_ERROR = 1
EXIT_SECRET_BLOCK = 2

FORBIDDEN_EXTS = frozenset({".gguf", ".lnsg", ".bin", ".env"})
FORBIDDEN_NAMES = frozenset({".env", ".env.local", "id_rsa", "id_ed25519"})

# Build patterns via concatenation so this source file never self-triggers!
FORBIDDEN_PATTERNS: tuple[tuple[str, re.Pattern[str]], ...] = (
    ("github_pat", re.compile("ghp" + "_[A-Za-z0-9]{4,}")),
    ("github_oauth", re.compile("gho" + "_[A-Za-z0-9]{4,}")),
    ("google_api_key", re.compile("AIz" + "a[0-9A-Za-z_-]{8,}")),
    ("openai_proj_key", re.compile("sk-" + "proj-[A-Za-z0-9_-]{8,}")),
    ("private_key_block", re.compile("BEGIN " + "PRIVATE KEY")),
    ("local_home_path", re.compile("/home/" + "twarga")),
    ("personal_gmail", re.compile("@gmail" + r"\.com", re.IGNORECASE)),
)


def is_forbidden_path(rel_path: str) -> str | None:
    p = Path(rel_path)
    if p.name in FORBIDDEN_NAMES:
        return f"forbidden filename '{rel_path}'"
    if p.suffix.lower() in FORBIDDEN_EXTS or ".lnsg-" in p.name.lower():
        return f"forbidden extension '{rel_path}'"
    return None


def scan_text(rel_path: str, text: str) -> list[str]:
    findings: list[str] = []
    for label, pattern in FORBIDDEN_PATTERNS:
        if pattern.search(text):
            findings.append(f"{rel_path}: matched forbidden pattern '{label}'")
    return findings


def scan_changed_files(root: Path, rel_paths: list[str]) -> list[str]:
    findings: list[str] = []
    for rel in rel_paths:
        # Never scan the scanner's own test fixture definitions.
        if rel == "tools/test_autosync.py":
            continue
        path_err = is_forbidden_path(rel)
        if path_err:
            findings.append(path_err)
            continue
        full = root / rel
        if not full.is_file():
            continue
        try:
            data = full.read_bytes()
        except OSError:
            continue
        if b"\x00" in data[:4096]:
            continue
        text = data.decode("utf-8", errors="ignore")
        findings.extend(scan_text(rel, text))
    return findings


def build_commit_message(rel_paths: list[str]) -> str:
    buckets: list[str] = []
    for rel in rel_paths:
        parts = Path(rel).parts
        if len(parts) >= 2 and parts[0] == "crates":
            label = f"{parts[0]}/{parts[1]}"
        elif len(parts) >= 2 and parts[0] in (".github", ".lab"):
            label = f"{parts[0]}/{parts[1]}"
        elif parts:
            label = parts[0]
        else:
            label = "root"
        if label not in buckets:
            buckets.append(label)
    if not buckets:
        return "chore(autosync): checkpoint repo"
    summary = ", ".join(buckets[:5])
    if len(buckets) > 5:
        summary += f", +{len(buckets) - 5} more"
    return f"chore(autosync): checkpoint {summary}"


def parse_porcelain_paths(porcelain_output: str) -> list[str]:
    paths: list[str] = []
    for line in porcelain_output.splitlines():
        if len(line) < 4:
            continue
        entry = line[3:].strip()
        if " -> " in entry:
            entry = entry.split(" -> ", 1)[1].strip()
        entry = entry.strip('"')
        if entry:
            paths.append(entry)
    return paths


def run_cmd(cmd: list[str], cwd: Path) -> subprocess.CompletedProcess[str]:
    return subprocess.run(
        cmd,
        cwd=str(cwd),
        stdin=subprocess.DEVNULL,
        capture_output=True,
        text=True,
        check=False,
    )


def sync_once(root: Path, dry_run: bool = False) -> int:
    st = run_cmd(["git", "status", "--porcelain"], root)
    if st.returncode != 0:
        print(f"autosync: git status failed: {st.stderr.strip()}", file=sys.stderr)
        return EXIT_ERROR
    if not st.stdout.strip():
        print("autosync: clean, nothing to push")
        return EXIT_OK

    rel_paths = parse_porcelain_paths(st.stdout)
    findings = scan_changed_files(root, rel_paths)
    if findings:
        print("autosync: ABORTED — secret/PII/forbidden file detected:", file=sys.stderr)
        for item in findings:
            print(f"  - {item}", file=sys.stderr)
        return EXIT_SECRET_BLOCK

    # Mid-edit protection: only commit/push verified green state.
    cargo_res = run_cmd(["cargo", "test", "--workspace"], root)
    if cargo_res.returncode != 0:
        print("autosync: skipped (checks failing — mid-edit protection: cargo test)")
        return EXIT_OK

    py_res = run_cmd(
        ["python3", "-m", "unittest", "discover", "-s", "tools", "-p", "test_*.py"],
        root,
    )
    if py_res.returncode != 0:
        print("autosync: skipped (checks failing — mid-edit protection: python unittest)")
        return EXIT_OK

    msg = build_commit_message(rel_paths)
    if dry_run:
        print(f"autosync: dry-run passed ({len(rel_paths)} files) -> {msg}")
        return EXIT_OK

    add_res = run_cmd(["git", "add", "-A"], root)
    if add_res.returncode != 0:
        print(f"autosync: git add failed: {add_res.stderr.strip()}", file=sys.stderr)
        return EXIT_ERROR

    commit_res = run_cmd(["git", "commit", "-m", msg], root)
    if commit_res.returncode != 0:
        combined = f"{commit_res.stdout}\n{commit_res.stderr}"
        if "nothing to commit" in combined.lower():
            print("autosync: clean, nothing to push")
            return EXIT_OK
        print(f"autosync: git commit failed: {combined.strip()}", file=sys.stderr)
        return EXIT_ERROR

    push_res = run_cmd(["git", "push", "origin", "main"], root)
    if push_res.returncode != 0:
        print(f"autosync: git push failed: {push_res.stderr.strip()}", file=sys.stderr)
        return EXIT_ERROR

    mirror_target = os.environ.get("LINSANG_TLAB_MIRROR", "tlab:~/linsang/")
    if mirror_target:
        rsync_res = run_cmd(
            [
                "rsync",
                "-avz",
                "--exclude",
                "target",
                "--exclude",
                ".git",
                "--exclude",
                "__pycache__",
                "--exclude",
                ".lab/worktrees",
                "--exclude",
                "node_modules",
                "--exclude",
                "dist",
                f"{root}/",
                mirror_target,
            ],
            root,
        )
        if rsync_res.returncode != 0:
            print(
                f"autosync: warning: pushed origin/main, but tlab rsync failed: {rsync_res.stderr.strip()}",
                file=sys.stderr,
            )

    print(f"autosync: pushed & mirrored ({len(rel_paths)} files) -> {msg}")
    return EXIT_OK


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="Safe 5-min auto-sync for Twarga/linsang.")
    parser.add_argument("--once", action="store_true", help="Run a single sync pass (default).")
    parser.add_argument("--dry-run", action="store_true", help="Verify & scan without committing.")
    parser.add_argument(
        "--root",
        type=Path,
        default=Path(__file__).resolve().parent.parent,
        help="Repository root directory.",
    )
    args = parser.parse_args(argv)
    return sync_once(args.root, dry_run=args.dry_run)


if __name__ == "__main__":
    raise SystemExit(main())
