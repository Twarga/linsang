#!/usr/bin/env python3
"""Evaluate raw LiquidAI/LFM3-1.7B zero-shot baselines across all 3 locked gauntlets.

Runs on Colab L4 (bf16, greedy decoding, enable_thinking=False to match llama.cpp
`--reasoning off`). Outputs:
  - /content/out/raw_lfm3_docvault_preds.jsonl   (200 rows)
  - /content/out/raw_lfm3_siteforge_preds.jsonl  (50 rows: 30 generate + 20 patch)
  - /content/out/raw_lfm3_humanvoice_preds.jsonl (71 rows)
  - /content/out/raw_lfm3_humanvoice_summary.json
"""

from __future__ import annotations

import json
import os
import re
import time
from pathlib import Path

import numpy as np
import torch
import transformers
from huggingface_hub import hf_hub_download
from transformers import AutoModelForCausalLM, AutoModelForSequenceClassification, AutoTokenizer

MODEL_ID = "LiquidAI/LFM3-1.7B"
VOICE_DATASET_REPO = "poseljacob/tweet-human-vs-ai-v5"
EVALS_DIR = Path(os.environ.get("LINSANG_EVALS_DIR", "/content/evals"))
OUT_DIR = Path(os.environ.get("LINSANG_OUT_DIR", "/content/out"))
HUMANPULSE_DIR = OUT_DIR / "humanpulse_ckpt"

BATCH_SIZE = 16

DOCVAULT_SYSTEM = (
    "You extract documents into strict JSON ONLY (no markdown, no prose, no duplicate keys). "
    "Use exact integer cents (*_cents) and milli-units (quantity_milli: 1.0 = 1000, 0.5 = 500). "
    "Dates must be YYYY-MM-DD. Currency must be uppercase ISO-4217 (e.g. USD, EUR, GBP, MAD). "
    "Schemas:\n"
    '1) {"doc_type":"invoice","vendor_name":str,"vendor_tax_id":str|null,"invoice_number":str,'
    '"invoice_date":str,"due_date":str|null,"currency":str,'
    '"line_items":[{"description":str,"quantity_milli":int,"unit_price_cents":int,"line_total_cents":int}],'
    '"subtotal_cents":int,"tax_cents":int,"discount_cents":int,"total_cents":int,"payment_terms":str|null}\n'
    '2) {"doc_type":"receipt","merchant_name":str,"receipt_date":str,"currency":str,'
    '"items":[{"description":str,"quantity_milli":int,"unit_price_cents":int,"line_total_cents":int}],'
    '"tax_cents":int,"tip_cents":int,"total_cents":int,"payment_method":str|null}\n'
    '3) {"doc_type":"contract_summary","title":str,"parties":[str,...],"effective_date":str,'
    '"expiration_date":str|null,"currency":str|null,"contract_value_cents":int|null,'
    '"auto_renew":bool,"governing_law":str|null,"key_obligations":[str,...]}'
)

SITEFORGE_GEN_SYSTEM = (
    "You emit a strict SiteDocument JSON object ONLY (no markdown, no prose, no duplicate keys). "
    "Top-level fields: schema_version (1), revision (0), lang (\"en\"), page_title, meta_description, "
    "theme {\"ramp\":\"warm|graphite|ink\",\"mode\":\"dark|light\",\"accent_hex\":\"#RRGGBB\","
    "\"font_pairing\":\"technical|warm_human|editorial|bold_craft\"}, "
    "blocks [{\"id\":\"blk_...\",\"block\":{\"kind\":\"<kind>\",...}}]. "
    "Allowed block kinds: nav_quiet, hero_split, hero_editorial, metric_strip, logo_bar, "
    "feature_asymmetric, feature_grid, architecture_diagram, benchmark_table, code_showcase, "
    "workflow_steps, comparison_split, testimonial_quote, pricing_tiers, faq_accordion, cta_band, "
    "changelog_feed, footer_minimal. "
    "Include exactly 1 hero block and 1 footer_minimal block. No emojis, no exclamation marks in chrome, "
    "no hype words (supercharge, revolutionize, game-changing, unlock the power, seamless magic)."
)

SITEFORGE_PATCH_SYSTEM = (
    "You emit a strict DeltaLock PatchBatch JSON object ONLY (no markdown, no prose, no duplicate keys). "
    'Format: {"base_revision":<int>,"ops":[...]}. '
    "Allowed ops:\n"
    '- {"op":"update","target_id":"blk_...","fields":{...}}\n'
    '- {"op":"insert_after","after_id":"blk_..."|null,"node":{"id":"blk_...","kind":"<kind>","props":{...}}}\n'
    '- {"op":"remove","target_id":"blk_..."}\n'
    '- {"op":"move","target_id":"blk_...","after_id":"blk_..."|null}\n'
    '- {"op":"set_meta","key":str,"value":any}\n'
    "Use the exact base_revision provided and never modify untouched section IDs."
)

HUMANVOICE_SYSTEM = (
    "Write one natural, authentic tweet matching the prompt. "
    "Output only the tweet text with no quotes, hashtags spam, or preamble."
)


def load_jsonl(path: Path | str) -> list[dict]:
    rows = []
    with open(path, "r", encoding="utf-8") as f:
        for line in f:
            line = line.strip()
            if line:
                rows.append(json.loads(line))
    return rows


def write_jsonl(path: Path, rows: list[dict]) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    with open(path, "w", encoding="utf-8") as f:
        for r in rows:
            f.write(json.dumps(r, ensure_ascii=False) + "\n")


def format_chat(tokenizer, system_msg: str, user_msg: str) -> str:
    messages = [
        {"role": "system", "content": system_msg},
        {"role": "user", "content": user_msg},
    ]
    return tokenizer.apply_chat_template(
        messages,
        tokenize=False,
        add_generation_prompt=True,
        enable_thinking=False,
    )


def generate_batch(
    model,
    tokenizer,
    prompts: list[str],
    max_new_tokens: int,
    eos_token_ids: list[int],
    batch_size: int = BATCH_SIZE,
) -> list[dict]:
    results = []
    for start in range(0, len(prompts), batch_size):
        chunk = prompts[start : start + batch_size]
        t0 = time.perf_counter()
        enc = tokenizer(
            chunk,
            return_tensors="pt",
            padding=True,
            truncation=True,
            max_length=2048,
        ).to(model.device)
        prompt_len = enc["input_ids"].shape[1]
        with torch.inference_mode():
            gen_ids = model.generate(
                **enc,
                max_new_tokens=max_new_tokens,
                do_sample=False,
                temperature=None,
                top_p=None,
                top_k=None,
                use_cache=RUN_META["use_cache"],
                eos_token_id=eos_token_ids,
                pad_token_id=tokenizer.pad_token_id,
            )
        elapsed_ms = (time.perf_counter() - t0) * 1000.0
        per_item_ms = elapsed_ms / max(1, len(chunk))
        for i in range(len(chunk)):
            out_toks = gen_ids[i, prompt_len:]
            # Trim trailing pad and EOS tokens cleanly for accurate token counts.
            tok_list = out_toks.tolist()
            stop_set = set(eos_token_ids) | ({tokenizer.pad_token_id} if tokenizer.pad_token_id is not None else set())
            while tok_list and tok_list[-1] in stop_set:
                tok_list.pop()
            unstripped = tokenizer.decode(tok_list, skip_special_tokens=True).strip()
            text = strip_think(unstripped)
            results.append(
                {
                    "raw_output": text,
                    "raw_output_unstripped": unstripped,
                    "output_tokens": len(tok_list),
                    "latency_ms": round(per_item_ms, 2),
                }
            )
        done = min(start + batch_size, len(prompts))
        print(f"  generated {done}/{len(prompts)} (batch {elapsed_ms:.0f}ms)", flush=True)
    return results


RUN_META: dict = {"transformers": transformers.__version__, "native": None, "use_cache": True, "batch_size": None}


def strip_think(text: str) -> str:
    """Drop reasoning residue: keep only content after the LAST `</think>` (LFM3 HF discussion #20)."""
    if "</think>" in text:
        text = text.rsplit("</think>", 1)[1]
    if text.lstrip().startswith("<think>"):
        text = text.lstrip()[len("<think>"):]
    return text.strip()


def is_degenerate(res: dict, max_new: int) -> bool:
    """Repetition loop or no EOS: the signature of the broken-cache failure mode."""
    if res["output_tokens"] >= max_new:
        return True
    text = res["raw_output_unstripped"]
    if len(text) >= 8:
        most = max(text.count(c) for c in set(text))
        if most / len(text) > 0.5:
            return True
    return False


def run_sanity_gate(model, tokenizer, eos_ids: list[int]) -> int:
    """Verify coherent greedy generation & EOS stopping before running 321 eval prompts.

    Tries use_cache=True first; falls back to use_cache=False if cached decode is degenerate.
    """
    for use_cache in ([True, False] if RUN_META["use_cache"] else [False]):
        RUN_META["use_cache"] = use_cache
        try:
            bs = _sanity_gate_once(model, tokenizer, eos_ids)
            RUN_META["batch_size"] = bs
            print(f"[sanity] RUN_META={RUN_META}", flush=True)
            return bs
        except RuntimeError as exc:
            print(f"[sanity] use_cache={use_cache} FAILED: {exc}", flush=True)
    raise RuntimeError("SANITY GATE FAILED with both use_cache=True and use_cache=False")


def _sanity_gate_once(model, tokenizer, eos_ids: list[int]) -> int:
    """Single sanity pass at the current RUN_META['use_cache'] setting."""
    print(
        f"[sanity] running gate (transformers={transformers.__version__}, use_cache={RUN_META['use_cache']})",
        flush=True,
    )
    p1 = format_chat(tokenizer, "Be concise.", "What is 2 + 2? Reply with only the number.")
    p2 = format_chat(tokenizer, "Output JSON only.", 'Output ONLY valid JSON: {"ok": true, "sum": 4}')
    p3 = format_chat(tokenizer, "Be concise.", "Name the capital of France in one word.")
    p4 = format_chat(
        tokenizer,
        "Be concise.",
        "Extract the total amount from: Item A $10, Item B $15, Total $25. Reply with only $25.",
    )

    def check_p2(raw: str) -> bool:
        try:
            s = raw.find("{")
            e = raw.rfind("}")
            if s < 0 or e < s:
                return False
            obj = json.loads(raw[s : e + 1])
            return obj.get("ok") is True and obj.get("sum") == 4
        except Exception:
            return False

    # Probe 1 (batch_size=1)
    r1 = generate_batch(model, tokenizer, [p1], max_new_tokens=32, eos_token_ids=eos_ids, batch_size=1)[0]
    # Integrity (not accuracy) check: clean EOS stop, no loop, digit answer.
    p1_ok = (not is_degenerate(r1, 32)) and any(ch.isdigit() for ch in r1["raw_output"])
    print(f"[sanity] probe1 bs=1 ok={p1_ok} toks={r1['output_tokens']} raw={r1['raw_output']!r}", flush=True)

    # Probe 2 (batch_size=1)
    r2 = generate_batch(model, tokenizer, [p2], max_new_tokens=64, eos_token_ids=eos_ids, batch_size=1)[0]
    p2_ok = check_p2(r2["raw_output"]) and (r2["output_tokens"] < 64)
    print(f"[sanity] probe2 bs=1 ok={p2_ok} toks={r2['output_tokens']} raw={r2['raw_output']!r}", flush=True)

    if not (p1_ok and p2_ok):
        raise RuntimeError(
            f"SANITY GATE FAILED at batch_size=1 on transformers={transformers.__version__}: "
            f"probe1={r1!r} probe2={r2!r}"
        )

    # Probe 3 (batch_size=4, left-padded mixed prompt lengths)
    batch_res = generate_batch(model, tokenizer, [p1, p2, p3, p4], max_new_tokens=64, eos_token_ids=eos_ids, batch_size=4)
    checks = [
        (not is_degenerate(batch_res[0], 64)) and any(ch.isdigit() for ch in batch_res[0]["raw_output"]),
        check_p2(batch_res[1]["raw_output"]) and (batch_res[1]["output_tokens"] < 64),
        ("paris" in batch_res[2]["raw_output"].lower()) and (batch_res[2]["output_tokens"] < 64),
        ("25" in batch_res[3]["raw_output"]) and (batch_res[3]["output_tokens"] < 64),
    ]
    for idx, (ok, res) in enumerate(zip(checks, batch_res), start=1):
        print(f"[sanity] probe3[{idx}] bs=4 ok={ok} toks={res['output_tokens']} raw={res['raw_output']!r}", flush=True)
    if all(checks):
        print("[sanity] PASS: batch_size=4 left-padded coherent -> using batch_size=16", flush=True)
        return BATCH_SIZE
    print(
        "[sanity] WARN: batch_size=1 passed but batch_size=4 left-padded failed -> falling back to batch_size=1",
        flush=True,
    )
    return 1


def tokenize_words(text: str) -> list[str]:
    return re.findall(r"[a-z0-9']+", text.lower())


def distinct_2(texts: list[str]) -> float:
    total = 0
    unique = set()
    for t in texts:
        words = tokenize_words(t)
        for i in range(len(words) - 1):
            unique.add((words[i], words[i + 1]))
            total += 1
    return (len(unique) / total) if total > 0 else 0.0


def build_train_5grams(train_rows: list[dict]) -> set[tuple[str, ...]]:
    grams: set[tuple[str, ...]] = set()
    for r in train_rows:
        words = tokenize_words(r.get("target_tweet", ""))
        for i in range(len(words) - 4):
            grams.add(tuple(words[i : i + 5]))
    return grams


def ngram_5_overlap_stats(texts: list[str], train_5grams: set[tuple[str, ...]]) -> dict:
    ratios = []
    any_overlap = 0
    for t in texts:
        words = tokenize_words(t)
        if len(words) < 5:
            ratios.append(0.0)
            continue
        gs = [tuple(words[i : i + 5]) for i in range(len(words) - 4)]
        hits = sum(1 for g in gs if g in train_5grams)
        if hits > 0:
            any_overlap += 1
        ratios.append(hits / len(gs))
    return {
        "mean_5gram_overlap_ratio": round(float(np.mean(ratios)), 6) if ratios else 0.0,
        "max_5gram_overlap_ratio": round(float(np.max(ratios)), 6) if ratios else 0.0,
        "tweets_with_any_5gram_hit": any_overlap,
        "n_tweets": len(texts),
    }


@torch.no_grad()
def score_humanpulse(texts: list[str], ckpt_dir: Path, device: torch.device) -> list[float]:
    temp_path = ckpt_dir / "temperature.json"
    temperature = 1.0
    max_length = 256
    if temp_path.exists():
        meta = json.loads(temp_path.read_text(encoding="utf-8"))
        temperature = float(meta.get("temperature", 1.0))
        max_length = int(meta.get("max_length", 256))
    tok = AutoTokenizer.from_pretrained(ckpt_dir)
    if tok.pad_token_id is None:
        tok.pad_token = tok.eos_token
    clf = AutoModelForSequenceClassification.from_pretrained(ckpt_dir).to(device)
    clf.eval()
    amp_dtype = (
        torch.bfloat16
        if (device.type == "cuda" and torch.cuda.get_device_capability(0)[0] >= 8)
        else torch.float16
    )
    probs = []
    for start in range(0, len(texts), 32):
        batch = texts[start : start + 32]
        enc = tok(
            batch,
            return_tensors="pt",
            padding=True,
            truncation=True,
            max_length=max_length,
        ).to(device)
        with torch.amp.autocast("cuda", dtype=amp_dtype, enabled=device.type == "cuda"):
            logits = clf(**enc).logits.float().cpu().numpy() / temperature
        logits -= logits.max(axis=1, keepdims=True)
        exps = np.exp(logits)
        p_human = exps[:, 1] / exps.sum(axis=1)
        probs.extend(float(p) for p in p_human)
    del clf
    if device.type == "cuda":
        torch.cuda.empty_cache()
    return probs


def main() -> None:
    t0 = time.time()
    OUT_DIR.mkdir(parents=True, exist_ok=True)
    device = torch.device("cuda" if torch.cuda.is_available() else "cpu")
    model_dtype = (
        torch.bfloat16
        if (device.type == "cuda" and torch.cuda.get_device_capability(0)[0] >= 8)
        else torch.float16
    )
    gpu_name = torch.cuda.get_device_name(0) if device.type == "cuda" else "cpu"
    RUN_META["dtype"] = str(model_dtype)
    RUN_META["gpu"] = gpu_name
    print(
        f"[baselines] transformers={transformers.__version__} torch={torch.__version__} "
        f"device={device} gpu={gpu_name} dtype={model_dtype} model={MODEL_ID}"
    )

    # Prefer native transformers lfm3 (>=5.23); the hub's remote modeling_lfm3.py has a broken
    # cached-decode path on 5.24 (LFM3 HF discussion #35).
    try:
        tokenizer = AutoTokenizer.from_pretrained(MODEL_ID, trust_remote_code=False)
    except Exception as exc:
        print(f"[baselines] native tokenizer load failed ({exc}); using remote code", flush=True)
        tokenizer = AutoTokenizer.from_pretrained(MODEL_ID, trust_remote_code=True)
    if not tokenizer.chat_template:
        jinja_path = hf_hub_download(MODEL_ID, "chat_template.jinja")
        tokenizer.chat_template = Path(jinja_path).read_text(encoding="utf-8")
        print(f"[baselines] loaded external chat_template.jinja ({len(tokenizer.chat_template)} chars)")
    tokenizer.padding_side = "left"
    if tokenizer.pad_token_id is None:
        if "<|pad|>" in tokenizer.get_vocab():
            tokenizer.pad_token = "<|pad|>"
        else:
            tokenizer.pad_token = tokenizer.eos_token

    # Verify enable_thinking=False works (LFM3 emits an empty `<think></think>` block when disabled).
    probe = format_chat(tokenizer, "sys", "ping")
    print(f"[baselines] chat_template probe: {probe!r}")
    assert ("<think>" not in probe) or probe.endswith("<think></think>"), (
        f"enable_thinking=False opened a non-empty <think> block: {probe!r}"
    )

    eos_ids = []
    if tokenizer.eos_token_id is not None:
        eos_ids.append(tokenizer.eos_token_id)
    im_end_id = tokenizer.convert_tokens_to_ids("<|im_end|>")
    if isinstance(im_end_id, int) and im_end_id >= 0 and im_end_id not in eos_ids:
        eos_ids.append(im_end_id)
    print(f"[baselines] pad_id={tokenizer.pad_token_id} eos_ids={eos_ids}")

    try:
        model = AutoModelForCausalLM.from_pretrained(
            MODEL_ID, dtype=model_dtype, device_map="cuda", trust_remote_code=False
        )
        RUN_META["native"] = True
        RUN_META["use_cache"] = True
    except Exception as exc:
        print(f"[baselines] native lfm3 load failed ({exc}); falling back to remote code, no cache", flush=True)
        model = AutoModelForCausalLM.from_pretrained(
            MODEL_ID, dtype=model_dtype, device_map="cuda", trust_remote_code=True
        )
        RUN_META["native"] = False
        RUN_META["use_cache"] = False
    print(f"[baselines] model class={type(model).__module__}.{type(model).__name__} RUN_META={RUN_META}", flush=True)
    model.eval()
    print(f"[baselines] loaded {MODEL_ID} successfully", flush=True)
    active_bs = run_sanity_gate(model, tokenizer, eos_ids)

    # 1. DocVault 200
    print(f"[baselines] 1/3 DocVault 200 (batch_size={active_bs}) ...", flush=True)
    dv_rows = load_jsonl(EVALS_DIR / "docvault_gauntlet_200.jsonl")
    dv_prompts = [
        format_chat(
            tokenizer,
            DOCVAULT_SYSTEM,
            f"Extract this {r['doc_type']} into strict JSON matching the schema:\n\n{r['raw_text']}",
        )
        for r in dv_rows
    ]
    dv_gens = generate_batch(model, tokenizer, dv_prompts, max_new_tokens=512, eos_token_ids=eos_ids, batch_size=active_bs)
    dv_out = [
        {"id": r["id"], "doc_type": r["doc_type"], **g}
        for r, g in zip(dv_rows, dv_gens)
    ]
    write_jsonl(OUT_DIR / "raw_lfm3_docvault_preds.jsonl", dv_out)
    print(f"[baselines] DocVault sample[0] ({dv_out[0]['output_tokens']} toks): {dv_out[0]['raw_output'][:160]!r}", flush=True)

    # 2. SiteForge 50 (30 generate + 20 patch)
    print(f"[baselines] 2/3 SiteForge 50 (batch_size={active_bs}) ...", flush=True)
    sf_rows = load_jsonl(EVALS_DIR / "siteforge_gauntlet_50.jsonl")
    sf_gen_rows = [r for r in sf_rows if r["mode"] == "generate"]
    sf_patch_rows = [r for r in sf_rows if r["mode"] == "patch"]

    sf_gen_prompts = [
        format_chat(
            tokenizer,
            SITEFORGE_GEN_SYSTEM,
            (
                f"Prompt: {r['prompt']}\n"
                f"Required blocks: {json.dumps(r['required_blocks'])}\n"
                f"Theme target: {json.dumps(r['theme_target'])}\n"
                "Return strict SiteDocument JSON only."
            ),
        )
        for r in sf_gen_rows
    ]
    sf_patch_prompts = [
        format_chat(
            tokenizer,
            SITEFORGE_PATCH_SYSTEM,
            (
                f"base_revision: {r['base_revision']}\n"
                f"starting_live_ids: {json.dumps(r['starting_live_ids'])}\n"
                f"target_id: {r['target_id']}\n"
                f"instruction: {r['instruction']}\n"
                "Return strict DeltaLock PatchBatch JSON only."
            ),
        )
        for r in sf_patch_rows
    ]
    sf_gen_outs = generate_batch(model, tokenizer, sf_gen_prompts, max_new_tokens=1024, eos_token_ids=eos_ids, batch_size=active_bs)
    sf_patch_outs = generate_batch(model, tokenizer, sf_patch_prompts, max_new_tokens=384, eos_token_ids=eos_ids, batch_size=active_bs)
    sf_by_id = {}
    for r, g in zip(sf_gen_rows, sf_gen_outs):
        sf_by_id[r["id"]] = {"id": r["id"], "mode": "generate", **g}
    for r, g in zip(sf_patch_rows, sf_patch_outs):
        sf_by_id[r["id"]] = {"id": r["id"], "mode": "patch", **g}
    sf_out = [sf_by_id[r["id"]] for r in sf_rows]
    write_jsonl(OUT_DIR / "raw_lfm3_siteforge_preds.jsonl", sf_out)
    print(f"[baselines] SiteForge sample[0] ({sf_out[0]['output_tokens']} toks): {sf_out[0]['raw_output'][:160]!r}", flush=True)
    print(f"[baselines] SiteForge patch sample[0] ({sf_patch_outs[0]['output_tokens']} toks): {sf_patch_outs[0]['raw_output'][:160]!r}", flush=True)

    # 3. HumanVoice 71 unseen-author sparks
    print(f"[baselines] 3/3 HumanVoice 71 (batch_size={active_bs}) ...", flush=True)
    w_eval_path = hf_hub_download(VOICE_DATASET_REPO, "writer_eval_v5.jsonl", repo_type="dataset")
    w_train_path = hf_hub_download(VOICE_DATASET_REPO, "writer_train_v5.jsonl", repo_type="dataset")
    w_eval_rows = load_jsonl(w_eval_path)
    w_train_rows = load_jsonl(w_train_path)

    hv_prompts = [
        format_chat(
            tokenizer,
            HUMANVOICE_SYSTEM,
            r.get("prompt") or f"Write a short tweet about: {r.get('spark', '')}",
        )
        for r in w_eval_rows
    ]
    hv_gens = generate_batch(model, tokenizer, hv_prompts, max_new_tokens=128, eos_token_ids=eos_ids, batch_size=active_bs)
    print(f"[baselines] HumanVoice sample[0] ({hv_gens[0]['output_tokens']} toks): {hv_gens[0]['raw_output'][:160]!r}", flush=True)

    # Free LFM3 VRAM before loading HumanPulse scorer.
    del model
    if device.type == "cuda":
        torch.cuda.empty_cache()

    gen_texts = [g["raw_output"] for g in hv_gens]
    human_texts = [r["target_tweet"] for r in w_eval_rows]
    train_5grams = build_train_5grams(w_train_rows)

    gen_p_human = score_humanpulse(gen_texts, HUMANPULSE_DIR, device)
    human_p_human = score_humanpulse(human_texts, HUMANPULSE_DIR, device)

    hv_out = []
    for r, g, pg, ph in zip(w_eval_rows, hv_gens, gen_p_human, human_p_human):
        hv_out.append(
            {
                "id": r["id"],
                "author": r.get("author"),
                "raw_output": g["raw_output"],
                "output_tokens": g["output_tokens"],
                "latency_ms": g["latency_ms"],
                "p_human_generated": round(pg, 6),
                "p_human_real_target": round(ph, 6),
            }
        )
    write_jsonl(OUT_DIR / "raw_lfm3_humanvoice_preds.jsonl", hv_out)

    gen_arr = np.array(gen_p_human)
    hum_arr = np.array(human_p_human)
    train_authors = {str(r.get("author")) for r in w_train_rows}
    strict_mask = np.array([str(r.get("author")) not in train_authors for r in w_eval_rows], dtype=bool)
    overlap_authors = sorted({str(r.get("author")) for r in w_eval_rows} & train_authors)
    strict_gen_arr = gen_arr[strict_mask]
    strict_hum_arr = hum_arr[strict_mask]
    summary = {
        "run_meta": dict(RUN_META),
        "suite": "humanvoice_writer_eval_v5",
        "model": MODEL_ID,
        "enable_thinking": False,
        "decoding": "greedy",
        "n_eval": len(w_eval_rows),
        "n_eval_authors": len({str(r.get("author")) for r in w_eval_rows}),
        "overlap_authors_with_writer_train": overlap_authors,
        "strict_unseen_subset": {
            "n_eval": int(strict_mask.sum()),
            "raw_lfm3_mean_p_human": round(float(strict_gen_arr.mean()), 6) if len(strict_gen_arr) else None,
            "real_human_mean_p_human": round(float(strict_hum_arr.mean()), 6) if len(strict_hum_arr) else None,
            "raw_lfm3_pass_rate_p_ge_0_5": round(float((strict_gen_arr >= 0.5).mean()), 6) if len(strict_gen_arr) else None,
        },
        "raw_lfm3": {
            "mean_p_human": round(float(gen_arr.mean()), 6),
            "median_p_human": round(float(np.median(gen_arr)), 6),
            "pass_rate_p_ge_0_5": round(float((gen_arr >= 0.5).mean()), 6),
            "distinct_2": round(distinct_2(gen_texts), 6),
            "train_5gram_overlap": ngram_5_overlap_stats(gen_texts, train_5grams),
            "mean_output_tokens": round(float(np.mean([g["output_tokens"] for g in hv_gens])), 2),
            "mean_latency_ms": round(float(np.mean([g["latency_ms"] for g in hv_gens])), 2),
        },
        "real_human_targets": {
            "mean_p_human": round(float(hum_arr.mean()), 6),
            "median_p_human": round(float(np.median(hum_arr)), 6),
            "pass_rate_p_ge_0_5": round(float((hum_arr >= 0.5).mean()), 6),
            "distinct_2": round(distinct_2(human_texts), 6),
        },
        "human_gap_p_human": round(float(hum_arr.mean() - gen_arr.mean()), 6),
        "elapsed_seconds": round(time.time() - t0, 2),
    }
    with open(OUT_DIR / "raw_lfm3_humanvoice_summary.json", "w", encoding="utf-8") as f:
        json.dump(summary, f, indent=2)
        f.write("\n")

    print(
        f"[baselines] DONE HumanVoice: raw_mean_p_human={summary['raw_lfm3']['mean_p_human']:.4f} "
        f"vs real_human={summary['real_human_targets']['mean_p_human']:.4f} "
        f"distinct_2={summary['raw_lfm3']['distinct_2']:.4f} "
        f"elapsed={summary['elapsed_seconds']}s"
    )


if __name__ == "__main__":
    main()
