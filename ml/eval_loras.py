#!/usr/bin/env python3
"""Evaluate all 3 trained LFM3-1.7B LoRA+ adapters on the EXACT locked Phase 1 gauntlets.

Loads base LiquidAI/LFM3-1.7B once (native transformers 5.24.1, trust_remote_code=False,
use_cache=True), swaps each PEFT adapter cleanly, writes prediction JSONLs, and scores
HumanVoice LoRA head-to-head vs raw LFM3-1.7B using HumanPulse v2 + humanvoice_rubric.py.
"""

from __future__ import annotations

import argparse
import json
import os
import sys
import time
from pathlib import Path

import numpy as np
import torch
import transformers
from huggingface_hub import hf_hub_download, snapshot_download
from peft import PeftModel
from transformers import AutoModelForCausalLM, AutoModelForSequenceClassification, AutoTokenizer

sys.path.insert(0, "/content/ml")
sys.path.insert(0, str(Path(__file__).resolve().parent))
import humanvoice_rubric as hv_rubric

MODEL_ID = "LiquidAI/LFM3-1.7B"
VOICE_REPO = "poseljacob/tweet-human-vs-ai-v5"
EVALS_DIR = Path(os.environ.get("LINSANG_EVALS_DIR", "/content/evals"))
OUT_DIR = Path(os.environ.get("LINSANG_OUT_DIR", "/content/out"))
RAW_HV_PREDS = Path(os.environ.get("RAW_EVAL_PREDS", "/content/raw_lfm3_humanvoice_preds.jsonl"))
HP_V2_DIR = OUT_DIR / "humanpulse_v2_ckpt"
HF_PATH_FILE = Path("/content/hf_lfm3_path.txt")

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


def load_jsonl(path: Path) -> list[dict]:
    with open(path, "r", encoding="utf-8") as f:
        return [json.loads(l) for l in f if l.strip()]


def write_jsonl(path: Path, rows: list[dict]) -> None:
    with open(path, "w", encoding="utf-8") as f:
        for r in rows:
            f.write(json.dumps(r, ensure_ascii=False) + "\n")


def strip_think(text: str) -> str:
    if "</think>" in text:
        text = text.rsplit("</think>", 1)[1]
    if text.lstrip().startswith("<think>"):
        text = text.lstrip()[len("<think>") :]
    return text.strip()


def format_chat(tok, sys_msg: str, user_msg: str) -> str:
    return tok.apply_chat_template(
        [{"role": "system", "content": sys_msg}, {"role": "user", "content": user_msg}],
        tokenize=False,
        add_generation_prompt=True,
        enable_thinking=False,
    )


def get_lfm3_local_dir() -> str:
    if HF_PATH_FILE.exists():
        p = HF_PATH_FILE.read_text(encoding="utf-8").strip()
        if p and Path(p).is_dir():
            return p
    snap = snapshot_download(MODEL_ID)
    HF_PATH_FILE.write_text(snap + "\n", encoding="utf-8")
    return snap


def gen_batch(model, tok, prompts: list[str], max_new: int, eos_ids: list[int], bs: int = 16) -> list[dict]:
    res = []
    stop_set = set(eos_ids) | ({tok.pad_token_id} if tok.pad_token_id is not None else set())
    for start in range(0, len(prompts), bs):
        chunk = prompts[start : start + bs]
        t0 = time.perf_counter()
        enc = tok(chunk, return_tensors="pt", padding=True, truncation=True, max_length=2048).to("cuda")
        plen = enc["input_ids"].shape[1]
        with torch.inference_mode():
            gen = model.generate(
                **enc, max_new_tokens=max_new, do_sample=False, temperature=None, top_p=None, top_k=None,
                use_cache=True, eos_token_id=eos_ids, pad_token_id=tok.pad_token_id,
            )
        ms = (time.perf_counter() - t0) * 1000.0 / max(1, len(chunk))
        for i in range(len(chunk)):
            tl = gen[i, plen:].tolist()
            while tl and tl[-1] in stop_set:
                tl.pop()
            unstripped = tok.decode(tl, skip_special_tokens=True).strip()
            res.append({"raw_output": strip_think(unstripped), "output_tokens": len(tl), "latency_ms": round(ms, 2)})
        print(f"  [eval] {min(start+bs, len(prompts))}/{len(prompts)}", flush=True)
    return res


@torch.no_grad()
def score_hp_v2(texts: list[str], ckpt: Path, amp_dtype) -> list[float]:
    temp = float(json.loads((ckpt / "temperature.json").read_text()).get("temperature", 1.0))
    tok = AutoTokenizer.from_pretrained(ckpt)
    clf = AutoModelForSequenceClassification.from_pretrained(ckpt).to("cuda").eval()
    probs = []
    for s in range(0, len(texts), 32):
        enc = tok(texts[s : s + 32], return_tensors="pt", padding=True, truncation=True, max_length=256).to("cuda")
        with torch.amp.autocast("cuda", dtype=amp_dtype, enabled=True):
            lg = clf(**enc).logits.float().cpu().numpy() / temp
        lg -= lg.max(axis=1, keepdims=True)
        e = np.exp(lg)
        probs.extend(float(p) for p in e[:, 1] / e.sum(axis=1))
    del clf
    torch.cuda.empty_cache()
    return probs


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("--only", default="docvault,siteforge,humanvoice")
    args = ap.parse_args()
    targets = {x.strip() for x in args.only.split(",") if x.strip()}
    print(f"[eval] targets={sorted(targets)}", flush=True)

    t0 = time.time()
    local_dir = get_lfm3_local_dir()
    amp_dtype = torch.bfloat16 if torch.cuda.get_device_capability(0)[0] >= 8 else torch.float16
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

    base = AutoModelForCausalLM.from_pretrained(local_dir, dtype=amp_dtype, device_map="cuda", trust_remote_code=False).eval()

    # 1. DocVault 200
    if "docvault" in targets:
        print("[eval] 1/3 DocVault LoRA on locked DocVault 200 ...", flush=True)
        dv_model = PeftModel.from_pretrained(base, OUT_DIR / "docvault" / "peft").eval()
        dv_rows = load_jsonl(EVALS_DIR / "docvault_gauntlet_200.jsonl")
        dv_prompts = [format_chat(tok, DOCVAULT_SYSTEM, f"Extract this {r['doc_type']} into strict JSON matching the schema:\n\n{r['raw_text']}") for r in dv_rows]
        dv_gens = gen_batch(dv_model, tok, dv_prompts, max_new=512, eos_ids=eos_ids, bs=16)
        write_jsonl(OUT_DIR / "lora_docvault_preds.jsonl", [{"id": r["id"], "doc_type": r["doc_type"], **g} for r, g in zip(dv_rows, dv_gens)])
        base = dv_model.unload()
        del dv_model
        torch.cuda.empty_cache()

    # 2. SiteForge 50
    if "siteforge" in targets:
        print("[eval] 2/3 SiteForge LoRA on locked SiteForge 50 ...", flush=True)
        sf_model = PeftModel.from_pretrained(base, OUT_DIR / "siteforge" / "peft").eval()
        sf_rows = load_jsonl(EVALS_DIR / "siteforge_gauntlet_50.jsonl")
        sf_gen_r = [r for r in sf_rows if r["mode"] == "generate"]
        sf_pat_r = [r for r in sf_rows if r["mode"] == "patch"]
        sf_gen_p = [format_chat(tok, SITEFORGE_GEN_SYSTEM, f"Prompt: {r['prompt']}\nRequired blocks: {json.dumps(r['required_blocks'])}\nTheme target: {json.dumps(r['theme_target'])}\nReturn strict SiteDocument JSON only.") for r in sf_gen_r]
        sf_pat_p = [format_chat(tok, SITEFORGE_PATCH_SYSTEM, f"base_revision: {r['base_revision']}\nstarting_live_ids: {json.dumps(r['starting_live_ids'])}\ntarget_id: {r['target_id']}\ninstruction: {r['instruction']}\nReturn strict DeltaLock PatchBatch JSON only.") for r in sf_pat_r]
        sf_gen_o = gen_batch(sf_model, tok, sf_gen_p, max_new=1408, eos_ids=eos_ids, bs=8)
        sf_pat_o = gen_batch(sf_model, tok, sf_pat_p, max_new=384, eos_ids=eos_ids, bs=16)
        sf_by_id = {r["id"]: {"id": r["id"], "mode": "generate", **g} for r, g in zip(sf_gen_r, sf_gen_o)}
        sf_by_id.update({r["id"]: {"id": r["id"], "mode": "patch", **g} for r, g in zip(sf_pat_r, sf_pat_o)})
        write_jsonl(OUT_DIR / "lora_siteforge_preds.jsonl", [sf_by_id[r["id"]] for r in sf_rows])
        base = sf_model.unload()
        del sf_model
        torch.cuda.empty_cache()

    # 3. HumanVoice 71
    if "humanvoice" not in targets:
        del base
        torch.cuda.empty_cache()
        print(f"[eval] DONE targets={sorted(targets)} elapsed={round(time.time() - t0, 2)}s", flush=True)
        return

    print("[eval] 3/3 HumanVoice LoRA on writer_eval_v5.jsonl ...", flush=True)
    hv_model = PeftModel.from_pretrained(base, OUT_DIR / "humanvoice" / "peft").eval()
    w_eval = load_jsonl(hf_hub_download(VOICE_REPO, "writer_eval_v5.jsonl", repo_type="dataset"))
    w_train = load_jsonl(hf_hub_download(VOICE_REPO, "writer_train_v5.jsonl", repo_type="dataset"))
    hv_p = [format_chat(tok, HUMANVOICE_SYSTEM, r.get("prompt") or f"Write a short tweet about: {r.get('spark', '')}") for r in w_eval]
    hv_o = gen_batch(hv_model, tok, hv_p, max_new=128, eos_ids=eos_ids, bs=16)
    del hv_model, base
    torch.cuda.empty_cache()

    lora_texts = [g["raw_output"] for g in hv_o]
    human_texts = [r["target_tweet"] for r in w_eval]
    train_texts = [r["target_tweet"] for r in w_train]
    raw_by_id = {r["id"]: r["raw_output"] for r in load_jsonl(RAW_HV_PREDS)} if RAW_HV_PREDS.exists() else {}
    raw_texts = [raw_by_id.get(r["id"], "") for r in w_eval]

    lora_ph = score_hp_v2(lora_texts, HP_V2_DIR, amp_dtype)
    raw_ph = score_hp_v2(raw_texts, HP_V2_DIR, amp_dtype)
    hum_ph = score_hp_v2(human_texts, HP_V2_DIR, amp_dtype)

    hv_out = []
    for r, g, pl, pr, ph in zip(w_eval, hv_o, lora_ph, raw_ph, hum_ph):
        hv_out.append({
            "id": r["id"], "author": r.get("author"), "raw_output": g["raw_output"],
            "output_tokens": g["output_tokens"], "latency_ms": g["latency_ms"],
            "p_human_lora_v2": round(pl, 6), "p_human_raw_v2": round(pr, 6), "p_human_real_v2": round(ph, 6),
        })
    write_jsonl(OUT_DIR / "lora_humanvoice_preds.jsonl", hv_out)

    train_authors = {str(r.get("author")) for r in w_train}
    strict_mask = np.array([str(r.get("author")) not in train_authors for r in w_eval], dtype=bool)
    la, ra, ha = np.array(lora_ph), np.array(raw_ph), np.array(hum_ph)
    summary = {
        "suite": "humanvoice_lora_eval_v5",
        "scorer": "humanpulse_v2_plus_deterministic_rubric",
        "n_eval": len(w_eval),
        "strict_unseen_n": int(strict_mask.sum()),
        "win_rate_lora_vs_raw_all_71": round(float((la > ra).mean()), 6),
        "win_rate_lora_vs_raw_strict_53": round(float((la[strict_mask] > ra[strict_mask]).mean()), 6),
        "humanpulse_v2_scores": {
            "lora_mean_p_human_all": round(float(la.mean()), 6),
            "raw_mean_p_human_all": round(float(ra.mean()), 6),
            "real_human_mean_p_human_all": round(float(ha.mean()), 6),
            "lora_mean_p_human_strict53": round(float(la[strict_mask].mean()), 6),
            "raw_mean_p_human_strict53": round(float(ra[strict_mask].mean()), 6),
            "real_human_mean_p_human_strict53": round(float(ha[strict_mask].mean()), 6),
            "lora_pass_rate_ge_0_5": round(float((la >= 0.5).mean()), 6),
            "raw_pass_rate_ge_0_5": round(float((ra >= 0.5).mean()), 6),
        },
        "rubric": {
            "lora_humanvoice": hv_rubric.summarize_corpus(lora_texts, train_texts),
            "raw_lfm3_phase2a": hv_rubric.summarize_corpus(raw_texts, train_texts),
            "real_human_eval_71": hv_rubric.summarize_corpus(human_texts, train_texts),
        },
        "elapsed_seconds": round(time.time() - t0, 2),
    }
    (OUT_DIR / "lora_humanvoice_summary.json").write_text(json.dumps(summary, indent=2) + "\n", encoding="utf-8")
    print(f"[eval] DONE HumanVoice win_all71={summary['win_rate_lora_vs_raw_all_71']:.4f} win_strict53={summary['win_rate_lora_vs_raw_strict_53']:.4f} clean_pass={summary['rubric']['lora_humanvoice']['clean_pass_rate']:.4f}", flush=True)


if __name__ == "__main__":
    main()
