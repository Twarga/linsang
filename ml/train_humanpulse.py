#!/usr/bin/env python3
"""Train the open-source HumanPulse detector (ModernBERT-base) on Colab L4.

Dataset: poseljacob/tweet-human-vs-ai-v5 (MIT)
  - human_vs_ai_train_v5.jsonl (2,526 rows, 64 authors)
  - human_vs_ai_eval_v5.jsonl  (327 rows, 10 strictly unseen authors)

Protocol:
  - Asserts ZERO author overlap between train and unseen eval.
  - Inner 90/10 train/val split grouped strictly by author (deterministic).
  - Inverse-frequency class-weighted CE, bf16, cosine LR (10% warmup), 5 epochs.
  - Best checkpoint chosen strictly by inner-val AUROC.
  - 1-parameter temperature scaling fit on inner-val logits via NLL minimization.
  - Evaluates ONCE on the 327 unseen-author eval rows.
  - Writes /content/out/humanpulse_ckpt/, /content/out/humanpulse_ckpt.tar.gz,
    and /content/out/humanpulse_metrics.json.
"""

from __future__ import annotations

import json
import math
import os
import random
import tarfile
import time
from collections import Counter
from pathlib import Path

import numpy as np
import torch
import torch.nn as nn
import torch.nn.functional as F
from huggingface_hub import hf_hub_download
from sklearn.metrics import (
    accuracy_score,
    brier_score_loss,
    confusion_matrix,
    f1_score,
    precision_score,
    recall_score,
    roc_auc_score,
)
from torch.utils.data import DataLoader, Dataset
from transformers import AutoModelForSequenceClassification, AutoTokenizer, get_cosine_schedule_with_warmup

DATASET_REPO = "poseljacob/tweet-human-vs-ai-v5"
BASE_MODEL = "answerdotai/ModernBERT-base"
OUT_DIR = Path(os.environ.get("LINSANG_OUT_DIR", "/content/out"))
CKPT_DIR = OUT_DIR / "humanpulse_ckpt"
TAR_PATH = OUT_DIR / "humanpulse_ckpt.tar.gz"
METRICS_PATH = OUT_DIR / "humanpulse_metrics.json"

SEED = 42
MAX_LENGTH = 256
EPOCHS = 5
BATCH_SIZE = 32
LR = 3e-5
WEIGHT_DECAY = 0.01
WARMUP_RATIO = 0.10


def seed_everything(seed: int) -> None:
    random.seed(seed)
    np.random.seed(seed)
    torch.manual_seed(seed)
    if torch.cuda.is_available():
        torch.cuda.manual_seed_all(seed)


def load_jsonl(path: str | Path) -> list[dict]:
    rows = []
    with open(path, "r", encoding="utf-8") as f:
        for line in f:
            line = line.strip()
            if line:
                rows.append(json.loads(line))
    return rows


class TextLabelDataset(Dataset):
    def __init__(self, rows: list[dict], tokenizer, max_length: int) -> None:
        self.texts = [r["text"] for r in rows]
        self.labels = [int(r["label"]) for r in rows]
        self.encodings = tokenizer(
            self.texts,
            truncation=True,
            max_length=max_length,
            padding=False,
        )

    def __len__(self) -> int:
        return len(self.labels)

    def __getitem__(self, idx: int) -> dict:
        return {
            "input_ids": self.encodings["input_ids"][idx],
            "attention_mask": self.encodings["attention_mask"][idx],
            "label": self.labels[idx],
        }


def make_collate_fn(pad_token_id: int):
    def collate(batch: list[dict]) -> dict[str, torch.Tensor]:
        max_len = max(len(x["input_ids"]) for x in batch)
        input_ids = []
        attn_masks = []
        labels = []
        for x in batch:
            pad_len = max_len - len(x["input_ids"])
            input_ids.append(x["input_ids"] + [pad_token_id] * pad_len)
            attn_masks.append(x["attention_mask"] + [0] * pad_len)
            labels.append(x["label"])
        return {
            "input_ids": torch.tensor(input_ids, dtype=torch.long),
            "attention_mask": torch.tensor(attn_masks, dtype=torch.long),
            "labels": torch.tensor(labels, dtype=torch.long),
        }

    return collate


def grouped_author_split(rows: list[dict], val_frac: float = 0.10, seed: int = SEED) -> tuple[list[dict], list[dict]]:
    by_author: dict[str, list[dict]] = {}
    for r in rows:
        by_author.setdefault(str(r["author"]), []).append(r)

    authors = sorted(by_author.keys())
    rng = random.Random(seed)

    # Try deterministic shuffles until inner-val has >= 5 authors, both classes, and ~10% rows.
    # Avoid placing a single mega-author (> target_val_rows) alone as the entire validation set.
    target_val_rows = max(1, int(round(len(rows) * val_frac)))
    for _ in range(200):
        shuffled = authors[:]
        rng.shuffle(shuffled)
        val_authors: set[str] = set()
        val_count = 0
        for a in shuffled:
            a_len = len(by_author[a])
            if a_len > target_val_rows:
                continue
            if val_count >= target_val_rows and len(val_authors) >= 5:
                break
            val_authors.add(a)
            val_count += a_len
        if len(val_authors) < 5:
            continue
        tr = [r for r in rows if str(r["author"]) not in val_authors]
        va = [r for r in rows if str(r["author"]) in val_authors]
        tr_labels = {int(r["label"]) for r in tr}
        va_labels = {int(r["label"]) for r in va}
        if tr_labels == {0, 1} and va_labels == {0, 1}:
            return tr, va
    raise RuntimeError("failed to construct multi-author grouped split with both classes")


@torch.no_grad()
def predict_logits(model, loader, device, use_bf16: bool) -> tuple[np.ndarray, np.ndarray]:
    model.eval()
    all_logits = []
    all_labels = []
    amp_dtype = torch.bfloat16 if use_bf16 else torch.float16
    for batch in loader:
        input_ids = batch["input_ids"].to(device, non_blocking=True)
        attention_mask = batch["attention_mask"].to(device, non_blocking=True)
        with torch.amp.autocast("cuda", dtype=amp_dtype, enabled=device.type == "cuda"):
            out = model(input_ids=input_ids, attention_mask=attention_mask)
            logits = out.logits.float()
        all_logits.append(logits.cpu().numpy())
        all_labels.append(batch["labels"].numpy())
    return np.concatenate(all_logits, axis=0), np.concatenate(all_labels, axis=0)


def fit_temperature(logits: np.ndarray, labels: np.ndarray) -> float:
    logits_t = torch.tensor(logits, dtype=torch.float64)
    labels_t = torch.tensor(labels, dtype=torch.long)

    # Grid search over log-space then refine locally for rock-solid convexity.
    def nll(temp: float) -> float:
        return float(F.cross_entropy(logits_t / temp, labels_t).item())

    grid = np.geomspace(0.25, 5.0, 200)
    best_t = float(min(grid, key=nll))
    lo = max(0.05, best_t / 1.5)
    hi = min(10.0, best_t * 1.5)
    for temp in np.linspace(lo, hi, 200):
        t = float(temp)
        if nll(t) < nll(best_t):
            best_t = t
    return round(best_t, 6)


def softmax_pos_prob(logits: np.ndarray, temperature: float) -> np.ndarray:
    scaled = logits / temperature
    scaled = scaled - scaled.max(axis=1, keepdims=True)
    exps = np.exp(scaled)
    return exps[:, 1] / exps.sum(axis=1)


def compute_ece(probs: np.ndarray, labels: np.ndarray, n_bins: int = 10) -> float:
    bins = np.linspace(0.0, 1.0, n_bins + 1)
    ece = 0.0
    n = len(labels)
    for i in range(n_bins):
        lo, hi = bins[i], bins[i + 1]
        if i == n_bins - 1:
            mask = (probs >= lo) & (probs <= hi)
        else:
            mask = (probs >= lo) & (probs < hi)
        if not np.any(mask):
            continue
        conf = probs[mask].mean()
        # Binary reliability ECE: |mean(p_human) - empirical positive rate| weighted by bin mass.
        ece += abs(float(conf) - float(labels[mask].mean())) * (mask.sum() / n)
    return float(ece)


def main() -> None:
    t0 = time.time()
    seed_everything(SEED)
    OUT_DIR.mkdir(parents=True, exist_ok=True)
    CKPT_DIR.mkdir(parents=True, exist_ok=True)

    device = torch.device("cuda" if torch.cuda.is_available() else "cpu")
    use_bf16 = device.type == "cuda" and torch.cuda.is_bf16_supported()
    print(f"[humanpulse] device={device} bf16={use_bf16} model={BASE_MODEL}")
    if device.type == "cuda":
        print(f"[humanpulse] gpu={torch.cuda.get_device_name(0)}")

    train_path = hf_hub_download(DATASET_REPO, "human_vs_ai_train_v5.jsonl", repo_type="dataset")
    eval_path = hf_hub_download(DATASET_REPO, "human_vs_ai_eval_v5.jsonl", repo_type="dataset")
    ref_summary = None
    try:
        ref_path = hf_hub_download(
            DATASET_REPO, "eval_traces/human_detector_v5_summary.json", repo_type="dataset"
        )
        with open(ref_path, "r", encoding="utf-8") as f:
            ref_summary = json.load(f)
    except Exception as exc:
        print(f"[humanpulse] warning: could not download ref summary: {exc}")

    train_all = load_jsonl(train_path)
    eval_rows = load_jsonl(eval_path)

    train_authors = {str(r["author"]) for r in train_all}
    eval_authors = {str(r["author"]) for r in eval_rows}
    overlap_authors = sorted(train_authors & eval_authors)
    strict_eval_rows = [r for r in eval_rows if str(r["author"]) not in train_authors]
    strict_eval_authors = {str(r["author"]) for r in strict_eval_rows}
    assert strict_eval_rows, "no strictly unseen-author eval rows remain"
    assert not (train_authors & strict_eval_authors), "strict unseen eval leaked author"
    if overlap_authors:
        print(
            f"[humanpulse] NOTE upstream eval contains overlapping author(s) {overlap_authors}; "
            f"primary metrics use strict_unseen_eval ({len(strict_eval_rows)} rows, "
            f"{len(strict_eval_authors)} authors, ZERO overlap); upstream_eval_327 reported separately."
        )

    inner_train, inner_val = grouped_author_split(train_all, val_frac=0.10, seed=SEED)
    inner_train_authors = {str(r["author"]) for r in inner_train}
    inner_val_authors = {str(r["author"]) for r in inner_val}
    assert not (inner_train_authors & inner_val_authors), "inner author leakage"

    tr_counts = Counter(int(r["label"]) for r in inner_train)
    va_counts = Counter(int(r["label"]) for r in inner_val)
    ev_counts = Counter(int(r["label"]) for r in eval_rows)
    strict_ev_counts = Counter(int(r["label"]) for r in strict_eval_rows)
    print(
        f"[humanpulse] split: inner_train={len(inner_train)} ({len(inner_train_authors)} authors, {dict(tr_counts)}) "
        f"inner_val={len(inner_val)} ({len(inner_val_authors)} authors, {dict(va_counts)}) "
        f"strict_unseen_eval={len(strict_eval_rows)} ({len(strict_eval_authors)} authors, {dict(strict_ev_counts)}) "
        f"upstream_eval={len(eval_rows)} ({len(eval_authors)} authors, {dict(ev_counts)})"
    )

    tokenizer = AutoTokenizer.from_pretrained(BASE_MODEL)
    if tokenizer.pad_token_id is None:
        tokenizer.pad_token = tokenizer.eos_token
    collate_fn = make_collate_fn(tokenizer.pad_token_id)

    tr_ds = TextLabelDataset(inner_train, tokenizer, MAX_LENGTH)
    va_ds = TextLabelDataset(inner_val, tokenizer, MAX_LENGTH)
    ev_ds = TextLabelDataset(eval_rows, tokenizer, MAX_LENGTH)
    strict_ev_mask = np.array([str(r["author"]) not in train_authors for r in eval_rows], dtype=bool)

    tr_loader = DataLoader(tr_ds, batch_size=BATCH_SIZE, shuffle=True, collate_fn=collate_fn)
    va_loader = DataLoader(va_ds, batch_size=64, shuffle=False, collate_fn=collate_fn)
    ev_loader = DataLoader(ev_ds, batch_size=64, shuffle=False, collate_fn=collate_fn)

    # Inverse-frequency class weights for balanced gradient signal.
    total_tr = sum(tr_counts.values())
    class_weights = torch.tensor(
        [total_tr / (2.0 * max(1, tr_counts[0])), total_tr / (2.0 * max(1, tr_counts[1]))],
        dtype=torch.float32,
        device=device,
    )
    print(f"[humanpulse] class_weights={class_weights.tolist()}")
    loss_fn = nn.CrossEntropyLoss(weight=class_weights)

    model = AutoModelForSequenceClassification.from_pretrained(
        BASE_MODEL,
        num_labels=2,
        id2label={0: "ai", 1: "human"},
        label2id={"ai": 0, "human": 1},
    ).to(device)

    optimizer = torch.optim.AdamW(model.parameters(), lr=LR, weight_decay=WEIGHT_DECAY)
    total_steps = math.ceil(len(tr_loader) * EPOCHS)
    warmup_steps = int(round(total_steps * WARMUP_RATIO))
    scheduler = get_cosine_schedule_with_warmup(optimizer, warmup_steps, total_steps)
    amp_dtype = torch.bfloat16 if use_bf16 else torch.float16
    scaler = torch.amp.GradScaler("cuda", enabled=(device.type == "cuda" and not use_bf16))

    best_val_auroc = -1.0
    best_epoch = -1
    best_val_logits = None
    best_val_labels = None
    epoch_history = []

    for epoch in range(1, EPOCHS + 1):
        model.train()
        ep_loss = 0.0
        ep_start = time.time()
        for batch in tr_loader:
            optimizer.zero_grad(set_to_none=True)
            input_ids = batch["input_ids"].to(device, non_blocking=True)
            attention_mask = batch["attention_mask"].to(device, non_blocking=True)
            labels = batch["labels"].to(device, non_blocking=True)
            with torch.amp.autocast("cuda", dtype=amp_dtype, enabled=device.type == "cuda"):
                out = model(input_ids=input_ids, attention_mask=attention_mask)
                loss = loss_fn(out.logits, labels)
            if scaler.is_enabled():
                scaler.scale(loss).backward()
                scaler.unscale_(optimizer)
                torch.nn.utils.clip_grad_norm_(model.parameters(), 1.0)
                scaler.step(optimizer)
                scaler.update()
            else:
                loss.backward()
                torch.nn.utils.clip_grad_norm_(model.parameters(), 1.0)
                optimizer.step()
            scheduler.step()
            ep_loss += float(loss.item())

        mean_loss = ep_loss / max(1, len(tr_loader))
        val_logits, val_labels = predict_logits(model, va_loader, device, use_bf16)
        val_probs = softmax_pos_prob(val_logits, 1.0)
        val_preds = (val_probs >= 0.5).astype(np.int64)
        val_auroc = float(roc_auc_score(val_labels, val_probs))
        val_f1 = float(f1_score(val_labels, val_preds))
        val_acc = float(accuracy_score(val_labels, val_preds))
        ep_secs = time.time() - ep_start
        print(
            f"[humanpulse] epoch={epoch}/{EPOCHS} loss={mean_loss:.4f} "
            f"val_auroc={val_auroc:.4f} val_f1={val_f1:.4f} val_acc={val_acc:.4f} ({ep_secs:.1f}s)"
        )
        epoch_history.append(
            {
                "epoch": epoch,
                "train_loss": round(mean_loss, 6),
                "val_auroc": round(val_auroc, 6),
                "val_f1": round(val_f1, 6),
                "val_acc": round(val_acc, 6),
                "seconds": round(ep_secs, 2),
            }
        )
        if val_auroc > best_val_auroc:
            best_val_auroc = val_auroc
            best_epoch = epoch
            best_val_logits = val_logits
            best_val_labels = val_labels
            model.save_pretrained(CKPT_DIR)
            tokenizer.save_pretrained(CKPT_DIR)

    assert best_val_logits is not None and best_val_labels is not None
    temperature = fit_temperature(best_val_logits, best_val_labels)
    best_val_cal_probs = softmax_pos_prob(best_val_logits, temperature)
    best_val_thr = 0.5
    best_val_thr_f1 = -1.0
    for thr in np.linspace(0.15, 0.85, 71):
        cand_f1 = float(f1_score(best_val_labels, (best_val_cal_probs >= thr).astype(np.int64), zero_division=0))
        if cand_f1 > best_val_thr_f1:
            best_val_thr_f1 = cand_f1
            best_val_thr = float(thr)
    best_val_thr = round(best_val_thr, 4)
    val_nll_before = float(
        F.cross_entropy(torch.tensor(best_val_logits, dtype=torch.float64), torch.tensor(best_val_labels)).item()
    )
    val_nll_after = float(
        F.cross_entropy(
            torch.tensor(best_val_logits, dtype=torch.float64) / temperature,
            torch.tensor(best_val_labels),
        ).item()
    )
    with open(CKPT_DIR / "temperature.json", "w", encoding="utf-8") as f:
        json.dump(
            {
                "temperature": temperature,
                "inner_val_f1_threshold": best_val_thr,
                "label_map": {"0": "ai", "1": "human"},
                "max_length": MAX_LENGTH,
                "best_epoch": best_epoch,
                "base_model": BASE_MODEL,
            },
            f,
            indent=2,
        )
        f.write("\n")

    # Reload best checkpoint and evaluate ONCE on strictly unseen eval rows.
    del model
    torch.cuda.empty_cache() if device.type == "cuda" else None
    best_model = AutoModelForSequenceClassification.from_pretrained(CKPT_DIR).to(device)
    eval_logits, eval_labels = predict_logits(best_model, ev_loader, device, use_bf16)
    eval_probs_raw = softmax_pos_prob(eval_logits, 1.0)
    eval_probs = softmax_pos_prob(eval_logits, temperature)

    def summarize_eval(probs_raw: np.ndarray, probs_cal: np.ndarray, labels_arr: np.ndarray, rows_sub: list[dict]) -> dict:
        preds = (probs_cal >= 0.5).astype(np.int64)
        preds_thr = (probs_cal >= best_val_thr).astype(np.int64)
        tn_v, fp_v, fn_v, tp_v = confusion_matrix(labels_arr, preds, labels=[0, 1]).ravel().tolist()
        per_source_auc = {}
        ai_sources = sorted({str(r.get("source")) for r in rows_sub if int(r["label"]) == 0})
        for src in ai_sources:
            idx = np.array([int(r["label"]) == 1 or str(r.get("source")) == src for r in rows_sub], dtype=bool)
            if len(np.unique(labels_arr[idx])) == 2:
                per_source_auc[src] = round(float(roc_auc_score(labels_arr[idx], probs_cal[idx])), 6)
        return {
            "n_rows": int(len(labels_arr)),
            "auroc": round(float(roc_auc_score(labels_arr, probs_cal)), 6),
            "f1": round(float(f1_score(labels_arr, preds)), 6),
            "f1_at_inner_val_threshold": round(float(f1_score(labels_arr, preds_thr)), 6),
            "inner_val_threshold": best_val_thr,
            "accuracy": round(float(accuracy_score(labels_arr, preds)), 6),
            "precision": round(float(precision_score(labels_arr, preds, zero_division=0)), 6),
            "recall": round(float(recall_score(labels_arr, preds, zero_division=0)), 6),
            "brier_uncalibrated": round(float(brier_score_loss(labels_arr, probs_raw)), 6),
            "brier_calibrated": round(float(brier_score_loss(labels_arr, probs_cal)), 6),
            "ece_uncalibrated": round(compute_ece(probs_raw, labels_arr), 6),
            "ece_calibrated": round(compute_ece(probs_cal, labels_arr), 6),
            "confusion_matrix": {"tn": tn_v, "fp": fp_v, "fn": fn_v, "tp": tp_v},
            "per_source_auroc": per_source_auc,
        }

    strict_metrics = summarize_eval(
        eval_probs_raw[strict_ev_mask],
        eval_probs[strict_ev_mask],
        eval_labels[strict_ev_mask],
        strict_eval_rows,
    )
    upstream_metrics = summarize_eval(eval_probs_raw, eval_probs, eval_labels, eval_rows)
    gate_pass = bool(strict_metrics["auroc"] >= 0.90 and strict_metrics["f1"] >= 0.85)
    auroc = strict_metrics["auroc"]
    f1 = strict_metrics["f1"]
    acc = strict_metrics["accuracy"]
    ece_cal = strict_metrics["ece_calibrated"]
    brier_cal = strict_metrics["brier_calibrated"]

    with tarfile.open(TAR_PATH, "w:gz") as tf:
        tf.add(CKPT_DIR, arcname="humanpulse_ckpt")
    tar_mb = TAR_PATH.stat().st_size / (1024 * 1024)

    metrics = {
        "task": "P2-HUMANPULSE",
        "base_model": BASE_MODEL,
        "dataset": DATASET_REPO,
        "license_dataset": "MIT",
        "license_model": "Apache-2.0",
        "seed": SEED,
        "hyperparams": {
            "max_length": MAX_LENGTH,
            "epochs": EPOCHS,
            "batch_size": BATCH_SIZE,
            "lr": LR,
            "weight_decay": WEIGHT_DECAY,
            "warmup_ratio": WARMUP_RATIO,
            "bf16": use_bf16,
            "class_weights": [round(float(x), 6) for x in class_weights.cpu().tolist()],
        },
        "splits": {
            "inner_train_rows": len(inner_train),
            "inner_train_authors": len(inner_train_authors),
            "inner_train_label_counts": {str(k): int(v) for k, v in sorted(tr_counts.items())},
            "inner_val_rows": len(inner_val),
            "inner_val_authors": len(inner_val_authors),
            "inner_val_label_counts": {str(k): int(v) for k, v in sorted(va_counts.items())},
            "strict_unseen_eval_rows": len(strict_eval_rows),
            "strict_unseen_eval_authors": len(strict_eval_authors),
            "strict_unseen_eval_label_counts": {str(k): int(v) for k, v in sorted(strict_ev_counts.items())},
            "strict_author_overlap": 0,
            "upstream_eval_rows": len(eval_rows),
            "upstream_eval_authors": len(eval_authors),
            "upstream_eval_label_counts": {str(k): int(v) for k, v in sorted(ev_counts.items())},
            "upstream_overlap_authors": overlap_authors,
        },
        "best_epoch": best_epoch,
        "best_inner_val_auroc": round(best_val_auroc, 6),
        "temperature_scaling": {
            "temperature": temperature,
            "inner_val_nll_before": round(val_nll_before, 6),
            "inner_val_nll_after": round(val_nll_after, 6),
        },
        "unseen_eval": strict_metrics,
        "upstream_eval_327_includes_overlap": upstream_metrics,
        "gate": {
            "split": "strict_unseen_eval",
            "min_auroc": 0.90,
            "min_f1": 0.85,
            "passed": gate_pass,
        },
        "epoch_history": epoch_history,
        "artifact_tar_mb": round(tar_mb, 2),
        "elapsed_seconds": round(time.time() - t0, 2),
        "reference_dataset_summary": ref_summary,
    }
    with open(METRICS_PATH, "w", encoding="utf-8") as f:
        json.dump(metrics, f, indent=2)
        f.write("\n")

    print(
        f"[humanpulse] DONE strict_unseen({strict_metrics['n_rows']}): auroc={auroc:.4f} f1={f1:.4f} "
        f"acc={acc:.4f} ece={ece_cal:.4f} brier={brier_cal:.4f} | "
        f"upstream_327: auroc={upstream_metrics['auroc']:.4f} f1={upstream_metrics['f1']:.4f} | "
        f"T={temperature:.4f} gate_pass={gate_pass} tar={tar_mb:.1f}MB elapsed={metrics['elapsed_seconds']}s"
    )


if __name__ == "__main__":
    main()
