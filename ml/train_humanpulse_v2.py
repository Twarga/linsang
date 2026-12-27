#!/usr/bin/env python3
"""Train hardened HumanPulse v2 (ModernBERT-base) with raw LFM3-1.7B hard negatives.

Step 1: Load native LiquidAI/LFM3-1.7B (trust_remote_code=False, bf16, use_cache=True),
        run 2-probe sanity check, and generate raw greedy tweets on writer_train_v5.jsonl
        (619 rows, ZERO overlap with the 9 strictly unseen eval authors).
        Saves /content/out/lfm3_raw_train_negatives.jsonl for both HumanPulse v2 and
        HumanVoice on-policy DPO.
Step 2: Free LFM3 VRAM, train ModernBERT-base on human_vs_ai_train_v5.jsonl (2,526 rows)
        + 619 raw LFM3-1.7B negatives (`source="ai_lfm3_raw"`, `label=0`).
Step 3: Evaluate ONCE on:
        - strict_unseen_eval (244 rows, 9 zero-overlap authors)
        - strict_unseen_eval + 53 held-out unseen raw LFM3-1.7B tweets (297 rows)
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
import transformers
from huggingface_hub import hf_hub_download, snapshot_download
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
from transformers import (
    AutoModelForCausalLM,
    AutoModelForSequenceClassification,
    AutoTokenizer,
    get_cosine_schedule_with_warmup,
)

MODEL_ID = "LiquidAI/LFM3-1.7B"
DETECTOR_BASE = "answerdotai/ModernBERT-base"
DATASET_REPO = "poseljacob/tweet-human-vs-ai-v5"
CLOSED_LLM_TOKENS = ("opus", "claude", "gpt", "gemini", "openai", "anthropic")
PERMITTED_TRAIN_SOURCES = frozenset({"human", "ai_writer_v3", "ai_writer_v4", "ai_lfm3_raw"})
PERMITTED_NEG_SOURCES = frozenset({"ai_lfm3_raw"})


def is_closed_llm_source(src: str) -> bool:
    low = src.strip().lower()
    return any(tok in low for tok in CLOSED_LLM_TOKENS)


def validate_permitted_train_rows(rows: list[dict], permitted: frozenset[str] = PERMITTED_TRAIN_SOURCES) -> dict[str, int]:
    counts: dict[str, int] = {}
    for idx, r in enumerate(rows):
        raw_src = r.get("source")
        if raw_src is None or not str(raw_src).strip():
            if int(r.get("label", -1)) == 1 and "human" in permitted:
                src = "human"
            else:
                raise ValueError(f"missing source field in training row index={idx}")
        else:
            src = str(raw_src).strip().lower()
        if is_closed_llm_source(src):
            raise ValueError(f"closed-LLM source blocked in training row index={idx}: {src}")
        if src not in permitted:
            raise ValueError(f"unapproved source in training row index={idx}: {src}")
        counts[src] = counts.get(src, 0) + 1
    if not rows:
        raise ValueError("training row set is empty")
    return dict(sorted(counts.items()))
OUT_DIR = Path(os.environ.get("LINSANG_OUT_DIR", "/content/out"))
RAW_EVAL_PREDS = Path(os.environ.get("RAW_EVAL_PREDS", "/content/raw_lfm3_humanvoice_preds.jsonl"))
CKPT_DIR = OUT_DIR / "humanpulse_v2_ckpt"
TAR_PATH = OUT_DIR / "humanpulse_v2_ckpt.tar.gz"
METRICS_PATH = OUT_DIR / "humanpulse_v2_metrics.json"
NEG_OUT = OUT_DIR / "lfm3_raw_train_negatives.jsonl"
HF_PATH_FILE = Path("/content/hf_lfm3_path.txt")

HUMANVOICE_SYSTEM = (
    "Write one natural, authentic tweet matching the prompt. "
    "Output only the tweet text with no quotes, hashtags spam, or preamble."
)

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


def load_jsonl(path: Path | str) -> list[dict]:
    with open(path, "r", encoding="utf-8") as f:
        return [json.loads(l) for l in f if l.strip()]


def strip_think(text: str) -> str:
    if "</think>" in text:
        text = text.rsplit("</think>", 1)[1]
    if text.lstrip().startswith("<think>"):
        text = text.lstrip()[len("<think>") :]
    return text.strip()


def get_lfm3_local_dir() -> str:
    if HF_PATH_FILE.exists():
        p = HF_PATH_FILE.read_text(encoding="utf-8").strip()
        if p and Path(p).is_dir():
            return p
    snap = snapshot_download(MODEL_ID)
    HF_PATH_FILE.write_text(snap + "\n", encoding="utf-8")
    return snap


def generate_lfm3_train_negatives(w_train_rows: list[dict], local_dir: str) -> list[dict]:
    print(f"[hp-v2] loading {MODEL_ID} from {local_dir} (native transformers={transformers.__version__})", flush=True)
    tok = AutoTokenizer.from_pretrained(local_dir, trust_remote_code=False)
    if not tok.chat_template:
        tok.chat_template = Path(local_dir, "chat_template.jinja").read_text(encoding="utf-8")
    tok.padding_side = "left"
    if tok.pad_token_id is None:
        tok.pad_token = "<|pad|>" if "<|pad|>" in tok.get_vocab() else tok.eos_token
    eos_ids = [tok.eos_token_id] if tok.eos_token_id is not None else []
    im_end_id = tok.convert_tokens_to_ids("<|im_end|>")
    if isinstance(im_end_id, int) and im_end_id >= 0 and im_end_id not in eos_ids:
        eos_ids.append(im_end_id)

    model_dtype = torch.bfloat16 if torch.cuda.get_device_capability(0)[0] >= 8 else torch.float16
    model = AutoModelForCausalLM.from_pretrained(
        local_dir, dtype=model_dtype, device_map="cuda", trust_remote_code=False
    )
    model.eval()

    def gen(prompts: list[str], max_new: int, bs: int = 32) -> list[str]:
        out_texts = []
        stop_set = set(eos_ids) | ({tok.pad_token_id} if tok.pad_token_id is not None else set())
        for start in range(0, len(prompts), bs):
            chunk = prompts[start : start + bs]
            enc = tok(chunk, return_tensors="pt", padding=True, truncation=True, max_length=512).to("cuda")
            plen = enc["input_ids"].shape[1]
            with torch.inference_mode():
                ids = model.generate(
                    **enc,
                    max_new_tokens=max_new,
                    do_sample=False,
                    temperature=None,
                    top_p=None,
                    top_k=None,
                    use_cache=True,
                    eos_token_id=eos_ids,
                    pad_token_id=tok.pad_token_id,
                )
            for i in range(len(chunk)):
                tl = ids[i, plen:].tolist()
                while tl and tl[-1] in stop_set:
                    tl.pop()
                out_texts.append(strip_think(tok.decode(tl, skip_special_tokens=True)))
            if len(prompts) > 4:
                print(f"  [hp-v2] raw LFM3 negs {min(start + bs, len(prompts))}/{len(prompts)}", flush=True)
        return out_texts

    # 2-probe sanity check before generating 619 negatives.
    p1 = tok.apply_chat_template(
        [{"role": "system", "content": "Be concise."}, {"role": "user", "content": "What is 2 + 2? Reply with only the number."}],
        tokenize=False, add_generation_prompt=True, enable_thinking=False,
    )
    p2 = tok.apply_chat_template(
        [{"role": "system", "content": "Output JSON only."}, {"role": "user", "content": 'Output ONLY valid JSON: {"ok": true, "sum": 4}'}],
        tokenize=False, add_generation_prompt=True, enable_thinking=False,
    )
    s1, s2 = gen([p1], 32, 1)[0], gen([p2], 64, 1)[0]
    print(f"[hp-v2] sanity: p1={s1!r} p2={s2!r}", flush=True)
    assert "4" in s1, f"sanity p1 failed: {s1!r}"
    obj = json.loads(s2[s2.find("{") : s2.rfind("}") + 1])
    assert obj.get("ok") is True and obj.get("sum") == 4, f"sanity p2 failed: {s2!r}"

    prompts = [
        tok.apply_chat_template(
            [
                {"role": "system", "content": HUMANVOICE_SYSTEM},
                {"role": "user", "content": r.get("prompt") or f"Write a short tweet about: {r.get('spark', '')}"},
            ],
            tokenize=False,
            add_generation_prompt=True,
            enable_thinking=False,
        )
        for r in w_train_rows
    ]
    texts = gen(prompts, max_new=128, bs=32)

    del model
    torch.cuda.empty_cache()

    negs = []
    with open(NEG_OUT, "w", encoding="utf-8") as f:
        for r, txt in zip(w_train_rows, texts):
            item = {
                "id": f"lfm3_raw_{r['id']}",
                "author": str(r.get("author")),
                "source": "ai_lfm3_raw",
                "label": 0,
                "system": HUMANVOICE_SYSTEM,
                "prompt": r.get("prompt") or f"Write a short tweet about: {r.get('spark', '')}",
                "chosen": str(r["target_tweet"]).strip(),
                "rejected": txt,
                "text": txt,
            }
            if txt.strip():
                negs.append(item)
                f.write(json.dumps(item, ensure_ascii=False) + "\n")
    print(f"[hp-v2] saved {len(negs)} raw LFM3-1.7B train negatives -> {NEG_OUT}", flush=True)
    return negs


class TextLabelDataset(Dataset):
    def __init__(self, rows: list[dict], tokenizer, max_length: int) -> None:
        self.labels = [int(r["label"]) for r in rows]
        self.encodings = tokenizer(
            [str(r["text"]) for r in rows], truncation=True, max_length=max_length, padding=False
        )

    def __len__(self) -> int:
        return len(self.labels)

    def __getitem__(self, idx: int) -> dict:
        return {
            "input_ids": self.encodings["input_ids"][idx],
            "attention_mask": self.encodings["attention_mask"][idx],
            "label": self.labels[idx],
        }


def make_collate_fn(pad_id: int):
    def collate(batch: list[dict]) -> dict[str, torch.Tensor]:
        ml = max(len(x["input_ids"]) for x in batch)
        return {
            "input_ids": torch.tensor([x["input_ids"] + [pad_id] * (ml - len(x["input_ids"])) for x in batch], dtype=torch.long),
            "attention_mask": torch.tensor([x["attention_mask"] + [0] * (ml - len(x["attention_mask"])) for x in batch], dtype=torch.long),
            "labels": torch.tensor([x["label"] for x in batch], dtype=torch.long),
        }

    return collate


def grouped_author_split(rows: list[dict], val_frac: float = 0.10, seed: int = SEED) -> tuple[list[dict], list[dict]]:
    by_author: dict[str, list[dict]] = {}
    for r in rows:
        by_author.setdefault(str(r["author"]), []).append(r)
    authors = sorted(by_author.keys())
    rng = random.Random(seed)
    target_val = max(1, int(round(len(rows) * val_frac)))
    for _ in range(200):
        shuf = authors[:]
        rng.shuffle(shuf)
        val_authors: set[str] = set()
        vc = 0
        for a in shuf:
            al = len(by_author[a])
            if al > target_val:
                continue
            if vc >= target_val and len(val_authors) >= 5:
                break
            val_authors.add(a)
            vc += al
        if len(val_authors) < 5:
            continue
        tr = [r for r in rows if str(r["author"]) not in val_authors]
        va = [r for r in rows if str(r["author"]) in val_authors]
        if {int(r["label"]) for r in tr} == {0, 1} and {int(r["label"]) for r in va} == {0, 1}:
            return tr, va
    raise RuntimeError("failed to construct multi-author split")


@torch.no_grad()
def predict_logits(model, loader, device, amp_dtype) -> tuple[np.ndarray, np.ndarray]:
    model.eval()
    ls, ys = [], []
    for b in loader:
        with torch.amp.autocast("cuda", dtype=amp_dtype, enabled=True):
            out = model(input_ids=b["input_ids"].to(device), attention_mask=b["attention_mask"].to(device))
            ls.append(out.logits.float().cpu().numpy())
        ys.append(b["labels"].numpy())
    return np.concatenate(ls, axis=0), np.concatenate(ys, axis=0)


def fit_temperature(logits: np.ndarray, labels: np.ndarray) -> float:
    lt = torch.tensor(logits, dtype=torch.float64)
    yt = torch.tensor(labels, dtype=torch.long)
    def nll(t: float) -> float:
        return float(F.cross_entropy(lt / t, yt).item())
    grid = np.geomspace(0.25, 5.0, 200)
    best_t = float(min(grid, key=nll))
    for t in np.linspace(max(0.05, best_t / 1.5), min(10.0, best_t * 1.5), 200):
        if nll(float(t)) < nll(best_t):
            best_t = float(t)
    return round(best_t, 6)


def softmax_pos(logits: np.ndarray, t: float) -> np.ndarray:
    s = logits / t
    s -= s.max(axis=1, keepdims=True)
    e = np.exp(s)
    return e[:, 1] / e.sum(axis=1)


def compute_ece(probs: np.ndarray, labels: np.ndarray, n_bins: int = 10) -> float:
    bins = np.linspace(0.0, 1.0, n_bins + 1)
    ece = 0.0
    n = len(labels)
    for i in range(n_bins):
        mask = (probs >= bins[i]) & (probs <= bins[i + 1] if i == n_bins - 1 else probs < bins[i + 1])
        if np.any(mask):
            ece += abs(float(probs[mask].mean()) - float(labels[mask].mean())) * (mask.sum() / n)
    return float(ece)


def summarize_eval(probs_cal: np.ndarray, labels: np.ndarray, rows: list[dict], thr: float) -> dict:
    preds = (probs_cal >= 0.5).astype(np.int64)
    preds_t = (probs_cal >= thr).astype(np.int64)
    tn, fp, fn, tp = confusion_matrix(labels, preds, labels=[0, 1]).ravel().tolist()
    per_src = {}
    for src in sorted({str(r.get("source")) for r in rows if int(r["label"]) == 0}):
        idx = np.array([int(r["label"]) == 1 or str(r.get("source")) == src for r in rows], dtype=bool)
        if len(np.unique(labels[idx])) == 2:
            per_src[src] = round(float(roc_auc_score(labels[idx], probs_cal[idx])), 6)
    return {
        "n_rows": int(len(labels)),
        "auroc": round(float(roc_auc_score(labels, probs_cal)), 6),
        "f1": round(float(f1_score(labels, preds)), 6),
        "f1_at_inner_val_threshold": round(float(f1_score(labels, preds_t)), 6),
        "inner_val_threshold": thr,
        "accuracy": round(float(accuracy_score(labels, preds)), 6),
        "precision": round(float(precision_score(labels, preds, zero_division=0)), 6),
        "recall": round(float(recall_score(labels, preds, zero_division=0)), 6),
        "brier": round(float(brier_score_loss(labels, probs_cal)), 6),
        "ece": round(compute_ece(probs_cal, labels), 6),
        "confusion_matrix": {"tn": tn, "fp": fp, "fn": fn, "tp": tp},
        "per_source_auroc": per_src,
    }


def main() -> None:
    t0 = time.time()
    seed_everything(SEED)
    OUT_DIR.mkdir(parents=True, exist_ok=True)
    CKPT_DIR.mkdir(parents=True, exist_ok=True)
    device = torch.device("cuda")
    amp_dtype = torch.bfloat16 if torch.cuda.get_device_capability(0)[0] >= 8 else torch.float16

    w_train_rows = load_jsonl(hf_hub_download(DATASET_REPO, "writer_train_v5.jsonl", repo_type="dataset"))
    h_train_rows = load_jsonl(hf_hub_download(DATASET_REPO, "human_vs_ai_train_v5.jsonl", repo_type="dataset"))
    h_eval_rows = load_jsonl(hf_hub_download(DATASET_REPO, "human_vs_ai_eval_v5.jsonl", repo_type="dataset"))

    # Strict zero-closed-LLM training firewall: exclude all Opus/Claude/GPT/Gemini/OpenAI/Anthropic rows.
    excluded_closed = sum(1 for r in h_train_rows if is_closed_llm_source(str(r.get("source", ""))))
    h_train_rows = [r for r in h_train_rows if not is_closed_llm_source(str(r.get("source", "")))]
    validate_permitted_train_rows(h_train_rows, PERMITTED_TRAIN_SOURCES)
    print(f"[hp-v2] zero-closed-LLM filter: excluded={excluded_closed} remaining_h_train={len(h_train_rows)}", flush=True)

    # Strict unseen eval authors (exclude upstream @jacob_posel overlap).
    h_train_authors = {str(r["author"]) for r in h_train_rows}
    strict_eval_rows = [r for r in h_eval_rows if str(r["author"]) not in h_train_authors]
    strict_eval_authors = {str(r["author"]) for r in strict_eval_rows}
    if {str(r.get("author")) for r in w_train_rows} & strict_eval_authors:
        raise ValueError("writer_train overlaps unseen eval authors")

    if NEG_OUT.exists() and NEG_OUT.stat().st_size > 0:
        lfm3_negs = load_jsonl(NEG_OUT)
        print(f"[hp-v2] reusing {len(lfm3_negs)} cached raw LFM3 train negatives from {NEG_OUT}", flush=True)
    else:
        local_dir = get_lfm3_local_dir()
        lfm3_negs = generate_lfm3_train_negatives(w_train_rows, local_dir)
    validate_permitted_train_rows(lfm3_negs, PERMITTED_NEG_SOURCES)
    combined_train = h_train_rows + lfm3_negs
    train_source_counts = validate_permitted_train_rows(combined_train, PERMITTED_TRAIN_SOURCES)
    zero_closed_verified = bool(train_source_counts) and all(
        (not is_closed_llm_source(s)) and (s in PERMITTED_TRAIN_SOURCES)
        for s in train_source_counts
    )

    # Optionally load held-out Phase 2A raw LFM3 eval tweets filtered strictly to the 9 unseen authors.
    lfm3_eval_negs: list[dict] = []
    if RAW_EVAL_PREDS.exists():
        for r in load_jsonl(RAW_EVAL_PREDS):
            if str(r.get("author")) in strict_eval_authors and str(r.get("raw_output", "")).strip():
                lfm3_eval_negs.append({"author": str(r["author"]), "source": "ai_lfm3_raw", "label": 0, "text": r["raw_output"]})

    inner_train, inner_val = grouped_author_split(combined_train, val_frac=0.10, seed=SEED)
    tr_counts = Counter(int(r["label"]) for r in inner_train)
    va_counts = Counter(int(r["label"]) for r in inner_val)
    print(
        f"[hp-v2] split: inner_train={len(inner_train)} ({dict(tr_counts)}) "
        f"inner_val={len(inner_val)} ({dict(va_counts)}) "
        f"strict_eval={len(strict_eval_rows)} lfm3_eval_negs={len(lfm3_eval_negs)}",
        flush=True,
    )

    tok = AutoTokenizer.from_pretrained(DETECTOR_BASE)
    if tok.pad_token_id is None:
        tok.pad_token = tok.eos_token
    collate = make_collate_fn(tok.pad_token_id)

    tr_loader = DataLoader(TextLabelDataset(inner_train, tok, MAX_LENGTH), batch_size=BATCH_SIZE, shuffle=True, collate_fn=collate)
    va_loader = DataLoader(TextLabelDataset(inner_val, tok, MAX_LENGTH), batch_size=64, shuffle=False, collate_fn=collate)
    ev_rows_all = strict_eval_rows + lfm3_eval_negs
    ev_loader = DataLoader(TextLabelDataset(ev_rows_all, tok, MAX_LENGTH), batch_size=64, shuffle=False, collate_fn=collate)

    total_tr = sum(tr_counts.values())
    cw = torch.tensor([total_tr / (2.0 * max(1, tr_counts[0])), total_tr / (2.0 * max(1, tr_counts[1]))], dtype=torch.float32, device=device)
    loss_fn = nn.CrossEntropyLoss(weight=cw)
    model = AutoModelForSequenceClassification.from_pretrained(
        DETECTOR_BASE, num_labels=2, id2label={0: "ai", 1: "human"}, label2id={"ai": 0, "human": 1}
    ).to(device)
    opt = torch.optim.AdamW(model.parameters(), lr=LR, weight_decay=WEIGHT_DECAY)
    total_steps = math.ceil(len(tr_loader) * EPOCHS)
    sched = get_cosine_schedule_with_warmup(opt, int(round(total_steps * WARMUP_RATIO)), total_steps)
    scaler = torch.amp.GradScaler("cuda", enabled=(amp_dtype == torch.float16))

    best_auc = -1.0
    best_ep = -1
    best_vl, best_vy = None, None
    history = []
    for ep in range(1, EPOCHS + 1):
        model.train()
        loss_sum = 0.0
        for b in tr_loader:
            opt.zero_grad(set_to_none=True)
            with torch.amp.autocast("cuda", dtype=amp_dtype, enabled=True):
                out = model(input_ids=b["input_ids"].to(device), attention_mask=b["attention_mask"].to(device))
                loss = loss_fn(out.logits, b["labels"].to(device))
            if scaler.is_enabled():
                scaler.scale(loss).backward()
                scaler.unscale_(opt)
                torch.nn.utils.clip_grad_norm_(model.parameters(), 1.0)
                scaler.step(opt)
                scaler.update()
            else:
                loss.backward()
                torch.nn.utils.clip_grad_norm_(model.parameters(), 1.0)
                opt.step()
            sched.step()
            loss_sum += float(loss.item())
        vl, vy = predict_logits(model, va_loader, device, amp_dtype)
        vp = softmax_pos(vl, 1.0)
        va_auc = float(roc_auc_score(vy, vp))
        va_f1 = float(f1_score(vy, (vp >= 0.5).astype(np.int64)))
        print(f"[hp-v2] epoch={ep}/{EPOCHS} loss={loss_sum/len(tr_loader):.4f} val_auroc={va_auc:.4f} val_f1={va_f1:.4f}", flush=True)
        history.append({"epoch": ep, "loss": round(loss_sum / len(tr_loader), 5), "val_auroc": round(va_auc, 5), "val_f1": round(va_f1, 5)})
        if va_auc > best_auc:
            best_auc, best_ep, best_vl, best_vy = va_auc, ep, vl, vy
            model.save_pretrained(CKPT_DIR)
            tok.save_pretrained(CKPT_DIR)

    assert best_vl is not None and best_vy is not None
    temp = fit_temperature(best_vl, best_vy)
    vp_cal = softmax_pos(best_vl, temp)
    best_thr, best_tf1 = 0.5, -1.0
    for thr in np.linspace(0.15, 0.85, 71):
        cf1 = float(f1_score(best_vy, (vp_cal >= thr).astype(np.int64), zero_division=0))
        if cf1 > best_tf1:
            best_tf1, best_thr = cf1, round(float(thr), 4)
    (CKPT_DIR / "temperature.json").write_text(
        json.dumps({"temperature": temp, "inner_val_f1_threshold": best_thr, "max_length": MAX_LENGTH, "base_model": DETECTOR_BASE, "version": "v2_clean_zero_closed_llm"}, indent=2) + "\n",
        encoding="utf-8",
    )

    del model
    torch.cuda.empty_cache()
    best_m = AutoModelForSequenceClassification.from_pretrained(CKPT_DIR).to(device)
    ev_logits, ev_labels = predict_logits(best_m, ev_loader, device, amp_dtype)
    ev_probs = softmax_pos(ev_logits, temp)
    n_s = len(strict_eval_rows)
    strict_res = summarize_eval(ev_probs[:n_s], ev_labels[:n_s], strict_eval_rows, best_thr)
    combined_res = summarize_eval(ev_probs, ev_labels, ev_rows_all, best_thr) if lfm3_eval_negs else None
    open_mask = np.array([not is_closed_llm_source(str(r.get("source", ""))) for r in ev_rows_all], dtype=bool)
    open_rows = [r for r, m in zip(ev_rows_all, open_mask) if m]
    strict_open_plus_lfm3 = summarize_eval(ev_probs[open_mask], ev_labels[open_mask], open_rows, best_thr)
    lfm3_raw_stats = None
    if lfm3_eval_negs:
        lp = ev_probs[n_s:]
        lfm3_raw_stats = {
            "n_unseen_raw_lfm3": len(lfm3_eval_negs),
            "mean_p_human": round(float(lp.mean()), 6),
            "caught_as_ai_rate_p_lt_0_5": round(float((lp < 0.5).mean()), 6),
        }

    if not os.environ.get("HP_SKIP_TAR"):
        with tarfile.open(TAR_PATH, "w:gz") as tf:
            tf.add(CKPT_DIR, arcname="humanpulse_v2_ckpt")

    metrics = {
        "task": "P2-HUMANPULSE-V2-CLEAN",
        "base_model": DETECTOR_BASE,
        "dataset": DATASET_REPO,
        "excluded_closed_llm_train_rows": excluded_closed,
        "zero_closed_llm_train_verified": zero_closed_verified,
        "train_source_counts": train_source_counts,
        "added_lfm3_raw_train_negs": len(lfm3_negs),
        "best_epoch": best_ep,
        "best_inner_val_auroc": round(best_auc, 6),
        "temperature": temp,
        "inner_val_threshold": best_thr,
        "strict_unseen_open_plus_lfm3": strict_open_plus_lfm3,
        "strict_unseen_eval_244_mixed_incl_zero_shot_opus": strict_res,
        "strict_unseen_plus_lfm3_raw": combined_res,
        "lfm3_raw_eval_detection": lfm3_raw_stats,
        "epoch_history": history,
        "artifact_tar_mb": round(TAR_PATH.stat().st_size / (1024 * 1024), 2) if TAR_PATH.exists() else 0.0,
        "elapsed_seconds": round(time.time() - t0, 2),
    }
    METRICS_PATH.write_text(json.dumps(metrics, indent=2) + "\n", encoding="utf-8")
    print(f"[hp-v2] DONE open_plus_lfm3_auroc={strict_open_plus_lfm3['auroc']:.4f} mixed_strict244_auroc={strict_res['auroc']:.4f} lfm3_raw_catch={lfm3_raw_stats} elapsed={metrics['elapsed_seconds']}s", flush=True)


if __name__ == "__main__":
    main()
