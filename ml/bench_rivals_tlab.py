#!/usr/bin/env python3
"""Benchmark cached Q4_K_M models on tlab CPU with identical llama-cli flags (0.00 CU)."""

from __future__ import annotations

import json
import os
import re
import statistics
import subprocess
import time
from pathlib import Path

MODELS_DIR = Path.home() / "llm" / "models"
LLAMA_CLI = Path.home() / "llm" / "llama.cpp" / "build" / "bin" / "llama-cli"
MODELS = [
    ("lfm3_1.7b_q4km", "LFM3-1.7B-Q4_K_M.gguf", "LiquidAI/LFM3-1.7B"),
    ("qwen3.5_2b_q4km", "Qwen3.5-2B-Q4_K_M.gguf", "Qwen/Qwen3.5-2B"),
    ("minicpm5_2b_q4km", "MiniCPM5-2B-Q4_K_M.gguf", "openbmb/MiniCPM5-2B"),
    ("gemma4_e2b_q4km", "gemma-4-E2B-it-Q4_K_M.gguf", "google/gemma-4-E2B-it"),
]
PROMPT = (
    "Explain in three short sentences why a small local language model paired with "
    "deterministic software checks can outperform a much larger model on structured tasks."
)


def parse_metrics(output: str) -> dict[str, float | None]:
    rss_m = re.search(r"MAXRSS_KB=(\d+)", output)
    rss_mib = round(int(rss_m.group(1)) / 1024.0, 1) if rss_m else None

    prompt_tps = None
    gen_tps = None
    # llama-cli format: [ Prompt: 36.7 t/s | Generation: 18.2 t/s ]
    m_pair = re.search(r"Prompt:\s*([\d.]+)\s*t/s\s*\|\s*Generation:\s*([\d.]+)\s*t/s", output)
    if m_pair:
        prompt_tps = float(m_pair.group(1))
        gen_tps = float(m_pair.group(2))
    else:
        m_p = re.search(r"prompt eval time.*?([\d.]+)\s*tokens per second", output)
        m_g = re.search(r"(?<!prompt )eval time.*?([\d.]+)\s*tokens per second", output)
        if m_p:
            prompt_tps = float(m_p.group(1))
        if m_g:
            gen_tps = float(m_g.group(1))

    return {
        "max_rss_mib": rss_mib,
        "prompt_tok_per_sec": prompt_tps,
        "gen_tok_per_sec": gen_tps,
    }


def run_once(model_path: Path) -> tuple[dict[str, float | None], int, float]:
    cmd = [
        "/usr/bin/time",
        "-f",
        "MAXRSS_KB=%M",
        str(LLAMA_CLI),
        "-m",
        str(model_path),
        "-c",
        "4096",
        "-b",
        "128",
        "-ub",
        "128",
        "-t",
        "4",
        "-n",
        "128",
        "--single-turn",
        "--simple-io",
        "--reasoning",
        "off",
        "--no-repack",
        "-p",
        PROMPT,
    ]
    t0 = time.monotonic()
    proc = subprocess.run(
        cmd,
        stdin=subprocess.DEVNULL,
        capture_output=True,
        text=True,
        timeout=240,
        check=False,
    )
    elapsed = round(time.monotonic() - t0, 2)
    combined = (proc.stdout or "") + "\n" + (proc.stderr or "")
    metrics = parse_metrics(combined)
    return metrics, proc.returncode, elapsed


def med(vals: list[float | None]) -> float | None:
    clean = [v for v in vals if v is not None]
    return round(float(statistics.median(clean)), 2) if clean else None


def main() -> None:
    out_path = Path(os.environ.get("OUT_JSON", "/tmp/tlab_cpu_rivals.json"))
    load1, load5, load15 = os.getloadavg()
    rows = []
    for slug, filename, hf_id in MODELS:
        path = MODELS_DIR / filename
        if not path.is_file():
            rows.append({"slug": slug, "file": filename, "hf_id": hf_id, "status": "missing"})
            continue
        size_mb = round(path.stat().st_size / (1024 * 1024), 1)
        print(f"[tlab-rivals] benchmarking {filename} ({size_mb} MiB) ...", flush=True)
        runs = []
        for idx in range(2):
            m, rc, elapsed = run_once(path)
            print(f"  run {idx+1}: rc={rc} elapsed={elapsed}s {m}", flush=True)
            runs.append({"rc": rc, "elapsed_s": elapsed, **m})
        ok_runs = [r for r in runs if r["rc"] == 0]
        rows.append(
            {
                "slug": slug,
                "file": filename,
                "hf_id": hf_id,
                "status": "ok" if ok_runs else "failed",
                "disk_mib": size_mb,
                "median_max_rss_mib": med([r["max_rss_mib"] for r in ok_runs]),
                "median_prompt_tok_per_sec": med([r["prompt_tok_per_sec"] for r in ok_runs]),
                "median_gen_tok_per_sec": med([r["gen_tok_per_sec"] for r in ok_runs]),
                "runs": runs,
            }
        )

    report = {
        "task": "P5-TLAB-CPU-RIVALS",
        "host": "tlab (Intel i7-10610U, 4 physical / 8 logical cores, CPU-only)",
        "flags": "-c 4096 -b 128 -ub 128 -t 4 -n 128 --single-turn --simple-io --reasoning off --no-repack",
        "load_avg_at_start": [round(load1, 2), round(load5, 2), round(load15, 2)],
        "models": rows,
    }
    out_path.parent.mkdir(parents=True, exist_ok=True)
    out_path.write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
    print(f"[tlab-rivals] wrote {out_path}", flush=True)


if __name__ == "__main__":
    main()
