#!/usr/bin/env python3
"""Train compact (< 500 KB) LFM3-1.7B hidden-state Probe Heads (Route + Truth).

Exports portable little-endian binary `.lprb` files:
  Offset 0x00: magic   = b"LPRB\\x00\\x00\\x00\\x01" (8 bytes)
  Offset 0x08: in_dim  = u32 LE (2048)
  Offset 0x0C: out_dim = u32 LE
  Offset 0x10: temp    = f32 LE (calibrated softmax temperature)
  Offset 0x14: lbl_len = u32 LE (UTF-8 JSON label array length)
  Offset 0x18: weight  = float16[out_dim * in_dim] LE
  next       : bias    = float16[out_dim] LE
  next       : labels  = UTF-8 JSON array of class names
"""

from __future__ import annotations

import json
import os
import random
import struct
import time
from pathlib import Path

import numpy as np
import torch
import torch.nn as nn
import torch.nn.functional as F
from huggingface_hub import snapshot_download
from sklearn.metrics import accuracy_score, f1_score, roc_auc_score
from transformers import AutoModelForCausalLM, AutoTokenizer

MODEL_ID = "LiquidAI/LFM3-1.7B"
DATA_DIR = Path(os.environ.get("LINSANG_DATA_DIR", "/content/data"))
OUT_DIR = Path(os.environ.get("LINSANG_OUT_DIR", "/content/out"))
HF_PATH_FILE = Path("/content/hf_lfm3_path.txt")

ROUTE_LABELS = ["siteforge_gen", "siteforge_patch", "docvault", "humanvoice", "general"]
TRUTH_LABELS = ["invalid", "valid"]

GENERAL_PROMPTS = [
    "Explain why TCP uses a three-way handshake in plain English.",
    "Summarize the difference between RAM and NVMe SSD storage.",
    "List three ways to reduce latency in a local web server.",
    "What is the boiling point of water at sea level in Celsius?",
    "Compare SQLite and PostgreSQL for a single-user desktop app.",
    "How does a binary search algorithm achieve logarithmic time?",
    "Explain what an index does inside a relational database.",
    "Give two practical examples of using SHA-256 checksums.",
    "Why do modern CPUs rely heavily on L1 and L2 caches?",
    "What is the difference between synchronous and asynchronous I/O?",
    "Explain memory bandwidth in simple terms for a laptop buyer.",
    "Name three advantages of running AI models locally offline.",
    "How does gzip compression reduce text file sizes?",
    "What does UTF-8 encoding mean for ASCII characters?",
    "Explain the difference between a process and a thread.",
    "Why should passwords be hashed with a slow algorithm like Argon2?",
    "Describe what DNS resolves when you open a website.",
    "What is a Merkle tree used for in version control systems?",
    "Compare little-endian and big-endian byte ordering briefly.",
    "Why is floating-point math risky for storing money in cents?",
    "Explain what mmap does when reading a large read-only file.",
    "How does a bloom filter answer membership queries quickly?",
    "What is the purpose of a Makefile or build script?",
    "Explain HTTP 404 versus HTTP 503 status codes.",
    "Summarize how public-key signatures verify file authenticity.",
]


def load_jsonl(path: Path) -> list[dict]:
    with open(path, "r", encoding="utf-8") as f:
        return [json.loads(l) for l in f if l.strip()]


def get_lfm3_local_dir() -> str:
    if HF_PATH_FILE.exists():
        p = HF_PATH_FILE.read_text(encoding="utf-8").strip()
        if p and Path(p).is_dir():
            return p
    snap = snapshot_download(MODEL_ID)
    HF_PATH_FILE.write_text(snap + "\n", encoding="utf-8")
    return snap


def make_general_prompts(n: int, seed: int = 123) -> list[str]:
    rng = random.Random(seed)
    prefixes = ["", "Briefly: ", "In one short paragraph, ", "Question: ", "Help me understand: ", "Quick question — ", "For a beginner, ", "Note: ", "Please explain: ", "Can you clarify: "]
    suffixes = ["", " Keep it concise.", " No jargon please.", " Give one example.", " Answer clearly.", " Use plain words."]
    out = []
    seen = set()
    attempts = 0
    while len(out) < n and attempts < n * 20:
        attempts += 1
        p = f"{rng.choice(prefixes)}{rng.choice(GENERAL_PROMPTS)}{rng.choice(suffixes)}".strip()
        if p not in seen:
            seen.add(p)
            out.append(p)
    return out


@torch.no_grad()
def extract_last_hidden(backbone, tok, texts: list[str], max_len: int = 768, bs: int = 16) -> np.ndarray:
    feats = []
    for start in range(0, len(texts), bs):
        chunk = texts[start : start + bs]
        enc = tok(chunk, return_tensors="pt", padding=True, truncation=True, max_length=max_len).to("cuda")
        out = backbone(input_ids=enc["input_ids"], attention_mask=enc["attention_mask"], use_cache=False)
        # Left-padding means the last token position (-1) is always the final real token.
        h = out.last_hidden_state[:, -1, :].float().cpu().numpy()
        feats.append(h)
    return np.concatenate(feats, axis=0)


def train_linear_probe(X_tr: np.ndarray, y_tr: np.ndarray, X_va: np.ndarray, y_va: np.ndarray, n_classes: int, epochs: int = 250, wd: float = 1e-2) -> tuple[nn.Linear, float, np.ndarray]:
    device = torch.device("cuda" if torch.cuda.is_available() else "cpu")
    in_dim = X_tr.shape[1]
    head = nn.Linear(in_dim, n_classes).to(device)
    xt = torch.tensor(X_tr, dtype=torch.float32, device=device)
    yt = torch.tensor(y_tr, dtype=torch.long, device=device)
    xv = torch.tensor(X_va, dtype=torch.float32, device=device)
    yv = torch.tensor(y_va, dtype=torch.long, device=device)

    opt = torch.optim.AdamW(head.parameters(), lr=5e-3, weight_decay=wd)
    for _ in range(epochs):
        opt.zero_grad(set_to_none=True)
        loss = F.cross_entropy(head(xt), yt)
        loss.backward()
        opt.step()
    with torch.no_grad():
        val_logits = head(xv).cpu().numpy()
    lt = torch.tensor(val_logits, dtype=torch.float64)
    yt_v = torch.tensor(y_va, dtype=torch.long)
    grid = np.geomspace(0.25, 5.0, 150)
    best_t = float(min(grid, key=lambda t: float(F.cross_entropy(lt / t, yt_v).item())))
    return head.cpu(), round(best_t, 6), val_logits


def export_lprb(head: nn.Linear, temperature: float, labels: list[str], out_path: Path) -> int:
    w = head.weight.detach().to(torch.float16).contiguous().numpy()  # [out_dim, in_dim]
    b = head.bias.detach().to(torch.float16).contiguous().numpy()    # [out_dim]
    lbl_bytes = json.dumps(labels).encode("utf-8")
    header = struct.pack("<8sIIfI", b"LPRB\x00\x00\x00\x01", int(w.shape[1]), int(w.shape[0]), float(temperature), len(lbl_bytes))
    blob = header + w.tobytes() + b.tobytes() + lbl_bytes
    out_path.write_bytes(blob)
    return len(blob)


def main() -> None:
    t0 = time.time()
    OUT_DIR.mkdir(parents=True, exist_ok=True)
    rng = random.Random(42)
    local_dir = get_lfm3_local_dir()
    amp_dtype = torch.bfloat16 if torch.cuda.get_device_capability(0)[0] >= 8 else torch.float16

    tok = AutoTokenizer.from_pretrained(local_dir, trust_remote_code=False)
    tok.padding_side = "left"
    if tok.pad_token_id is None:
        tok.pad_token = "<|pad|>" if "<|pad|>" in tok.get_vocab() else tok.eos_token

    sf_sft = load_jsonl(DATA_DIR / "siteforge_sft_verified.jsonl")
    dv_sft = load_jsonl(DATA_DIR / "docvault_sft_verified.jsonl")
    hv_sft = load_jsonl(DATA_DIR / "humanvoice_sft_verified.jsonl")
    sf_dpo = load_jsonl(DATA_DIR / "siteforge_dpo_pairs.jsonl")
    dv_dpo = load_jsonl(DATA_DIR / "docvault_dpo_pairs.jsonl")

    sf_gen = [r["prompt"] for r in sf_sft if r["mode"] == "generate"]
    sf_pat = [r["prompt"] for r in sf_sft if r["mode"] == "patch"]
    dv_p = [r["prompt"] for r in dv_sft]
    hv_p = [r["prompt"] for r in hv_sft]
    gen_p = make_general_prompts(250, seed=123)
    for lst in (sf_gen, sf_pat, dv_p, hv_p, gen_p):
        rng.shuffle(lst)

    route_tr_txt, route_tr_y, route_va_txt, route_va_y = [], [], [], []
    for cls_idx, pool in enumerate((sf_gen, sf_pat, dv_p, hv_p, gen_p)):
        tr_sub, va_sub = pool[:200], pool[200:250]
        route_tr_txt.extend(tr_sub); route_tr_y.extend([cls_idx] * len(tr_sub))
        route_va_txt.extend(va_sub); route_va_y.extend([cls_idx] * len(va_sub))

    # Truth/Validity probe from DPO chosen (valid=1) vs rejected (invalid=0)
    truth_pairs = sf_dpo[:190] + dv_dpo[:190]
    rng.shuffle(truth_pairs)
    tr_p, va_p = truth_pairs[:300], truth_pairs[300:380]
    truth_tr_txt, truth_tr_y, truth_va_txt, truth_va_y = [], [], [], []
    for p in tr_p:
        truth_tr_txt.append(p["chosen"]); truth_tr_y.append(1)
        truth_tr_txt.append(p["rejected"]); truth_tr_y.append(0)
    for p in va_p:
        truth_va_txt.append(p["chosen"]); truth_va_y.append(1)
        truth_va_txt.append(p["rejected"]); truth_va_y.append(0)

    print(f"[probes] loading {MODEL_ID} ({amp_dtype}) ...", flush=True)
    lm = AutoModelForCausalLM.from_pretrained(local_dir, dtype=amp_dtype, device_map="cuda", trust_remote_code=False).eval()
    backbone = lm.model

    X_r_tr = extract_last_hidden(backbone, tok, route_tr_txt, max_len=512, bs=16)
    X_r_va = extract_last_hidden(backbone, tok, route_va_txt, max_len=512, bs=16)
    X_t_tr = extract_last_hidden(backbone, tok, truth_tr_txt, max_len=768, bs=8)
    X_t_va = extract_last_hidden(backbone, tok, truth_va_txt, max_len=768, bs=8)
    del lm
    torch.cuda.empty_cache()

    r_head, r_temp, r_vl = train_linear_probe(X_r_tr, np.array(route_tr_y), X_r_va, np.array(route_va_y), len(ROUTE_LABELS))
    r_preds = r_vl.argmax(axis=1)
    r_acc = float(accuracy_score(route_va_y, r_preds))
    r_f1 = float(f1_score(route_va_y, r_preds, average="macro"))
    r_bytes = export_lprb(r_head, r_temp, ROUTE_LABELS, OUT_DIR / "route_probe.lprb")

    t_head, t_temp, t_vl = train_linear_probe(X_t_tr, np.array(truth_tr_y), X_t_va, np.array(truth_va_y), len(TRUTH_LABELS))
    t_s = t_vl / t_temp
    t_s -= t_s.max(axis=1, keepdims=True)
    t_prob = np.exp(t_s[:, 1]) / np.exp(t_s).sum(axis=1)
    t_preds = (t_prob >= 0.5).astype(np.int64)
    t_acc = float(accuracy_score(truth_va_y, t_preds))
    t_auc = float(roc_auc_score(truth_va_y, t_prob))
    t_bytes = export_lprb(t_head, t_temp, TRUTH_LABELS, OUT_DIR / "truth_probe.lprb")

    metrics = {
        "task": "P2-PROBE-HEADS",
        "base_model": MODEL_ID,
        "hidden_dim": int(X_r_tr.shape[1]),
        "route_probe": {
            "file": "route_probe.lprb",
            "bytes": r_bytes,
            "labels": ROUTE_LABELS,
            "train_rows": len(route_tr_y),
            "val_rows": len(route_va_y),
            "val_accuracy": round(r_acc, 6),
            "val_macro_f1": round(r_f1, 6),
            "temperature": r_temp,
        },
        "truth_probe": {
            "file": "truth_probe.lprb",
            "bytes": t_bytes,
            "labels": TRUTH_LABELS,
            "train_rows": len(truth_tr_y),
            "val_rows": len(truth_va_y),
            "val_accuracy": round(t_acc, 6),
            "val_auroc": round(t_auc, 6),
            "temperature": t_temp,
        },
        "total_bytes": r_bytes + t_bytes,
        "elapsed_seconds": round(time.time() - t0, 2),
    }
    (OUT_DIR / "probe_heads_metrics.json").write_text(json.dumps(metrics, indent=2) + "\n", encoding="utf-8")
    print(f"[probes] DONE route_acc={r_acc:.4f} ({r_bytes}B) truth_auc={t_auc:.4f} ({t_bytes}B) total={r_bytes+t_bytes}B", flush=True)


if __name__ == "__main__":
    main()
