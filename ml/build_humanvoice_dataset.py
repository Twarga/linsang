#!/usr/bin/env python3
"""Build zero-leakage HumanVoice SFT + DPO datasets from poseljacob/tweet-human-vs-ai-v5 (MIT)
and run the deterministic AI-slop rubric audit comparing Phase 2A raw LFM3-1.7B vs real humans.
"""

from __future__ import annotations

import argparse
import json
import sys
import urllib.request
from pathlib import Path
from typing import Any

sys.path.insert(0, str(Path(__file__).resolve().parent))
import humanvoice_rubric as rubric

REPO = "poseljacob/tweet-human-vs-ai-v5"
BASE_URL = f"https://huggingface.co/datasets/{REPO}/resolve/main"
CLOSED_LLM_TOKENS = ("opus", "claude", "gpt", "gemini", "openai", "anthropic")
PERMITTED_DPO_SOURCES = frozenset({"ai_writer_v3", "ai_writer_v4"})
HUMANVOICE_SYSTEM = (
    "Write one natural, authentic tweet matching the prompt. "
    "Output only the tweet text with no quotes, hashtags spam, or preamble."
)


def is_closed_llm_source(src: str) -> bool:
    low = src.strip().lower()
    return any(tok in low for tok in CLOSED_LLM_TOKENS)


def validate_dpo_source(src: str) -> str:
    clean = src.strip().lower()
    if not clean:
        raise ValueError("missing rejected_source in HumanVoice DPO row")
    if is_closed_llm_source(clean):
        raise ValueError(f"closed-LLM source blocked in HumanVoice DPO: {clean}")
    if clean not in PERMITTED_DPO_SOURCES:
        raise ValueError(f"unapproved rejected_source in HumanVoice DPO: {clean}")
    return clean


def fetch(cache_dir: Path, filename: str) -> Path:
    cache_dir.mkdir(parents=True, exist_ok=True)
    dest = cache_dir / filename
    if not dest.exists():
        print(f"[humanvoice] downloading {filename} ...")
        urllib.request.urlretrieve(f"{BASE_URL}/{filename}", dest)
    return dest


def load_jsonl(path: Path) -> list[dict[str, Any]]:
    with open(path, "r", encoding="utf-8") as f:
        return [json.loads(l) for l in f if l.strip()]


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("--out-dir", type=Path, default=Path("out/phase2b_data"))
    ap.add_argument("--baseline-preds", type=Path, required=True)
    args = ap.parse_args()

    cache_dir = args.out_dir / "cache"
    w_train_p = fetch(cache_dir, "writer_train_v5.jsonl")
    w_eval_p = fetch(cache_dir, "writer_eval_v5.jsonl")
    h_train_p = fetch(cache_dir, "human_vs_ai_train_v5.jsonl")
    h_eval_p = fetch(cache_dir, "human_vs_ai_eval_v5.jsonl")

    w_train = load_jsonl(w_train_p)
    w_eval = load_jsonl(w_eval_p)
    h_train = load_jsonl(h_train_p)
    h_eval = load_jsonl(h_eval_p)

    # Identify strictly unseen eval authors (exclude upstream @jacob_posel overlap).
    h_train_authors = {str(r["author"]) for r in h_train}
    h_eval_authors = {str(r["author"]) for r in h_eval}
    strict_unseen_authors = sorted(h_eval_authors - h_train_authors)

    w_train_authors = {str(r.get("author")) for r in w_train}
    assert not (w_train_authors & set(strict_unseen_authors)), "leakage in writer_train vs strict unseen authors"
    assert not (h_train_authors & set(strict_unseen_authors)), "leakage in human_vs_ai_train vs strict unseen authors"

    # 1. SFT dataset from writer_train_v5.jsonl (real human tweets).
    sft_rows = []
    for r in w_train:
        prompt = r.get("prompt") or f"Write a short tweet about: {r.get('spark', '')}"
        target = str(r["target_tweet"]).strip()
        if not target:
            continue
        sft_rows.append(
            {
                "id": f"hv_sft_{r['id']}",
                "author": r.get("author"),
                "system": HUMANVOICE_SYSTEM,
                "prompt": prompt,
                "target_text": target,
            }
        )

    # 2. DPO pairs grouped strictly by group_id inside human_vs_ai_train_v5.jsonl.
    by_group: dict[str, list[dict[str, Any]]] = {}
    for r in h_train:
        by_group.setdefault(str(r["group_id"]), []).append(r)

    dpo_pairs = []
    source_counts: dict[str, int] = {}
    excluded_closed = 0
    for gid, items in sorted(by_group.items()):
        humans = [x for x in items if int(x["label"]) == 1]
        ais = [x for x in items if int(x["label"]) == 0]
        if not humans or not ais:
            continue
        hum = humans[0]
        spark = str(hum.get("spark") or "").strip()
        prompt = f"Write a short, authentic tweet based on this spark: {spark}" if spark else "Write one natural, authentic tweet."
        for idx, ai in enumerate(ais):
            raw_src = str(ai.get("source") or "").strip()
            if not raw_src:
                raise ValueError(f"missing source field in HumanVoice row group={gid} idx={idx}")
            if is_closed_llm_source(raw_src):
                excluded_closed += 1
                continue
            src = validate_dpo_source(raw_src)
            source_counts[src] = source_counts.get(src, 0) + 1
            dpo_pairs.append(
                {
                    "id": f"hv_dpo_{gid}_{idx}",
                    "group_id": gid,
                    "author": hum.get("author"),
                    "rejected_source": src,
                    "system": HUMANVOICE_SYSTEM,
                    "prompt": prompt,
                    "chosen": str(hum["text"]).strip(),
                    "rejected": str(ai["text"]).strip(),
                }
            )
    zero_closed_verified = bool(dpo_pairs) and all(
        str(p.get("rejected_source") or "").strip().lower() in PERMITTED_DPO_SOURCES
        for p in dpo_pairs
    )
    if not zero_closed_verified:
        raise ValueError("HumanVoice DPO provenance verification failed")

    def dump(name: str, items: list[dict[str, Any]]) -> None:
        with open(args.out_dir / name, "w", encoding="utf-8") as f:
            for it in items:
                f.write(json.dumps(it, ensure_ascii=False) + "\n")

    dump("humanvoice_sft_verified.jsonl", sft_rows)
    dump("humanvoice_dpo_pairs.jsonl", dpo_pairs)

    # 3. Audit Phase 2A raw LFM3-1.7B baseline tweets vs real human targets using deterministic rubric.
    raw_texts = [r["raw_output"] for r in load_jsonl(args.baseline_preds)]
    human_eval_texts = [r["target_tweet"] for r in w_eval]
    human_train_texts = [r["target_tweet"] for r in w_train]
    rubric_audit = {
        "raw_lfm3_phase2a": rubric.summarize_corpus(raw_texts, human_train_texts),
        "real_human_eval_71": rubric.summarize_corpus(human_eval_texts, human_train_texts),
    }

    meta = {
        "source_dataset": REPO,
        "source_license": "MIT",
        "sft_rows": len(sft_rows),
        "dpo_pairs": len(dpo_pairs),
        "dpo_rejected_source_counts": dict(sorted(source_counts.items())),
        "excluded_closed_llm_rows": excluded_closed,
        "zero_closed_llm_train_verified": zero_closed_verified,
        "strict_unseen_eval_authors_count": len(strict_unseen_authors),
        "strict_unseen_overlap_with_train": 0,
        "rubric_audit": rubric_audit,
    }
    (args.out_dir / "humanvoice_source_meta.json").write_text(json.dumps(meta, indent=2) + "\n", encoding="utf-8")
    print(f"[humanvoice] wrote {len(sft_rows)} SFT rows and {len(dpo_pairs)} DPO pairs -> {args.out_dir}")
    print("[humanvoice] rubric audit:", json.dumps(rubric_audit, indent=2))


if __name__ == "__main__":
    main()
