#!/usr/bin/env python3
"""Train a specialized LFM3-1.7B LoRA+ lens and export native llama.cpp GGUF LoRA.

Pipeline:
  Stage 1: Assistant-only LoRA+ SFT (lora_B LR = 8x lora_A LR, cosine schedule, bf16)
  Stage 2: Reference-anchored DPO + RPO stabilizer (exact precomputed ref log-probs)
  Stage 3: On-policy self-play RLVR / rejection-sampled polish (kept ONLY if reward improves)
  Export : Native llama.cpp f16 .gguf adapter via convert_lora_to_gguf.py
"""

from __future__ import annotations

import argparse
import copy
import datetime as dt
import json
import math
import os
import random
import subprocess
import sys
import time
from pathlib import Path
from typing import Any

import numpy as np
import torch
import torch.nn.functional as F
import transformers
from huggingface_hub import snapshot_download
from peft import LoraConfig, get_peft_model
from transformers import AutoModelForCausalLM, AutoModelForSequenceClassification, AutoTokenizer, get_cosine_schedule_with_warmup

sys.path.insert(0, "/content/ml")
sys.path.insert(0, str(Path(__file__).resolve().parent))
import humanvoice_rubric as hv_rubric

MODEL_ID = "LiquidAI/LFM3-1.7B"
CLOSED_LLM_TOKENS = ("opus", "claude", "gpt", "gemini", "openai", "anthropic")
PERMITTED_HV_DPO_SOURCES = frozenset({"ai_writer_v3", "ai_writer_v4", "ai_lfm3_raw"})
CLEAN_HP_VERSION = "v2_clean_zero_closed_llm"


def validate_hv_dpo_rows(rows: list[dict], label: str) -> dict[str, int]:
    counts: dict[str, int] = {}
    for idx, row in enumerate(rows):
        src = str(row.get("rejected_source") or row.get("source") or "").strip().lower()
        if not src:
            raise ValueError(f"missing source/rejected_source in {label} row index={idx}")
        if any(tok in src for tok in CLOSED_LLM_TOKENS):
            raise ValueError(f"closed-LLM source blocked in {label} row index={idx}: {src}")
        if src not in PERMITTED_HV_DPO_SOURCES:
            raise ValueError(f"unapproved source in {label} row index={idx}: {src}")
        counts[src] = counts.get(src, 0) + 1
    return dict(sorted(counts.items()))


def verify_clean_hp_checkpoint(hp_ckpt: Path) -> float:
    tmeta = hp_ckpt / "temperature.json"
    if not tmeta.is_file():
        raise ValueError(f"missing HumanPulse temperature.json in {hp_ckpt}; refusing unverified RLVR reward checkpoint")
    data = json.loads(tmeta.read_text(encoding="utf-8"))
    if data.get("version") != CLEAN_HP_VERSION:
        raise ValueError(
            f"refusing unverified HumanPulse checkpoint version={data.get('version')!r} (expected {CLEAN_HP_VERSION!r})"
        )
    return float(data.get("temperature", 1.0))
HF_PATH_FILE = Path("/content/hf_lfm3_path.txt")
CONVERT_SCRIPT = Path("/content/llama_lora_tools/convert_lora_to_gguf.py")
TARGET_MODULES = ["q_proj", "k_proj", "v_proj", "o_proj", "gate_proj", "in_proj", "out_proj", "w1", "w2", "w3"]
ISO_4217 = {"USD", "EUR", "GBP", "MAD", "CAD", "JPY", "CHF", "AUD", "NZD", "SEK", "NOK", "DKK", "AED", "SAR", "INR", "BRL", "MXN", "CNY", "SGD", "HKD"}
BANNED_HYPE = ("supercharge", "revolutionize", "game-changing", "unlock the power", "seamless magic")


def seed_all(seed: int) -> None:
    random.seed(seed)
    np.random.seed(seed)
    torch.manual_seed(seed)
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


def has_duplicate_keys(raw: str) -> bool:
    dup = False
    def hook(pairs):
        nonlocal dup
        seen = set()
        for k, _ in pairs:
            if k in seen:
                dup = True
            seen.add(k)
        return dict(pairs)
    try:
        json.loads(raw, object_pairs_hook=hook)
    except Exception:
        return True
    return dup


def valid_iso_date(s: Any) -> bool:
    if not isinstance(s, str) or len(s) != 10:
        return False
    try:
        d = dt.date.fromisoformat(s)
        return 1900 <= d.year <= 2100
    except Exception:
        return False


def verify_docvault_py(raw: str) -> bool:
    if has_duplicate_keys(raw):
        return False
    try:
        obj = json.loads(raw)
    except Exception:
        return False
    dt_kind = obj.get("doc_type")
    if dt_kind == "invoice":
        if not valid_iso_date(obj.get("invoice_date")) or obj.get("currency") not in ISO_4217:
            return False
        items = obj.get("line_items")
        if not isinstance(items, list) or not items:
            return False
        s = 0
        for it in items:
            q, u, lt = it.get("quantity_milli"), it.get("unit_price_cents"), it.get("line_total_cents")
            if not all(isinstance(v, int) for v in (q, u, lt)):
                return False
            prod = q * u
            exp = (prod + (500 if prod >= 0 else -500)) // 1000 if prod >= 0 else -((abs(prod) + 500) // 1000)
            if abs(exp - lt) > 1:
                return False
            s += lt
        sub, tax, disc, tot = obj.get("subtotal_cents"), obj.get("tax_cents"), obj.get("discount_cents"), obj.get("total_cents")
        return all(isinstance(v, int) for v in (sub, tax, disc, tot)) and s == sub and sub + tax - disc == tot and tax >= 0 and disc >= 0
    if dt_kind == "receipt":
        if not valid_iso_date(obj.get("receipt_date")) or obj.get("currency") not in ISO_4217:
            return False
        items = obj.get("items")
        if not isinstance(items, list) or not items:
            return False
        s = 0
        for it in items:
            q, u, lt = it.get("quantity_milli"), it.get("unit_price_cents"), it.get("line_total_cents")
            if not all(isinstance(v, int) for v in (q, u, lt)):
                return False
            prod = q * u
            exp = (prod + 500) // 1000 if prod >= 0 else -((abs(prod) + 500) // 1000)
            if abs(exp - lt) > 1:
                return False
            s += lt
        tax, tip, tot = obj.get("tax_cents"), obj.get("tip_cents"), obj.get("total_cents")
        return all(isinstance(v, int) for v in (tax, tip, tot)) and s + tax + tip == tot and tax >= 0 and tip >= 0
    if dt_kind == "contract_summary":
        parties, oblig = obj.get("parties"), obj.get("key_obligations")
        return (
            bool(obj.get("title"))
            and isinstance(parties, list) and len(parties) >= 2
            and valid_iso_date(obj.get("effective_date"))
            and isinstance(oblig, list) and len(oblig) >= 1
            and (obj.get("currency") is None or obj.get("currency") in ISO_4217)
            and (obj.get("contract_value_cents") is None or (isinstance(obj.get("contract_value_cents"), int) and obj["contract_value_cents"] >= 0))
        )
    return False


def verify_siteforge_py(raw: str) -> bool:
    if has_duplicate_keys(raw):
        return False
    try:
        obj = json.loads(raw)
    except Exception:
        return False
    low = raw.lower()
    if any(p in low for p in BANNED_HYPE) or "javascript:" in low:
        return False
    if "ops" in obj and "base_revision" in obj:
        return isinstance(obj["base_revision"], int) and isinstance(obj["ops"], list) and len(obj["ops"]) >= 1
    blocks = obj.get("blocks")
    if not isinstance(blocks, list) or len(blocks) < 3:
        return False
    kinds = [b.get("block", {}).get("kind") for b in blocks if isinstance(b, dict)]
    heroes = sum(1 for k in kinds if k in ("hero_split", "hero_editorial"))
    footers = sum(1 for k in kinds if k == "footer_minimal")
    ids = [b.get("id") for b in blocks if isinstance(b, dict)]
    return heroes == 1 and footers == 1 and len(set(ids)) == len(ids)


def build_prompt_str(tok, sys_msg: str, user_msg: str) -> str:
    return tok.apply_chat_template(
        [{"role": "system", "content": sys_msg}, {"role": "user", "content": user_msg}],
        tokenize=False,
        add_generation_prompt=True,
        enable_thinking=False,
    )


def encode_sft(tok, sys_msg: str, user_msg: str, target: str, eos_id: int, max_len: int) -> tuple[list[int], list[int]] | None:
    p_str = build_prompt_str(tok, sys_msg, user_msg)
    p_ids = tok(p_str, add_special_tokens=False)["input_ids"]
    t_ids = tok(target, add_special_tokens=False)["input_ids"] + [eos_id]
    if len(p_ids) + len(t_ids) > max_len:
        return None
    return p_ids + t_ids, [-100] * len(p_ids) + t_ids


def make_loraplus_optimizer(model, lr_a: float, lr_b: float, wd: float = 0.01) -> torch.optim.Optimizer:
    params_a, params_b, params_other = [], [], []
    for name, p in model.named_parameters():
        if not p.requires_grad:
            continue
        if "lora_B" in name:
            params_b.append(p)
        elif "lora_A" in name:
            params_a.append(p)
        else:
            params_other.append(p)
    groups = [
        {"params": params_a, "lr": lr_a, "weight_decay": wd},
        {"params": params_b, "lr": lr_b, "weight_decay": wd},
    ]
    if params_other:
        groups.append({"params": params_other, "lr": lr_a, "weight_decay": wd})
    return torch.optim.AdamW(groups)


def seq_logprob(model, input_ids: list[int], labels: list[int], amp_dtype) -> tuple[torch.Tensor, torch.Tensor]:
    """Return (sum_logprob, mean_nll) strictly over non-masked assistant tokens via fused cross_entropy."""
    inp = torch.tensor([input_ids], dtype=torch.long, device="cuda")
    lbl = torch.tensor([labels], dtype=torch.long, device="cuda")
    with torch.amp.autocast("cuda", dtype=amp_dtype, enabled=True):
        logits = model(input_ids=inp, use_cache=False).logits[:, :-1, :]
    shift_lbl = lbl[:, 1:].reshape(-1)
    valid = shift_lbl != -100
    if not bool(valid.any()):
        zero = logits.sum() * 0.0
        return zero, zero
    valid_logits = logits.reshape(-1, logits.size(-1))[valid].float()
    valid_targets = shift_lbl[valid]
    sum_nll = F.cross_entropy(valid_logits, valid_targets, reduction="sum")
    n_tok = valid.float().sum().clamp(min=1.0)
    return -sum_nll, sum_nll / n_tok


def eval_sft_loss(model, items: list[tuple[list[int], list[int]]], amp_dtype) -> float:
    model.eval()
    losses = []
    with torch.inference_mode():
        for inp, lbl in items[:64]:
            _, nll = seq_logprob(model, inp, lbl, amp_dtype)
            losses.append(float(nll.item()))
    return float(np.mean(losses)) if losses else 0.0


def run_dpo_epoch(model, pairs: list[dict], ref_lps: list[tuple[float, float]], lr_a: float, lr_b: float, beta: float, rpo_alpha: float, amp_dtype, grad_accum: int = 8) -> float:
    model.train()
    model.config.use_cache = False
    opt = make_loraplus_optimizer(model, lr_a, lr_b, wd=0.01)
    scaler = torch.amp.GradScaler("cuda", enabled=(amp_dtype == torch.float16))
    total_updates = max(1, math.ceil(len(pairs) / grad_accum))
    sched = get_cosine_schedule_with_warmup(opt, max(1, int(total_updates * 0.1)), total_updates)
    order = list(range(len(pairs)))
    random.shuffle(order)
    opt.zero_grad(set_to_none=True)
    losses = []
    accum_count = 0
    for step, idx in enumerate(order, start=1):
        p = pairs[idx]
        ref_c, ref_r = ref_lps[idx]
        with torch.no_grad():
            r_lp0_t, _ = seq_logprob(model, p["r_inp"], p["r_lbl"], amp_dtype)
            r_lp0 = float(r_lp0_t.item())
        del r_lp0_t

        pi_c, nll_c = seq_logprob(model, p["c_inp"], p["c_lbl"], amp_dtype)
        margin_val = beta * ((float(pi_c.detach().item()) - ref_c) - (r_lp0 - ref_r))
        sig_neg = 1.0 / (1.0 + math.exp(max(-60.0, min(60.0, margin_val))))
        w = beta * sig_neg
        loss_val = float(-F.logsigmoid(torch.tensor(margin_val)).item()) + rpo_alpha * float(nll_c.detach().item())
        if not (math.isfinite(loss_val) and math.isfinite(w) and torch.isfinite(pi_c) and torch.isfinite(nll_c)):
            del pi_c, nll_c
            opt.zero_grad(set_to_none=True)
            accum_count = 0
            continue
        loss_c = (-w * pi_c + rpo_alpha * nll_c) / grad_accum
        if scaler.is_enabled():
            scaler.scale(loss_c).backward()
        else:
            loss_c.backward()
        del pi_c, nll_c, loss_c

        pi_r, _ = seq_logprob(model, p["r_inp"], p["r_lbl"], amp_dtype)
        if not torch.isfinite(pi_r):
            del pi_r
            opt.zero_grad(set_to_none=True)
            accum_count = 0
            continue
        loss_r = (w * pi_r) / grad_accum
        if scaler.is_enabled():
            scaler.scale(loss_r).backward()
        else:
            loss_r.backward()
        del pi_r, loss_r

        losses.append(loss_val)
        accum_count += 1
        if accum_count >= grad_accum or step == len(order):
            if scaler.is_enabled():
                prev_scale = scaler.get_scale()
                scaler.unscale_(opt)
                torch.nn.utils.clip_grad_norm_(model.parameters(), 1.0)
                scaler.step(opt)
                scaler.update()
                if scaler.get_scale() >= prev_scale:
                    sched.step()
            else:
                torch.nn.utils.clip_grad_norm_(model.parameters(), 1.0)
                opt.step()
                sched.step()
            opt.zero_grad(set_to_none=True)
            accum_count = 0
    return float(np.mean(losses)) if losses else 0.0


def precompute_ref_lps(model, pairs: list[dict], amp_dtype) -> list[tuple[float, float]]:
    model.eval()
    lps = []
    with torch.inference_mode():
        for p in pairs:
            c_lp, _ = seq_logprob(model, p["c_inp"], p["c_lbl"], amp_dtype)
            r_lp, _ = seq_logprob(model, p["r_inp"], p["r_lbl"], amp_dtype)
            lps.append((float(c_lp.item()), float(r_lp.item())))
    return lps


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("--lens", required=True, choices=["docvault", "siteforge", "humanvoice"])
    ap.add_argument("--sft-jsonl", type=Path, required=True)
    ap.add_argument("--dpo-jsonl", type=Path, required=True)
    ap.add_argument("--out-dir", type=Path, required=True)
    ap.add_argument("--extra-dpo-negatives", type=Path, default=None)
    ap.add_argument("--hp-ckpt", type=Path, default=Path("/content/out/humanpulse_v2_ckpt"))
    ap.add_argument("--epochs", type=int, default=3)
    ap.add_argument("--max-seq-len", type=int, default=1024)
    ap.add_argument("--max-sft-rows", type=int, default=0)
    ap.add_argument("--max-dpo-pairs", type=int, default=300)
    ap.add_argument("--grad-ckpt", action="store_true")
    ap.add_argument("--seed", type=int, default=42)
    args = ap.parse_args()

    t0 = time.time()
    seed_all(args.seed)
    args.out_dir.mkdir(parents=True, exist_ok=True)
    peft_dir = args.out_dir / "peft"
    local_dir = get_lfm3_local_dir()
    amp_dtype = torch.bfloat16 if torch.cuda.get_device_capability(0)[0] >= 8 else torch.float16

    print(f"[lora:{args.lens}] base={local_dir} dtype={amp_dtype} transformers={transformers.__version__}", flush=True)
    tok = AutoTokenizer.from_pretrained(local_dir, trust_remote_code=False)
    if not tok.chat_template:
        tok.chat_template = Path(local_dir, "chat_template.jinja").read_text(encoding="utf-8")
    tok.padding_side = "left"
    if tok.pad_token_id is None:
        tok.pad_token = "<|pad|>" if "<|pad|>" in tok.get_vocab() else tok.eos_token
    im_end_id = tok.convert_tokens_to_ids("<|im_end|>")
    eos_id = im_end_id if isinstance(im_end_id, int) and im_end_id >= 0 else tok.eos_token_id

    # Load and encode SFT data.
    raw_sft = load_jsonl(args.sft_jsonl)
    if args.max_sft_rows > 0 and len(raw_sft) > args.max_sft_rows:
        buckets: dict[str, list[dict]] = {}
        for r in raw_sft:
            k = str(r.get("mode") or r.get("doc_type") or "all")
            buckets.setdefault(k, []).append(r)
        s_rng = random.Random(args.seed)
        for v in buckets.values():
            s_rng.shuffle(v)
        total_raw = len(raw_sft)
        sampled: list[dict] = []
        keys = sorted(buckets.keys())
        allocated = 0
        for idx, k in enumerate(keys):
            v = buckets[k]
            if idx == len(keys) - 1:
                take = min(len(v), args.max_sft_rows - allocated)
            else:
                take = min(len(v), round(args.max_sft_rows * len(v) / total_raw))
            sampled.extend(v[:take])
            allocated += take
        if len(sampled) < args.max_sft_rows:
            leftover = [r for k in keys for r in buckets[k] if r not in sampled]
            sampled.extend(leftover[: args.max_sft_rows - len(sampled)])
        raw_sft = sampled
        print(f"[lora:{args.lens}] stratified SFT sample -> {len(raw_sft)}/{total_raw} rows", flush=True)
    target_key = "target_text" if args.lens == "humanvoice" else "target_json"
    encoded_sft = []
    skipped_sft = 0
    for r in raw_sft:
        enc = encode_sft(tok, r["system"], r["prompt"], r[target_key], eos_id, args.max_seq_len)
        if enc is None:
            skipped_sft += 1
        else:
            encoded_sft.append((enc[0], enc[1], r))

    # Deterministic 5% internal validation split (author-grouped for humanvoice).
    if args.lens == "humanvoice":
        authors = sorted({str(x[2].get("author")) for x in encoded_sft})
        rng = random.Random(args.seed)
        rng.shuffle(authors)
        val_authors = set(authors[: max(2, len(authors) // 10)])
        tr_items = [(a, b) for a, b, r in encoded_sft if str(r.get("author")) not in val_authors]
        va_raw = [(a, b, r) for a, b, r in encoded_sft if str(r.get("author")) in val_authors]
    else:
        rng = random.Random(args.seed)
        rng.shuffle(encoded_sft)
        nv = max(24, len(encoded_sft) // 20)
        va_raw = encoded_sft[:nv]
        tr_items = [(a, b) for a, b, _ in encoded_sft[nv:]]
    va_items = [(a, b) for a, b, _ in va_raw]
    print(f"[lora:{args.lens}] SFT train={len(tr_items)} val={len(va_items)} skipped_long={skipped_sft}", flush=True)

    # Load and encode DPO pairs.
    dpo_raw = load_jsonl(args.dpo_jsonl)
    hv_dpo_source_counts: dict[str, int] = {}
    hv_dpo_verified = False
    if args.lens == "humanvoice":
        validate_hv_dpo_rows(dpo_raw, "HumanVoice DPO")
    if args.lens == "humanvoice" and args.extra_dpo_negatives and args.extra_dpo_negatives.exists():
        extra = load_jsonl(args.extra_dpo_negatives)
        validate_hv_dpo_rows(extra, "HumanVoice extra DPO")
        random.Random(args.seed).shuffle(dpo_raw)
        random.Random(args.seed).shuffle(extra)
        half = args.max_dpo_pairs // 2
        dpo_raw = dpo_raw[:half] + extra[:half]
    else:
        random.Random(args.seed).shuffle(dpo_raw)
        dpo_raw = dpo_raw[: args.max_dpo_pairs]
    if args.lens == "humanvoice":
        hv_dpo_source_counts = validate_hv_dpo_rows(dpo_raw, "HumanVoice final DPO")
        hv_dpo_verified = bool(dpo_raw) and all(s in PERMITTED_HV_DPO_SOURCES for s in hv_dpo_source_counts)

    dpo_pairs = []
    for r in dpo_raw:
        ce = encode_sft(tok, r["system"], r["prompt"], r["chosen"], eos_id, args.max_seq_len)
        re_ = encode_sft(tok, r["system"], r["prompt"], r["rejected"], eos_id, args.max_seq_len)
        if ce is not None and re_ is not None:
            dpo_pairs.append({"c_inp": ce[0], "c_lbl": ce[1], "r_inp": re_[0], "r_lbl": re_[1]})
    print(f"[lora:{args.lens}] DPO pairs encoded={len(dpo_pairs)}", flush=True)

    base = AutoModelForCausalLM.from_pretrained(
        local_dir, dtype=amp_dtype, device_map="cuda", trust_remote_code=False
    )
    base.config.use_cache = False
    use_grad_ckpt = bool(args.grad_ckpt)
    if use_grad_ckpt:
        base.gradient_checkpointing_enable()
        base.enable_input_require_grads()
    print(f"[lora:{args.lens}] use_grad_ckpt={use_grad_ckpt}", flush=True)
    lora_cfg = LoraConfig(
        r=16,
        lora_alpha=32,
        lora_dropout=0.05,
        bias="none",
        task_type="CAUSAL_LM",
        target_modules=TARGET_MODULES,
    )
    model = get_peft_model(base, lora_cfg)
    # Keep trainable LoRA weights in FP32 master precision so GradScaler unscaling works cleanly under FP16 AMP.
    for p in model.parameters():
        if p.requires_grad:
            p.data = p.data.float()
    model.print_trainable_parameters()

    # Stage 1: LoRA+ SFT
    # On T4 (fp16, 15 GiB), micro_bs=1 keeps 128k-vocab FP32 CE logits under ~0.8 GiB with zero allocator thrashing.
    if amp_dtype == torch.float16:
        micro_bs = 1 if args.max_seq_len >= 768 else 2
    else:
        micro_bs = 2 if args.max_seq_len > 1024 else 4
    grad_accum = max(1, 16 // micro_bs)
    scaler = torch.amp.GradScaler("cuda", enabled=(amp_dtype == torch.float16))
    opt = make_loraplus_optimizer(model, lr_a=1.5e-4, lr_b=1.2e-3, wd=0.01)
    steps_per_ep = math.ceil(len(tr_items) / (micro_bs * grad_accum))
    total_steps = max(1, steps_per_ep * args.epochs)
    sched = get_cosine_schedule_with_warmup(opt, max(1, int(total_steps * 0.05)), total_steps)
    print(f"[lora:{args.lens}] micro_bs={micro_bs} grad_accum={grad_accum} steps_per_ep={steps_per_ep}", flush=True)

    best_val = float("inf")
    best_state = None
    sft_history = []
    for ep in range(1, args.epochs + 1):
        model.train()
        order = list(range(len(tr_items)))
        random.shuffle(order)
        ep_losses = []
        opt.zero_grad(set_to_none=True)
        micro_count = 0
        opt_step_num = 0
        ep_t0 = time.time()
        for start in range(0, len(order), micro_bs):
            batch = [tr_items[i] for i in order[start : start + micro_bs]]
            ml = max(len(x[0]) for x in batch)
            inp_t = torch.tensor([x[0] + [tok.pad_token_id] * (ml - len(x[0])) for x in batch], dtype=torch.long, device="cuda")
            msk_t = torch.tensor([[1] * len(x[0]) + [0] * (ml - len(x[0])) for x in batch], dtype=torch.long, device="cuda")
            lbl_t = torch.tensor([x[1] + [-100] * (ml - len(x[1])) for x in batch], dtype=torch.long, device="cuda")
            with torch.amp.autocast("cuda", dtype=amp_dtype, enabled=True):
                out = model(input_ids=inp_t, attention_mask=msk_t, labels=lbl_t, use_cache=False)
                loss = out.loss / grad_accum
            if not torch.isfinite(loss):
                opt.zero_grad(set_to_none=True)
                micro_count = 0
                continue
            if scaler.is_enabled():
                scaler.scale(loss).backward()
            else:
                loss.backward()
            ep_losses.append(float(out.loss.item()))
            micro_count += 1
            if micro_count % grad_accum == 0 or (start + micro_bs) >= len(order):
                if scaler.is_enabled():
                    prev_scale = scaler.get_scale()
                    scaler.unscale_(opt)
                    torch.nn.utils.clip_grad_norm_(model.parameters(), 1.0)
                    scaler.step(opt)
                    scaler.update()
                    if scaler.get_scale() >= prev_scale:
                        sched.step()
                else:
                    torch.nn.utils.clip_grad_norm_(model.parameters(), 1.0)
                    opt.step()
                    sched.step()
                opt.zero_grad(set_to_none=True)
                micro_count = 0
                opt_step_num += 1
                if opt_step_num % 25 == 0 or opt_step_num == steps_per_ep:
                    print(f"  [lora:{args.lens}] ep={ep} step={opt_step_num}/{steps_per_ep} loss={float(np.mean(ep_losses[-25*grad_accum:])):.4f} elapsed={time.time()-ep_t0:.0f}s", flush=True)
        val_loss = eval_sft_loss(model, va_items, amp_dtype)
        tr_loss = float(np.mean(ep_losses))
        print(f"[lora:{args.lens}] SFT ep={ep}/{args.epochs} train_loss={tr_loss:.4f} val_loss={val_loss:.4f}", flush=True)
        sft_history.append({"epoch": ep, "train_loss": round(tr_loss, 5), "val_loss": round(val_loss, 5)})
        if val_loss < best_val:
            best_val = val_loss
            best_state = {k: v.detach().cpu().clone() for k, v in model.state_dict().items() if "lora_" in k}

    if best_state is not None:
        model.load_state_dict(best_state, strict=False)
    print(f"[lora:{args.lens}] SFT best val_loss={best_val:.4f}", flush=True)
    del opt, scaler, sched
    torch.cuda.empty_cache()

    stage1_state = {k: v.detach().cpu().clone() for k, v in model.state_dict().items() if "lora_" in k}
    rl_pool = va_raw[:32]
    stop_set = {eos_id} | ({tok.pad_token_id} if tok.pad_token_id is not None else set())
    max_new = 512 if args.lens == "docvault" else (1280 if args.lens == "siteforge" else 128)

    hp_clf, hp_tok, hp_temp = None, None, 1.0
    if args.lens == "humanvoice" and args.hp_ckpt.exists():
        hp_temp = verify_clean_hp_checkpoint(args.hp_ckpt)
        hp_tok = AutoTokenizer.from_pretrained(args.hp_ckpt)
        hp_clf = AutoModelForSequenceClassification.from_pretrained(args.hp_ckpt).to("cuda").eval()

    def score_rollout(text: str) -> bool:
        if args.lens == "docvault":
            return verify_docvault_py(text)
        if args.lens == "siteforge":
            return verify_siteforge_py(text)
        if not hv_rubric.score_tweet(text)["clean_pass"]:
            return False
        if hv_rubric.distinct_2([text]) < 0.6:
            return False
        if hp_clf is not None and hp_tok is not None:
            with torch.inference_mode():
                enc = hp_tok([text], return_tensors="pt", truncation=True, max_length=256).to("cuda")
                lg = hp_clf(**enc).logits.float().cpu().numpy()[0] / hp_temp
                lg -= lg.max()
                p_h = float(np.exp(lg[1]) / np.exp(lg).sum())
            return p_h >= 0.5
        return True

    def rollout_once(sample_rows: list[tuple[list[int], list[int], dict]], temp: float, max_new_tok: int) -> list[str]:
        model.eval()
        model.config.use_cache = True
        if use_grad_ckpt:
            model.gradient_checkpointing_disable()
        prompts = [build_prompt_str(tok, r["system"], r["prompt"]) for _, _, r in sample_rows]
        outs = []
        gen_bs = 8 if args.lens == "siteforge" else 16
        for start in range(0, len(prompts), gen_bs):
            chunk = prompts[start : start + gen_bs]
            enc = tok(chunk, return_tensors="pt", padding=True, truncation=True, max_length=args.max_seq_len).to("cuda")
            plen = enc["input_ids"].shape[1]
            with torch.inference_mode():
                gen = model.generate(
                    **enc, max_new_tokens=max_new_tok,
                    do_sample=(temp > 0), temperature=(temp if temp > 0 else None), top_p=(0.95 if temp > 0 else None), top_k=None,
                    use_cache=True, eos_token_id=[eos_id], pad_token_id=tok.pad_token_id,
                )
            for i in range(len(chunk)):
                tl = gen[i, plen:].tolist()
                while tl and tl[-1] in stop_set:
                    tl.pop()
                outs.append(strip_think(tok.decode(tl, skip_special_tokens=True)))
        model.config.use_cache = False
        if use_grad_ckpt:
            model.gradient_checkpointing_enable()
        return outs

    # Evaluate Stage 1 SFT before Stage 2 DPO for monotonic rollback protection.
    s1_outs = rollout_once(rl_pool, temp=0.0, max_new_tok=max_new)
    s1_pass = sum(1 for t in s1_outs if score_rollout(t))
    print(f"[lora:{args.lens}] Stage 1 SFT pool pass={s1_pass}/{len(rl_pool)}", flush=True)

    # Stage 2: Reference-anchored DPO + stronger RPO stabilizer with monotonic rollback guard
    ref_lps = precompute_ref_lps(model, dpo_pairs, amp_dtype)
    dpo_loss = run_dpo_epoch(model, dpo_pairs, ref_lps, lr_a=1e-5, lr_b=8e-5, beta=0.1, rpo_alpha=0.5, amp_dtype=amp_dtype, grad_accum=8)
    post_dpo_val = eval_sft_loss(model, va_items, amp_dtype)
    s2_outs = rollout_once(rl_pool, temp=0.0, max_new_tok=max_new)
    s2_pass = sum(1 for t in s2_outs if score_rollout(t))
    kept_stage2 = (s2_pass > s1_pass) or (s2_pass == s1_pass and post_dpo_val <= best_val * 1.15)
    if kept_stage2:
        print(f"[lora:{args.lens}] DPO KEPT loss={dpo_loss:.4f} post_dpo_val={post_dpo_val:.4f} pass={s1_pass}->{s2_pass}/{len(rl_pool)}", flush=True)
        pre_outs, pre_pass = s2_outs, s2_pass
        anchor_val = post_dpo_val
        stage2_state = {k: v.detach().cpu().clone() for k, v in model.state_dict().items() if "lora_" in k}
    else:
        print(f"[lora:{args.lens}] DPO REVERTED (loss={dpo_loss:.4f} post_dpo_val={post_dpo_val:.4f} vs s1_val={best_val:.4f}, pass={s1_pass}->{s2_pass}/{len(rl_pool)})", flush=True)
        model.load_state_dict(stage1_state, strict=False)
        pre_outs, pre_pass = s1_outs, s1_pass
        anchor_val = best_val
        stage2_state = stage1_state

    # Stage 3: On-policy self-play RLVR / rejection-sampled polish on 32 internal prompts
    rlvr_info: dict[str, Any] = {"ran": False}
    try:
        pre_rate = pre_pass / max(1, len(rl_pool))
        samp_outs = rollout_once(rl_pool, temp=0.4, max_new_tok=max_new)

        rl_pairs = []
        for (_, _, r), g_txt, s_txt in zip(rl_pool, pre_outs, samp_outs):
            gold = r[target_key]
            for cand in (g_txt, s_txt):
                if not score_rollout(cand) and cand.strip():
                    ce = encode_sft(tok, r["system"], r["prompt"], gold, eos_id, args.max_seq_len)
                    re_ = encode_sft(tok, r["system"], r["prompt"], cand, eos_id, args.max_seq_len)
                    if ce is not None and re_ is not None:
                        rl_pairs.append({"c_inp": ce[0], "c_lbl": ce[1], "r_inp": re_[0], "r_lbl": re_[1]})
                        break

        rlvr_info = {"ran": True, "pool": len(rl_pool), "pre_pass": pre_pass, "pre_rate": round(pre_rate, 4), "failure_pairs": len(rl_pairs), "kept_stage3": False}
        if len(rl_pairs) >= 4:
            model.config.use_cache = False
            if use_grad_ckpt:
                model.gradient_checkpointing_enable()
            rl_ref = precompute_ref_lps(model, rl_pairs, amp_dtype)
            rl_loss = run_dpo_epoch(model, rl_pairs, rl_ref, lr_a=1e-5, lr_b=8e-5, beta=0.1, rpo_alpha=0.5, amp_dtype=amp_dtype, grad_accum=4)
            post_outs = rollout_once(rl_pool, temp=0.0, max_new_tok=max_new)
            post_pass = sum(1 for t in post_outs if score_rollout(t))
            post_rate = post_pass / max(1, len(rl_pool))
            post_val = eval_sft_loss(model, va_items, amp_dtype)
            rlvr_info.update({"rl_loss": round(rl_loss, 4), "post_pass": post_pass, "post_rate": round(post_rate, 4), "post_val_loss": round(post_val, 4)})
            if post_rate > pre_rate or (post_rate == pre_rate and post_val < anchor_val):
                rlvr_info["kept_stage3"] = True
            else:
                model.load_state_dict(stage2_state, strict=False)
        print(f"[lora:{args.lens}] RLVR {rlvr_info}", flush=True)
    except Exception as exc:
        print(f"[lora:{args.lens}] WARN RLVR skipped due to error: {exc}; keeping Stage 2 weights", flush=True)
        model.load_state_dict(stage2_state, strict=False)
        rlvr_info["error"] = str(exc)
    finally:
        if hp_clf is not None:
            del hp_clf

    # Save PEFT adapter
    model.save_pretrained(peft_dir)
    print(f"[lora:{args.lens}] saved PEFT adapter -> {peft_dir}", flush=True)

    # Convert to native llama.cpp f16 GGUF LoRA
    gguf_out = args.out_dir / f"{args.lens}_lora_f16.gguf"
    if CONVERT_SCRIPT.exists():
        cmd = [sys.executable, str(CONVERT_SCRIPT), "--base", local_dir, "--outtype", "f16", "--outfile", str(gguf_out), str(peft_dir)]
        print(f"[lora:{args.lens}] exporting GGUF: {' '.join(cmd)}", flush=True)
        res = subprocess.run(cmd, capture_output=True, text=True)
        if res.returncode != 0:
            print(res.stdout[-2000:], flush=True)
            print(res.stderr[-2000:], flush=True)
            raise RuntimeError(f"convert_lora_to_gguf.py failed for {args.lens} (rc={res.returncode})")
        gguf_mb = gguf_out.stat().st_size / (1024 * 1024)
        print(f"[lora:{args.lens}] exported {gguf_out.name} ({gguf_mb:.2f} MB)", flush=True)
    else:
        gguf_mb = 0.0
        print(f"[lora:{args.lens}] WARN: {CONVERT_SCRIPT} missing; skipped GGUF export", flush=True)

    metrics = {
        "lens": args.lens,
        "base_model": MODEL_ID,
        "target_modules": TARGET_MODULES,
        "lora_r": 16,
        "lora_alpha": 32,
        "sft_train_rows": len(tr_items),
        "sft_val_rows": len(va_items),
        "sft_skipped_long": skipped_sft,
        "sft_history": sft_history,
        "sft_best_val_loss": round(best_val, 5),
        "dpo_pairs": len(dpo_pairs),
        "dpo_source_counts": hv_dpo_source_counts if args.lens == "humanvoice" else None,
        "zero_closed_llm_dpo_verified": hv_dpo_verified if args.lens == "humanvoice" else None,
        "dpo_loss": round(dpo_loss, 5),
        "post_dpo_val_loss": round(post_dpo_val, 5),
        "s1_pass": s1_pass,
        "s2_pass": s2_pass,
        "kept_stage2": kept_stage2,
        "rlvr": rlvr_info,
        "gguf_file": gguf_out.name if gguf_out.exists() else None,
        "gguf_mb": round(gguf_mb, 2),
        "elapsed_seconds": round(time.time() - t0, 2),
    }
    (args.out_dir / f"{args.lens}_train_metrics.json").write_text(json.dumps(metrics, indent=2) + "\n", encoding="utf-8")
    print(f"[lora:{args.lens}] DONE elapsed={metrics['elapsed_seconds']}s", flush=True)


if __name__ == "__main__":
    main()
