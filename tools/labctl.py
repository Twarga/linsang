#!/usr/bin/env python3
"""Twarga AI Labs — Linsang Budget, TOS-Firewall, and Task-Board Governor.

Zero external dependencies (Python 3 stdlib only).

Enforces non-bypassable policy invariants:
1. TOS Firewall: `ml_data`, `ml_reward`, and `ml_train` tasks are HARD-BLOCKED
   from codex, commandcode, gemini, antigravity, and claude. Only `colab` and
   `tlab` are permitted.
2. Command Code whitelist: ONLY `deepseek/deepseek-v4.1-flash` is allowed.
3. Codex rolling 5-hour cap: max 3 calls per 5 hours; rate-limit responses set
   `cooling_until_iso = now + 5h` and exit cleanly without retrying.
4. Command Code soft budget cap: $7.50 USD out of $10.00 monthly Go credit.
5. Colab reserve floor: 50.0 CU minimum balance enforced before Colab jobs.
6. Cross-family critic rule: builder family != critic family on `record-critic`.
"""

from __future__ import annotations

import argparse
import datetime as dt
import json
import os
import re
import subprocess
import sys
from pathlib import Path
from typing import Any

# --- Hard-Coded Policy Constants (Non-Bypassable) ---
ML_RESTRICTED_CATEGORIES = frozenset({"ml_data", "ml_reward", "ml_train"})
ML_BLOCKED_PROVIDERS = frozenset(
    {"codex", "commandcode", "gemini", "antigravity", "claude"}
)
ML_ALLOWED_PROVIDERS = frozenset({"colab", "tlab"})

COMMANDCODE_MODEL_WHITELIST = frozenset({"deepseek/deepseek-v4.1-flash"})
COMMANDCODE_DEFAULT_MODEL = "deepseek/deepseek-v4.1-flash"
COMMANDCODE_CREDIT_LIMIT_USD = 10.00
COMMANDCODE_SOFT_CAP_USD = 7.50
COMMANDCODE_COOLDOWN_SECONDS = 30 * 60

CODEX_DEFAULT_MODEL = "gpt-6.3-astra"
CODEX_MAX_CALLS_PER_5H = 3
CODEX_WINDOW_SECONDS = 5 * 3600

COLAB_MIN_RESERVE_CU = 50.0

# Rough fallback cost estimates for DeepSeek V4.1 Flash if CLI JSON omits cost.
DS_INPUT_USD_PER_M = 0.15
DS_CACHED_USD_PER_M = 0.003
DS_OUTPUT_USD_PER_M = 0.60

RATE_LIMIT_PATTERNS = (
    re.compile(r"\b429\b"),
    re.compile(r"rate[\s_-]*limit", re.IGNORECASE),
    re.compile(r"usage[\s_-]*limit", re.IGNORECASE),
    re.compile(r"5[\s-]*hour", re.IGNORECASE),
    re.compile(r"too many requests", re.IGNORECASE),
    re.compile(r"quota exceeded", re.IGNORECASE),
    re.compile(r"try again (?:in|later|at)", re.IGNORECASE),
)

COLAB_BALANCE_RE = re.compile(
    r"Current balance:\s*([0-9]+(?:\.[0-9]+)?)\s*compute units",
    re.IGNORECASE,
)

# Exit codes
EXIT_OK = 0
EXIT_ERROR = 1
EXIT_POLICY_BLOCK = 2
EXIT_COOLDOWN = 3


def utc_now() -> dt.datetime:
    return dt.datetime.now(dt.timezone.utc)


def iso_format(ts: dt.datetime) -> str:
    return ts.astimezone(dt.timezone.utc).isoformat().replace("+00:00", "Z")


def parse_iso(value: str | None) -> dt.datetime | None:
    if not value:
        return None
    normalized = value.replace("Z", "+00:00")
    parsed = dt.datetime.fromisoformat(normalized)
    if parsed.tzinfo is None:
        parsed = parsed.replace(tzinfo=dt.timezone.utc)
    return parsed.astimezone(dt.timezone.utc)


def default_budget() -> dict[str, Any]:
    return {
        "colab": {
            "balance_cu": 0.0,
            "last_checked_iso": None,
            "reserve_floor_cu": COLAB_MIN_RESERVE_CU,
            "spent_cu": 0.0,
        },
        "commandcode": {
            "plan": "Go ($1/mo -> $10 credit)",
            "credit_limit_usd": COMMANDCODE_CREDIT_LIMIT_USD,
            "soft_cap_usd": COMMANDCODE_SOFT_CAP_USD,
            "spent_usd": 0.0,
            "calls": 0,
            "allowed_models": sorted(COMMANDCODE_MODEL_WHITELIST),
            "cooling_until_iso": None,
        },
        "codex": {
            "plan": "ChatGPT Plus ($20/mo)",
            "default_model": CODEX_DEFAULT_MODEL,
            "max_calls_per_5h": CODEX_MAX_CALLS_PER_5H,
            "call_timestamps_iso": [],
            "cooling_until_iso": None,
        },
        "antigravity": {
            "mode": "Orchestrator (Gemini Neon + Gemini Helium)",
            "notes": "CTO, architecture, SVG logo, unslop audits, tlab/colab orchestration.",
        },
    }


def default_board() -> dict[str, Any]:
    return {"project": "Linsang", "lab": "Twarga AI Labs", "tasks": []}


def get_lab_dir(root: Path) -> Path:
    env_dir = os.environ.get("LABCTL_HOME")
    if env_dir:
        return Path(env_dir)
    return root / ".lab"


def read_json(path: Path, default: Any) -> Any:
    if not path.exists():
        return default
    with path.open("r", encoding="utf-8") as fh:
        return json.load(fh)


def write_json(path: Path, data: Any) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    tmp = path.with_suffix(path.suffix + ".tmp")
    with tmp.open("w", encoding="utf-8") as fh:
        json.dump(data, fh, indent=2, sort_keys=False)
        fh.write("\n")
    tmp.replace(path)


def append_runlog(lab_dir: Path, event: dict[str, Any]) -> None:
    lab_dir.mkdir(parents=True, exist_ok=True)
    log_path = lab_dir / "RUNLOG.jsonl"
    record = {"ts": iso_format(utc_now()), **event}
    with log_path.open("a", encoding="utf-8") as fh:
        fh.write(json.dumps(record, sort_keys=False) + "\n")


def find_task(board: dict[str, Any], task_id: str) -> dict[str, Any] | None:
    for task in board.get("tasks", []):
        if task.get("id") == task_id:
            return task
    return None


def prune_codex_timestamps(
    timestamps: list[str], now: dt.datetime
) -> list[dt.datetime]:
    cutoff = now - dt.timedelta(seconds=CODEX_WINDOW_SECONDS)
    recent: list[dt.datetime] = []
    for raw in timestamps:
        parsed = parse_iso(raw)
        if parsed is not None and parsed > cutoff:
            recent.append(parsed)
    return sorted(recent)


def parse_colab_usage(output: str) -> float:
    match = COLAB_BALANCE_RE.search(output)
    if not match:
        raise ValueError(f"Could not parse Colab compute unit balance from output: {output!r}")
    return float(match.group(1))


def detect_rate_limit(text: str) -> bool:
    return any(pat.search(text) for pat in RATE_LIMIT_PATTERNS)


def estimate_commandcode_cost(stdout_text: str) -> float:
    """Best-effort parse of cost or token usage from Command Code NDJSON output."""
    total_cost = 0.0
    found_explicit_cost = False
    for line in stdout_text.splitlines():
        line = line.strip()
        if not line.startswith("{"):
            continue
        try:
            obj = json.loads(line)
        except json.JSONDecodeError:
            continue
        if not isinstance(obj, dict):
            continue
        for key in ("cost_usd", "total_cost_usd", "cost"):
            val = obj.get(key)
            if isinstance(val, (int, float)) and val >= 0:
                total_cost = float(val)
                found_explicit_cost = True
        usage = obj.get("usage")
        if not found_explicit_cost and isinstance(usage, dict):
            if isinstance(usage.get("cost"), (int, float)):
                total_cost = float(usage["cost"])
                found_explicit_cost = True
            else:
                inp = float(usage.get("input_tokens", usage.get("inputTokens", 0)) or 0)
                cached = float(
                    usage.get(
                        "cached_tokens",
                        usage.get("cache_read_tokens", usage.get("cacheReadTokens", 0)),
                    )
                    or 0
                )
                out = float(usage.get("output_tokens", usage.get("outputTokens", 0)) or 0)
                billable_in = max(0.0, inp - cached)
                est = (
                    (billable_in * DS_INPUT_USD_PER_M)
                    + (cached * DS_CACHED_USD_PER_M)
                    + (out * DS_OUTPUT_USD_PER_M)
                ) / 1_000_000.0
                if est > total_cost:
                    total_cost = est
    return round(total_cost, 6)


def evaluate_policy(
    board: dict[str, Any],
    budget: dict[str, Any],
    task_id: str,
    provider: str,
    model: str | None = None,
    override_budget: bool = False,
    now: dt.datetime | None = None,
) -> tuple[int, str]:
    """Return (exit_code, message) describing whether execution is allowed."""
    now = now or utc_now()
    prov = provider.strip().lower()
    task = find_task(board, task_id)
    if task is None:
        return EXIT_POLICY_BLOCK, f"POLICY BLOCK: unknown task id '{task_id}'."

    category = str(task.get("category", "")).strip().lower()

    # Rule 1: Non-bypassable TOS Firewall
    if category in ML_RESTRICTED_CATEGORIES and prov in ML_BLOCKED_PROVIDERS:
        return (
            EXIT_POLICY_BLOCK,
            (
                f"TOS FIREWALL BLOCK: task '{task_id}' has category '{category}'. "
                f"Provider '{prov}' is strictly forbidden on ML data/reward/training tasks. "
                f"Allowed providers: {sorted(ML_ALLOWED_PROVIDERS)}."
            ),
        )

    # Rule 2: Command Code strict model whitelist
    if prov == "commandcode":
        selected_model = (model or COMMANDCODE_DEFAULT_MODEL).strip()
        if selected_model not in COMMANDCODE_MODEL_WHITELIST:
            return (
                EXIT_POLICY_BLOCK,
                (
                    f"MODEL WHITELIST BLOCK: '{selected_model}' is not allowed on commandcode. "
                    f"Allowed: {sorted(COMMANDCODE_MODEL_WHITELIST)}."
                ),
            )
        cc_budget = budget.get("commandcode", {})
        cc_cooling = parse_iso(cc_budget.get("cooling_until_iso"))
        if cc_cooling is not None and cc_cooling > now:
            return (
                EXIT_COOLDOWN,
                (
                    f"COOLDOWN: commandcode is paused until {iso_format(cc_cooling)} "
                    "(respecting rate-limit window; no retry)."
                ),
            )
        spent = float(cc_budget.get("spent_usd", 0.0))
        soft_cap = float(cc_budget.get("soft_cap_usd", COMMANDCODE_SOFT_CAP_USD))
        if spent >= soft_cap and not override_budget:
            return (
                EXIT_POLICY_BLOCK,
                (
                    f"BUDGET BLOCK: commandcode spend ${spent:.4f} has reached soft cap "
                    f"${soft_cap:.2f} (limit ${COMMANDCODE_CREDIT_LIMIT_USD:.2f}). "
                    "Pass --override-budget only with explicit owner approval."
                ),
            )

    # Rule 3: Codex rolling 5h cap & cooldown
    if prov == "codex":
        cx_budget = budget.get("codex", {})
        cooling_until = parse_iso(cx_budget.get("cooling_until_iso"))
        if cooling_until is not None and cooling_until > now:
            return (
                EXIT_COOLDOWN,
                (
                    f"COOLDOWN: codex is paused until {iso_format(cooling_until)} "
                    "(respecting rate-limit window; no retry)."
                ),
            )
        recent = prune_codex_timestamps(cx_budget.get("call_timestamps_iso", []), now)
        max_calls = int(cx_budget.get("max_calls_per_5h", CODEX_MAX_CALLS_PER_5H))
        if len(recent) >= max_calls:
            reset_at = recent[0] + dt.timedelta(seconds=CODEX_WINDOW_SECONDS)
            return (
                EXIT_COOLDOWN,
                (
                    f"COOLDOWN: codex reached {len(recent)}/{max_calls} calls in the rolling "
                    f"5h window. Next slot opens at {iso_format(reset_at)}."
                ),
            )

    # Rule 4: Colab minimum reserve floor
    if prov == "colab":
        cb_budget = budget.get("colab", {})
        balance = float(cb_budget.get("balance_cu", 0.0))
        floor = float(cb_budget.get("reserve_floor_cu", COLAB_MIN_RESERVE_CU))
        if balance < floor and not override_budget:
            return (
                EXIT_POLICY_BLOCK,
                (
                    f"BUDGET BLOCK: colab balance {balance:.2f} CU is below reserve floor "
                    f"{floor:.2f} CU."
                ),
            )

    return EXIT_OK, f"ALLOWED: task '{task_id}' ({category}) -> provider '{prov}'."


def cmd_init(args: argparse.Namespace) -> int:
    lab_dir = get_lab_dir(args.root)
    lab_dir.mkdir(parents=True, exist_ok=True)
    for sub in ("prompts", "reviews", "tmp"):
        (lab_dir / sub).mkdir(exist_ok=True)

    board_path = lab_dir / "BOARD.json"
    budget_path = lab_dir / "BUDGET.json"
    log_path = lab_dir / "RUNLOG.jsonl"
    handoff_path = lab_dir / "HANDOFF.md"

    if not board_path.exists():
        write_json(board_path, default_board())
    if not budget_path.exists():
        write_json(budget_path, default_budget())
    if not log_path.exists():
        log_path.touch()
    if not handoff_path.exists():
        handoff_path.write_text(
            "# Twarga AI Labs — Linsang Handoff\n\nInitialized. Run `./tools/labctl.py status`.\n",
            encoding="utf-8",
        )

    print(f"Initialized lab governor state at {lab_dir}")
    return EXIT_OK


def cmd_sync_colab(args: argparse.Namespace) -> int:
    lab_dir = get_lab_dir(args.root)
    budget_path = lab_dir / "BUDGET.json"
    budget = read_json(budget_path, default_budget())

    try:
        proc = subprocess.run(
            ["colab", "usage"],
            stdin=subprocess.DEVNULL,
            capture_output=True,
            text=True,
            timeout=30,
            check=False,
        )
    except (FileNotFoundError, subprocess.TimeoutExpired) as exc:
        print(f"ERROR: failed to run `colab usage`: {exc}", file=sys.stderr)
        return EXIT_ERROR

    combined = f"{proc.stdout}\n{proc.stderr}"
    if proc.returncode != 0:
        print(f"ERROR: `colab usage` exited {proc.returncode}: {combined.strip()}", file=sys.stderr)
        return EXIT_ERROR

    try:
        balance = parse_colab_usage(combined)
    except ValueError as exc:
        print(f"ERROR: {exc}", file=sys.stderr)
        return EXIT_ERROR

    prev_balance = float(budget.get("colab", {}).get("balance_cu", 0.0))
    now_iso = iso_format(utc_now())
    cb = budget.setdefault("colab", default_budget()["colab"])
    if prev_balance > 0 and balance < prev_balance:
        cb["spent_cu"] = round(float(cb.get("spent_cu", 0.0)) + (prev_balance - balance), 2)
    cb["balance_cu"] = round(balance, 2)
    cb["last_checked_iso"] = now_iso
    cb.setdefault("reserve_floor_cu", COLAB_MIN_RESERVE_CU)

    write_json(budget_path, budget)
    append_runlog(
        lab_dir,
        {"event": "sync_colab", "balance_cu": cb["balance_cu"], "spent_cu": cb["spent_cu"]},
    )
    print(f"Colab balance synced: {cb['balance_cu']:.2f} CU (reserve floor: {cb['reserve_floor_cu']:.2f} CU)")
    return EXIT_OK


def select_next_task(
    board: dict[str, Any], budget: dict[str, Any], now: dt.datetime | None = None
) -> dict[str, Any] | None:
    now = now or utc_now()
    tasks = board.get("tasks", [])
    # Prefer in_progress tasks first, then pending tasks in board order.
    ordered = [t for t in tasks if t.get("status") == "in_progress"] + [
        t for t in tasks if t.get("status") == "pending"
    ]
    for task in ordered:
        worker = str(task.get("assigned_worker", "")).strip().lower()
        if worker in ("antigravity", "tlab", ""):
            return task
        code, _ = evaluate_policy(board, budget, task["id"], worker, now=now)
        if code == EXIT_OK:
            return task
    return None


def cmd_status(args: argparse.Namespace) -> int:
    lab_dir = get_lab_dir(args.root)
    board = read_json(lab_dir / "BOARD.json", default_board())
    budget = read_json(lab_dir / "BUDGET.json", default_budget())
    now = utc_now()

    cb = budget.get("colab", {})
    cc = budget.get("commandcode", {})
    cx = budget.get("codex", {})
    recent_codex = prune_codex_timestamps(cx.get("call_timestamps_iso", []), now)
    cooling_until = parse_iso(cx.get("cooling_until_iso"))
    if cooling_until and cooling_until > now:
        codex_state = f"COOLING until {iso_format(cooling_until)}"
    else:
        codex_state = "READY"
    cc_cooling_until = parse_iso(cc.get("cooling_until_iso"))
    if cc_cooling_until and cc_cooling_until > now:
        cc_state = f"COOLING until {iso_format(cc_cooling_until)}"
    else:
        cc_state = "READY"

    tasks = board.get("tasks", [])
    counts: dict[str, int] = {}
    for t in tasks:
        st = t.get("status", "pending")
        counts[st] = counts.get(st, 0) + 1

    nxt = select_next_task(board, budget, now=now)
    next_line = f"{nxt['id']} [{nxt.get('assigned_worker')}] {nxt['title']}" if nxt else "(none unblocked)"

    lines = [
        "+------------------------------------------------------------------+",
        "|  Twarga AI Labs :: Linsang Lab Governor (labctl)                 |",
        "+------------------------------------------------------------------+",
        f"|  TOS Firewall : ENFORCED (ml_data/ml_reward/ml_train -> local)   |",
        f"|  CC Whitelist : {', '.join(sorted(COMMANDCODE_MODEL_WHITELIST)):<48}|",
        "+------------------------------------------------------------------+",
        f"|  Colab CUs    : {float(cb.get('balance_cu', 0.0)):>7.2f} CU  (floor {float(cb.get('reserve_floor_cu', COLAB_MIN_RESERVE_CU)):.1f} CU, spent {float(cb.get('spent_cu', 0.0)):.2f}) |",
        f"|  CommandCode  : ${float(cc.get('spent_usd', 0.0)):>6.4f} / ${float(cc.get('soft_cap_usd', COMMANDCODE_SOFT_CAP_USD)):.2f} soft cap ({int(cc.get('calls', 0))} calls) [{cc_state}]",
        f"|  Codex Astra  : {len(recent_codex)}/{int(cx.get('max_calls_per_5h', CODEX_MAX_CALLS_PER_5H))} calls (5h)  [{codex_state}]",
        f"|  tlab Server  : UNLIMITED ($0)                                   |",
        "+------------------------------------------------------------------+",
        f"|  Tasks        : {len(tasks)} total | done={counts.get('done', 0)} in_progress={counts.get('in_progress', 0)} pending={counts.get('pending', 0)} blocked={counts.get('blocked', 0)}",
        f"|  Next Ready   : {next_line}",
        "+------------------------------------------------------------------+",
    ]
    print("\n".join(lines))
    return EXIT_OK


def cmd_next(args: argparse.Namespace) -> int:
    lab_dir = get_lab_dir(args.root)
    board = read_json(lab_dir / "BOARD.json", default_board())
    budget = read_json(lab_dir / "BUDGET.json", default_budget())
    nxt = select_next_task(board, budget)
    if nxt is None:
        print("No unblocked task available.")
        return EXIT_COOLDOWN
    print(json.dumps(nxt, indent=2))
    return EXIT_OK


def cmd_check_policy(args: argparse.Namespace) -> int:
    lab_dir = get_lab_dir(args.root)
    board = read_json(lab_dir / "BOARD.json", default_board())
    budget = read_json(lab_dir / "BUDGET.json", default_budget())
    code, msg = evaluate_policy(
        board,
        budget,
        args.task,
        args.provider,
        model=args.model,
        override_budget=args.override_budget,
    )
    print(msg)
    if code != EXIT_OK:
        append_runlog(
            lab_dir,
            {
                "event": "policy_block",
                "task": args.task,
                "provider": args.provider,
                "model": args.model,
                "reason": msg,
            },
        )
    return code


def worktree_path_for(root: Path, task_id: str) -> Path:
    safe_id = re.sub(r"[^A-Za-z0-9._-]+", "-", task_id.strip())
    return root / ".lab" / "worktrees" / safe_id


def ensure_worktree(root: Path, task_id: str) -> Path:
    wt_path = worktree_path_for(root, task_id)
    if wt_path.exists():
        return wt_path
    wt_path.parent.mkdir(parents=True, exist_ok=True)
    branch = f"task/{task_id}"
    branch_check = subprocess.run(
        ["git", "show-ref", "--verify", "--quiet", f"refs/heads/{branch}"],
        cwd=str(root),
        check=False,
    )
    if branch_check.returncode == 0:
        cmd = ["git", "worktree", "add", str(wt_path), branch]
    else:
        cmd = ["git", "worktree", "add", "-b", branch, str(wt_path), "HEAD"]
    res = subprocess.run(cmd, cwd=str(root), capture_output=True, text=True, check=False)
    if res.returncode != 0:
        raise RuntimeError(f"git worktree add failed: {res.stderr.strip()}")
    return wt_path


def build_commandcode_cmd(prompt_text: str, model: str, read_only: bool) -> list[str]:
    cmd = ["commandcode", "-p", prompt_text, "-m", model, "--output-format", "json"]
    if read_only:
        cmd.extend(["--permission-mode", "plan"])
    else:
        cmd.extend(["-t", "--permission-mode", "yolo"])
    return cmd


def cmd_dispatch(args: argparse.Namespace) -> int:
    lab_dir = get_lab_dir(args.root)
    board_path = lab_dir / "BOARD.json"
    budget_path = lab_dir / "BUDGET.json"
    board = read_json(board_path, default_board())
    budget = read_json(budget_path, default_budget())

    prov = args.provider.strip().lower()
    if prov not in ("codex", "commandcode"):
        print(
            f"ERROR: dispatch supports 'codex' or 'commandcode' (got '{args.provider}').",
            file=sys.stderr,
        )
        return EXIT_POLICY_BLOCK

    model = args.model
    if prov == "codex" and not model:
        model = CODEX_DEFAULT_MODEL
    if prov == "commandcode" and not model:
        model = COMMANDCODE_DEFAULT_MODEL

    code, msg = evaluate_policy(
        board,
        budget,
        args.task,
        prov,
        model=model,
        override_budget=args.override_budget,
    )
    if code != EXIT_OK:
        print(msg, file=sys.stderr)
        append_runlog(
            lab_dir,
            {
                "event": "dispatch_blocked",
                "task": args.task,
                "provider": prov,
                "model": model,
                "reason": msg,
            },
        )
        return code

    prompt_path = Path(args.prompt_file)
    if not prompt_path.exists():
        print(f"ERROR: prompt file not found: {prompt_path}", file=sys.stderr)
        return EXIT_ERROR
    prompt_text = prompt_path.read_text(encoding="utf-8")

    output_path = Path(args.output) if args.output else None
    if output_path:
        output_path.parent.mkdir(parents=True, exist_ok=True)

    now = utc_now()
    workdir = args.root
    if args.worktree:
        try:
            workdir = ensure_worktree(args.root, args.task)
        except RuntimeError as exc:
            print(f"ERROR: {exc}", file=sys.stderr)
            return EXIT_ERROR

    if prov == "codex":
        sandbox = "read-only" if args.read_only else "workspace-write"
        cmd = ["codex", "exec", "-m", model, "-s", sandbox, "-C", str(workdir)]
        if output_path:
            cmd.extend(["-o", str(output_path)])
        cmd.append("-")
        proc = subprocess.run(
            cmd,
            input=prompt_text,
            capture_output=True,
            text=True,
            cwd=str(workdir),
            check=False,
        )
        combined = f"{proc.stdout}\n{proc.stderr}"
        # Reload latest budget immediately before updating to avoid parallel-dispatch clobber.
        budget = read_json(budget_path, default_budget())
        cx = budget.setdefault("codex", default_budget()["codex"])
        recent = [iso_format(t) for t in prune_codex_timestamps(cx.get("call_timestamps_iso", []), now)]
        recent.append(iso_format(now))
        cx["call_timestamps_iso"] = recent

        if detect_rate_limit(combined) and proc.returncode != 0:
            cooling_until = now + dt.timedelta(seconds=CODEX_WINDOW_SECONDS)
            cx["cooling_until_iso"] = iso_format(cooling_until)
            write_json(budget_path, budget)
            append_runlog(
                lab_dir,
                {
                    "event": "codex_rate_limited",
                    "task": args.task,
                    "model": model,
                    "cooling_until": cx["cooling_until_iso"],
                    "returncode": proc.returncode,
                },
            )
            print(
                f"COOLDOWN: codex hit rate limit; paused until {cx['cooling_until_iso']} (no retry).",
                file=sys.stderr,
            )
            return EXIT_COOLDOWN

        write_json(budget_path, budget)
        if proc.returncode != 0:
            append_runlog(
                lab_dir,
                {
                    "event": "dispatch_failed",
                    "task": args.task,
                    "provider": prov,
                    "model": model,
                    "returncode": proc.returncode,
                    "stderr_tail": proc.stderr[-500:],
                },
            )
            print(f"ERROR: codex exited {proc.returncode}:\n{proc.stderr[-1200:]}", file=sys.stderr)
            return proc.returncode

        if output_path and not output_path.exists() and proc.stdout.strip():
            output_path.write_text(proc.stdout, encoding="utf-8")

        board = read_json(board_path, default_board())
        task = find_task(board, args.task)
        if task and task.get("status") == "pending":
            task["status"] = "in_progress"
            write_json(board_path, board)

        append_runlog(
            lab_dir,
            {
                "event": "dispatch_ok",
                "task": args.task,
                "provider": prov,
                "model": model,
                "output": str(output_path) if output_path else None,
            },
        )
        print(f"codex dispatch succeeded for {args.task} -> {output_path or 'stdout'}")
        return EXIT_OK

    # commandcode path
    cmd = build_commandcode_cmd(prompt_text, model, args.read_only)
    proc = subprocess.run(
        cmd,
        stdin=subprocess.DEVNULL,
        capture_output=True,
        text=True,
        cwd=str(workdir),
        check=False,
    )
    combined = f"{proc.stdout}\n{proc.stderr}"
    if detect_rate_limit(combined) and proc.returncode != 0:
        # Reload latest budget immediately before updating to avoid parallel-dispatch clobber.
        budget = read_json(budget_path, default_budget())
        cc = budget.setdefault("commandcode", default_budget()["commandcode"])
        cooling_until = now + dt.timedelta(seconds=COMMANDCODE_COOLDOWN_SECONDS)
        cc["cooling_until_iso"] = iso_format(cooling_until)
        write_json(budget_path, budget)
        append_runlog(
            lab_dir,
            {
                "event": "commandcode_rate_limited",
                "task": args.task,
                "model": model,
                "cooling_until": cc["cooling_until_iso"],
                "returncode": proc.returncode,
            },
        )
        print(
            f"COOLDOWN: commandcode hit rate limit; paused until {cc['cooling_until_iso']} (no retry).",
            file=sys.stderr,
        )
        return EXIT_COOLDOWN

    # Reload latest budget immediately before updating to avoid parallel-dispatch clobber.
    budget = read_json(budget_path, default_budget())
    est_cost = estimate_commandcode_cost(proc.stdout)
    cc = budget.setdefault("commandcode", default_budget()["commandcode"])
    cc["calls"] = int(cc.get("calls", 0)) + 1
    cc["spent_usd"] = round(float(cc.get("spent_usd", 0.0)) + est_cost, 6)
    write_json(budget_path, budget)

    if output_path:
        output_path.write_text(proc.stdout, encoding="utf-8")

    append_runlog(
        lab_dir,
        {
            "event": "dispatch_ok" if proc.returncode == 0 else "dispatch_failed",
            "task": args.task,
            "provider": prov,
            "model": model,
            "est_cost_usd": est_cost,
            "returncode": proc.returncode,
        },
    )
    if proc.returncode != 0:
        print(f"ERROR: commandcode exited {proc.returncode}:\n{proc.stderr[-1200:]}", file=sys.stderr)
        return proc.returncode

    print(f"commandcode dispatch succeeded for {args.task} (est ${est_cost:.5f})")
    return EXIT_OK


def cmd_record_critic(args: argparse.Namespace) -> int:
    lab_dir = get_lab_dir(args.root)
    board_path = lab_dir / "BOARD.json"
    board = read_json(board_path, default_board())

    builder = args.builder.strip().lower()
    critic = args.critic.strip().lower()
    if builder == critic:
        msg = (
            f"CROSS-FAMILY CRITIC BLOCK: builder '{builder}' cannot grade its own work "
            f"(critic '{critic}'). Use a different model family."
        )
        print(msg, file=sys.stderr)
        append_runlog(lab_dir, {"event": "critic_blocked", "task": args.task, "reason": msg})
        return EXIT_POLICY_BLOCK

    task = find_task(board, args.task)
    if task is None:
        print(f"ERROR: unknown task '{args.task}'", file=sys.stderr)
        return EXIT_POLICY_BLOCK

    verdict = args.verdict.strip().upper()
    if verdict == "PASS":
        task["status"] = "done"
        task["attempts"] = int(task.get("attempts", 0)) + 1
    else:
        task["status"] = "in_progress"
        task["attempts"] = int(task.get("attempts", 0)) + 1

    if args.note:
        task["notes"] = args.note

    write_json(board_path, board)
    append_runlog(
        lab_dir,
        {
            "event": "critic_verdict",
            "task": args.task,
            "builder": builder,
            "critic": critic,
            "verdict": verdict,
            "attempts": task["attempts"],
            "note": args.note,
        },
    )
    print(f"Recorded {verdict} for {args.task} (builder={builder}, critic={critic}, attempts={task['attempts']})")
    return EXIT_OK


def build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(
        prog="labctl",
        description="Twarga AI Labs Linsang budget, TOS-firewall, and task-board governor.",
    )
    parser.add_argument(
        "--root",
        type=Path,
        default=Path(__file__).resolve().parent.parent,
        help="Repository root directory (defaults to parent of tools/).",
    )
    sub = parser.add_subparsers(dest="command", required=True)

    p_init = sub.add_parser("init", help="Initialize .lab/ state files (idempotent).")
    p_init.set_defaults(func=cmd_init)

    p_sync = sub.add_parser("sync-colab", help="Sync live Colab CU balance via `colab usage`.")
    p_sync.set_defaults(func=cmd_sync_colab)

    p_status = sub.add_parser("status", help="Show lab budget, TOS firewall, and task dashboard.")
    p_status.set_defaults(func=cmd_status)

    p_next = sub.add_parser("next", help="Print the next unblocked task as JSON.")
    p_next.set_defaults(func=cmd_next)

    p_check = sub.add_parser("check-policy", help="Dry-run policy & budget check.")
    p_check.add_argument("--task", required=True)
    p_check.add_argument("--provider", required=True)
    p_check.add_argument("--model", default=None)
    p_check.add_argument("--override-budget", action="store_true")
    p_check.set_defaults(func=cmd_check_policy)

    p_dispatch = sub.add_parser("dispatch", help="Run a policy-checked codex or commandcode task.")
    p_dispatch.add_argument("--task", required=True)
    p_dispatch.add_argument("--provider", required=True, choices=["codex", "commandcode"])
    p_dispatch.add_argument("--prompt-file", required=True)
    p_dispatch.add_argument("--model", default=None)
    p_dispatch.add_argument("--read-only", action="store_true")
    p_dispatch.add_argument("--worktree", action="store_true", help="Run inside isolated git worktree .lab/worktrees/<task>.")
    p_dispatch.add_argument("--output", default=None)
    p_dispatch.add_argument("--override-budget", action="store_true")
    p_dispatch.set_defaults(func=cmd_dispatch)

    p_critic = sub.add_parser("record-critic", help="Record a cross-family critic verdict.")
    p_critic.add_argument("--task", required=True)
    p_critic.add_argument("--builder", required=True)
    p_critic.add_argument("--critic", required=True)
    p_critic.add_argument("--verdict", required=True, choices=["PASS", "REJECT"])
    p_critic.add_argument("--note", default="")
    p_critic.set_defaults(func=cmd_record_critic)

    return parser


def main(argv: list[str] | None = None) -> int:
    parser = build_parser()
    args = parser.parse_args(argv)
    return int(args.func(args))


if __name__ == "__main__":
    raise SystemExit(main())
