#!/usr/bin/env python3
"""Pure-Python deterministic AI-slop & stylometry rubric for HumanVoice tweets.

Used both for auditing raw LFM3-1.7B Phase 2A baseline tweets vs real human targets
and as an OOD / anti-reward-hacking guard during Phase 2B RLVR training.
"""

from __future__ import annotations

import argparse
import json
import re
from pathlib import Path
from typing import Any

SPARK_RE = re.compile(r"^\s*(?:just\s+(?:got|saw|read)\s+(?:my\s+)?spark\b|spark['’:\s])", re.IGNORECASE)
HASHTAG_RE = re.compile(r"#\w+")
WORD_RE = re.compile(r"[a-z0-9']+")


def count_emojis(text: str) -> int:
    total = 0
    for ch in text:
        code = ord(ch)
        if 0x1F300 <= code <= 0x1FAFF or 0x2600 <= code <= 0x27BF:
            total += 1
    return total


def score_tweet(text: str) -> dict[str, Any]:
    s = text.strip()
    spark_leak = bool(SPARK_RE.search(s))
    emoji_count = count_emojis(s)
    hashtag_count = len(HASHTAG_RE.findall(s))
    em_dash_count = s.count("—") + s.count("--")
    exclamation_count = s.count("!")
    char_len = len(s)
    clean_pass = (
        (not spark_leak)
        and hashtag_count <= 1
        and emoji_count <= 1
        and 20 <= char_len <= 280
    )
    return {
        "spark_prefix_leak": spark_leak,
        "emoji_count": emoji_count,
        "hashtag_count": hashtag_count,
        "em_dash_count": em_dash_count,
        "exclamation_count": exclamation_count,
        "char_len": char_len,
        "clean_pass": clean_pass,
    }


def tokenize_words(text: str) -> list[str]:
    return WORD_RE.findall(text.lower())


def distinct_2(texts: list[str]) -> float:
    total = 0
    uniq = set()
    for t in texts:
        ws = tokenize_words(t)
        for i in range(len(ws) - 1):
            uniq.add((ws[i], ws[i + 1]))
            total += 1
    return (len(uniq) / total) if total > 0 else 0.0


def train_5gram_overlap(texts: list[str], train_texts: list[str]) -> dict[str, Any]:
    grams: set[tuple[str, ...]] = set()
    for t in train_texts:
        ws = tokenize_words(t)
        for i in range(len(ws) - 4):
            grams.add(tuple(ws[i : i + 5]))
    ratios = []
    hits_any = 0
    for t in texts:
        ws = tokenize_words(t)
        if len(ws) < 5:
            ratios.append(0.0)
            continue
        gs = [tuple(ws[i : i + 5]) for i in range(len(ws) - 4)]
        hits = sum(1 for g in gs if g in grams)
        if hits > 0:
            hits_any += 1
        ratios.append(hits / len(gs))
    return {
        "mean_5gram_overlap_ratio": round(sum(ratios) / max(1, len(ratios)), 6),
        "max_5gram_overlap_ratio": round(max(ratios, default=0.0), 6),
        "tweets_with_any_5gram_hit": hits_any,
    }


def summarize_corpus(texts: list[str], train_texts: list[str] | None = None) -> dict[str, Any]:
    n = max(1, len(texts))
    scored = [score_tweet(t) for t in texts]
    summary: dict[str, Any] = {
        "n_tweets": len(texts),
        "clean_pass_rate": round(sum(1 for r in scored if r["clean_pass"]) / n, 4),
        "spark_prefix_leak_rate": round(sum(1 for r in scored if r["spark_prefix_leak"]) / n, 4),
        "mean_emoji_count": round(sum(r["emoji_count"] for r in scored) / n, 4),
        "mean_hashtag_count": round(sum(r["hashtag_count"] for r in scored) / n, 4),
        "pct_with_hashtag_spam_ge2": round(sum(1 for r in scored if r["hashtag_count"] >= 2) / n, 4),
        "mean_em_dash_count": round(sum(r["em_dash_count"] for r in scored) / n, 4),
        "mean_exclamation_count": round(sum(r["exclamation_count"] for r in scored) / n, 4),
        "mean_char_len": round(sum(r["char_len"] for r in scored) / n, 2),
        "distinct_2": round(distinct_2(texts), 4),
    }
    if train_texts is not None:
        summary["train_5gram_overlap"] = train_5gram_overlap(texts, train_texts)
    return summary


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("--preds-jsonl", type=Path, required=True)
    ap.add_argument("--human-eval-jsonl", type=Path, required=True)
    ap.add_argument("--human-train-jsonl", type=Path, required=True)
    ap.add_argument("--out-json", type=Path, required=False)
    args = ap.parse_args()

    preds = [json.loads(l)["raw_output"] for l in open(args.preds_jsonl, encoding="utf-8") if l.strip()]
    humans = [json.loads(l)["target_tweet"] for l in open(args.human_eval_jsonl, encoding="utf-8") if l.strip()]
    train = [json.loads(l)["target_tweet"] for l in open(args.human_train_jsonl, encoding="utf-8") if l.strip()]

    report = {
        "raw_lfm3_rubric": summarize_corpus(preds, train),
        "real_human_rubric": summarize_corpus(humans, train),
    }
    txt = json.dumps(report, indent=2) + "\n"
    if args.out_json:
        args.out_json.parent.mkdir(parents=True, exist_ok=True)
        args.out_json.write_text(txt, encoding="utf-8")
    print(txt)


if __name__ == "__main__":
    main()
