#!/usr/bin/env python3
"""Evaluate naked open-weight rival LLMs on Colab A100 across the 3 locked Phase 1 gauntlets.

Zero TOS issues: public Hugging Face open-weight models + locked eval gauntlets only.
Writes prediction JSONLs and meta JSONs to --out-dir, freeing GPU & disk cache between rivals.
"""

from __future__ import annotations

import argparse
import gc
import json
import os
import re
import shutil
import sys
import time
from pathlib import Path

import torch
import transformers
from huggingface_hub import hf_hub_download
from transformers import AutoModelForCausalLM, AutoTokenizer

sys.path.insert(0, str(Path(__file__).resolve().parent))
import humanvoice_rubric as hv_rubric

VOICE_REPO = "poseljacob/tweet-human-vs-ai-v5"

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
        return [json.loads(line) for line in f if line.strip()]


def write_jsonl(path: Path, rows: list[dict]) -> None:
    with open(path, "w", encoding="utf-8") as f:
        for row in rows:
            f.write(json.dumps(row, ensure_ascii=False) + "\n")


def strip_think(text: str) -> str:
    # Remove thinking channels BEFORE stripping special tokens.
    text = re.sub(r"<\|channel\|>thought.*?<channel\|>", "", text, flags=re.DOTALL)
    text = re.sub(r"<think>.*?</think>", "", text, flags=re.DOTALL)
    text = re.sub(r"<thought>.*?</thought>", "", text, flags=re.DOTALL)
    for open_tag, close_tag in (("<think>", "</think>"), ("<thought>", "</thought>")):
        if close_tag in text:
            text = text.rsplit(close_tag, 1)[1]
        if text.lstrip().startswith(open_tag):
            text = text.lstrip()[len(open_tag) :]
    # Strip leftover special/control tokens when decoding with skip_special_tokens=False.
    text = re.sub(
        r"<\|(?:im_end|im_start|eot_id|endoftext|end_of_turn|content_model_end_sampling|start_of_turn|channel|end_of_thought)\|>",
        "",
        text,
    )
    for marker in ("<end_of_turn>", "<start_of_turn>", "<turn|>", "<|turn>", "<eos>", "<pad>", "<bos>"):
        text = text.replace(marker, "")
    return text.strip()


def format_chat(tok, sys_msg: str, user_msg: str) -> str:
    msgs = [{"role": "system", "content": sys_msg}, {"role": "user", "content": user_msg}]
    try:
        return tok.apply_chat_template(
            msgs, tokenize=False, add_generation_prompt=True, enable_thinking=False
        )
    except TypeError:
        try:
            return tok.apply_chat_template(msgs, tokenize=False, add_generation_prompt=True)
        except Exception:
            # Some templates disallow explicit system role (e.g. older Gemma templates).
            merged = [{"role": "user", "content": f"{sys_msg}\n\n{user_msg}"}]
            return tok.apply_chat_template(merged, tokenize=False, add_generation_prompt=True)
    except Exception:
        merged = [{"role": "user", "content": f"{sys_msg}\n\n{user_msg}"}]
        try:
            return tok.apply_chat_template(
                merged, tokenize=False, add_generation_prompt=True, enable_thinking=False
            )
        except TypeError:
            return tok.apply_chat_template(merged, tokenize=False, add_generation_prompt=True)


def clear_hf_cache(repo_id: str) -> None:
    cache_dir = Path(os.environ.get("HF_HOME", Path.home() / ".cache" / "huggingface")) / "hub"
    slug = "models--" + repo_id.replace("/", "--")
    target = cache_dir / slug
    if target.exists():
        shutil.rmtree(target, ignore_errors=True)
        print(f"[rival] cleared cache {target.name}", flush=True)


def make_quant_config(use_4bit: bool, compute_dtype):
    if not use_4bit:
        return None
    from transformers import BitsAndBytesConfig

    return BitsAndBytesConfig(
        load_in_4bit=True,
        bnb_4bit_quant_type="nf4",
        bnb_4bit_use_double_quant=True,
        bnb_4bit_compute_dtype=compute_dtype,
    )


def load_model_and_tok(repo_id: str, dtype, use_4bit: bool):
    # Try standard AutoModelForCausalLM first, then AutoModelForImageTextToText (for multimodal unified checkpoints).
    qcfg = make_quant_config(use_4bit, dtype)
    kwargs: dict = {"device_map": {"": 0}}
    if qcfg is not None:
        kwargs["quantization_config"] = qcfg
        kwargs["dtype"] = dtype
    else:
        kwargs["dtype"] = dtype

    attempts = [
        ("causal", False),
        ("vlm", False),
        ("causal", True),
        ("vlm", True),
    ]
    last_err = None
    for kind, remote in attempts:
        try:
            if kind == "vlm":
                from transformers import AutoModelForImageTextToText, AutoProcessor

                model = AutoModelForImageTextToText.from_pretrained(
                    repo_id,
                    trust_remote_code=remote,
                    **kwargs,
                ).eval()
                try:
                    tok = AutoTokenizer.from_pretrained(repo_id, trust_remote_code=remote)
                except Exception:
                    proc = AutoProcessor.from_pretrained(repo_id, trust_remote_code=remote)
                    tok = proc.tokenizer
            else:
                model = AutoModelForCausalLM.from_pretrained(
                    repo_id,
                    trust_remote_code=remote,
                    **kwargs,
                ).eval()
                tok = AutoTokenizer.from_pretrained(repo_id, trust_remote_code=remote)
            print(
                f"[rival] loaded {repo_id} via {kind} remote={remote} 4bit={use_4bit} class={type(model).__name__}",
                flush=True,
            )
            return model, tok, f"{kind}_remote={remote}"
        except Exception as exc:
            last_err = exc
            print(
                f"[rival] attempt {kind} remote={remote} 4bit={use_4bit} failed for {repo_id}: {type(exc).__name__}: {str(exc)[:220]}",
                flush=True,
            )
            gc.collect()
            torch.cuda.empty_cache()
    raise RuntimeError(f"all load attempts failed for {repo_id}: {last_err}")


def gen_batch(model, tok, prompts: list[str], max_new: int, eos_ids: list[int], bs: int = 8) -> list[dict]:
    results = []
    stop_set = set(eos_ids) | ({tok.pad_token_id} if tok.pad_token_id is not None else set())
    idx = 0
    cur_bs = bs
    while idx < len(prompts):
        chunk = prompts[idx : idx + cur_bs]
        try:
            t0 = time.perf_counter()
            enc = tok(chunk, return_tensors="pt", padding=True, truncation=True, max_length=2048).to("cuda")
            plen = enc["input_ids"].shape[1]
            with torch.inference_mode():
                gen = model.generate(
                    **enc,
                    max_new_tokens=max_new,
                    do_sample=False,
                    temperature=None,
                    top_p=None,
                    top_k=None,
                    use_cache=True,
                    eos_token_id=eos_ids if eos_ids else None,
                    pad_token_id=tok.pad_token_id,
                )
            ms = (time.perf_counter() - t0) * 1000.0 / max(1, len(chunk))
            for i in range(len(chunk)):
                tl = gen[i, plen:].tolist()
                # Truncate at the first EOS token in case a batched row kept generating past EOS.
                for pos, tid in enumerate(tl):
                    if tid in stop_set:
                        tl = tl[:pos]
                        break
                raw = tok.decode(tl, skip_special_tokens=False).strip()
                results.append(
                    {
                        "raw_output": strip_think(raw),
                        "output_tokens": len(tl),
                        "latency_ms": round(ms, 2),
                    }
                )
            idx += len(chunk)
            print(
                f"  [gen] {idx}/{len(prompts)} (bs={cur_bs}) batch_ms={ms:.0f} sample_toks={results[-1]['output_tokens']}",
                flush=True,
            )
        except torch.cuda.OutOfMemoryError:
            torch.cuda.empty_cache()
            if cur_bs <= 1:
                raise
            cur_bs = max(1, cur_bs // 2)
            print(f"  [gen] OOM -> reducing bs to {cur_bs}", flush=True)
    return results


def choose_rivals(vram_gb: float) -> list[tuple[str, str, float, bool]]:
    # Group 1: 12B dense (11.96B params; 4-bit fits T4 14.6 GB)
    rivals: list[tuple[str, str, float, bool]] = [
        ("gemma4_12b", "google/gemma-4-12B-it", 12.0, vram_gb < 34.0)
    ]
    # Group 2: Inkling 2 Mini (26.39B params; needs >= 21 GB VRAM even in 4-bit)
    if vram_gb >= 21.0:
        rivals.append(("inkling2_mini", "thinkingmachines/Inkling-2-Mini", 26.4, vram_gb < 60.0))
    # Group 3: Qwen4-35B-A3B (56.82B total params; 4-bit only on >= 36 GB VRAM) -> Qwen3-14B (14.77B)
    if vram_gb >= 72.0 and hasattr(transformers, "Qwen4MoeForConditionalGeneration"):
        rivals.append(("qwen4_35b_a3b", "Qwen/Qwen4-35B-A3B", 56.8, True))
    elif vram_gb >= 36.0 and hasattr(transformers, "Qwen4MoeForConditionalGeneration"):
        rivals.append(("qwen4_35b_a3b", "Qwen/Qwen4-35B-A3B", 56.8, True))
    else:
        rivals.append(("qwen3_14b", "Qwen/Qwen3-14B", 14.8, vram_gb < 34.0))
    return rivals


def load_complete_jsonl(path: Path, expected_n: int) -> list[dict] | None:
    if not path.exists():
        return None
    try:
        rows = load_jsonl(path)
    except Exception:
        return None
    return rows if len(rows) == expected_n else None


def eval_one(
    slug: str,
    repo_id: str,
    params_b_hint: float,
    use_4bit: bool,
    evals_dir: Path,
    hv_rows: list[dict],
    out_dir: Path,
    dtype,
    bs: int,
) -> dict:
    t0 = time.time()
    dv_rows = load_jsonl(evals_dir / "docvault_gauntlet_200.jsonl")
    sf_rows = load_jsonl(evals_dir / "siteforge_gauntlet_50.jsonl")
    dv_path = out_dir / f"{slug}_docvault_preds.jsonl"
    sf_path = out_dir / f"{slug}_siteforge_preds.jsonl"
    hv_path = out_dir / f"{slug}_humanvoice_preds.jsonl"
    meta_path = out_dir / f"{slug}_meta.json"

    dv_done = load_complete_jsonl(dv_path, len(dv_rows))
    sf_done = load_complete_jsonl(sf_path, len(sf_rows))
    hv_done = load_complete_jsonl(hv_path, len(hv_rows))
    if dv_done is not None and sf_done is not None and hv_done is not None and meta_path.exists():
        print(f"\n=== RIVAL {slug}: ALL 3 SUITES + META ALREADY COMPLETE, SKIPPING ===", flush=True)
        return json.loads(meta_path.read_text(encoding="utf-8"))

    print(f"\n=== RIVAL {slug}: {repo_id} (4bit={use_4bit}) ===", flush=True)
    model, tok, load_mode = load_model_and_tok(repo_id, dtype, use_4bit)
    try:
        tok.padding_side = "left"
        if tok.pad_token_id is None:
            tok.pad_token = tok.eos_token
        eos_ids: list[int] = []
        gen_eos = getattr(getattr(model, "generation_config", None), "eos_token_id", None)
        if isinstance(gen_eos, int):
            eos_ids.append(gen_eos)
        elif isinstance(gen_eos, (list, tuple)):
            for x in gen_eos:
                if isinstance(x, int) and x not in eos_ids:
                    eos_ids.append(x)
        if tok.eos_token_id is not None and int(tok.eos_token_id) not in eos_ids:
            eos_ids.append(int(tok.eos_token_id))
        for tok_str in ("<|im_end|>", "<end_of_turn>", "<|eot_id|>", "<turn|>", "<|content_model_end_sampling|>"):
            tid = tok.convert_tokens_to_ids(tok_str)
            if isinstance(tid, int) and tid >= 0 and tid != tok.unk_token_id and tid not in eos_ids:
                eos_ids.append(tid)
        print(f"[rival] {slug} eos_ids={eos_ids} pad_id={tok.pad_token_id}", flush=True)

        # 2-prompt sanity probe
        probe_p = [
            format_chat(tok, "Reply with OK only.", "ping"),
            format_chat(tok, HUMANVOICE_SYSTEM, "Spark: fast local software feels calm"),
        ]
        probe_out = gen_batch(model, tok, probe_p, max_new=32, eos_ids=eos_ids, bs=2)
        print(f"[rival] sanity probe: {probe_out}", flush=True)
        if not probe_out[0]["raw_output"] and not probe_out[1]["raw_output"]:
            raise RuntimeError("sanity probe produced empty outputs")

        # 1. DocVault 200
        if dv_done is not None:
            print(f"[rival] {slug} DocVault {len(dv_rows)}: RESUMED from existing file", flush=True)
        else:
            dv_prompts = [
                format_chat(tok, DOCVAULT_SYSTEM, f"Extract this {r['doc_type']} into strict JSON matching the schema:\n\n{r['raw_text']}")
                for r in dv_rows
            ]
            print(f"[rival] {slug} DocVault {len(dv_rows)} ...", flush=True)
            dv_gens = gen_batch(model, tok, dv_prompts, max_new=512, eos_ids=eos_ids, bs=bs)
            print(f"[rival] {slug} DocVault[0] ({dv_gens[0]['output_tokens']} toks): {dv_gens[0]['raw_output'][:160]!r}", flush=True)
            write_jsonl(
                dv_path,
                [{"id": r["id"], "doc_type": r["doc_type"], **g} for r, g in zip(dv_rows, dv_gens)],
            )

        # 2. SiteForge 50
        if sf_done is not None:
            print(f"[rival] {slug} SiteForge {len(sf_rows)}: RESUMED from existing file", flush=True)
        else:
            sf_gen = [r for r in sf_rows if r["mode"] == "generate"]
            sf_pat = [r for r in sf_rows if r["mode"] == "patch"]
            sf_gen_p = [
                format_chat(
                    tok,
                    SITEFORGE_GEN_SYSTEM,
                    f"Prompt: {r['prompt']}\nRequired blocks: {json.dumps(r['required_blocks'])}\nTheme target: {json.dumps(r['theme_target'])}\nReturn strict SiteDocument JSON only.",
                )
                for r in sf_gen
            ]
            sf_pat_p = [
                format_chat(
                    tok,
                    SITEFORGE_PATCH_SYSTEM,
                    f"base_revision: {r['base_revision']}\nstarting_live_ids: {json.dumps(r['starting_live_ids'])}\ntarget_id: {r['target_id']}\ninstruction: {r['instruction']}\nReturn strict DeltaLock PatchBatch JSON only.",
                )
                for r in sf_pat
            ]
            print(f"[rival] {slug} SiteForge {len(sf_gen)} gen + {len(sf_pat)} patch ...", flush=True)
            sf_gen_o = gen_batch(model, tok, sf_gen_p, max_new=1408, eos_ids=eos_ids, bs=max(1, bs // 2))
            sf_pat_o = gen_batch(model, tok, sf_pat_p, max_new=384, eos_ids=eos_ids, bs=bs)
            write_jsonl(
                sf_path,
                [{"id": r["id"], "mode": "generate", **g} for r, g in zip(sf_gen, sf_gen_o)]
                + [{"id": r["id"], "mode": "patch", **g} for r, g in zip(sf_pat, sf_pat_o)],
            )

        # 3. HumanVoice 71
        if hv_done is not None:
            print(f"[rival] {slug} HumanVoice {len(hv_rows)}: RESUMED from existing file", flush=True)
            hv_preds = hv_done
        else:
            hv_prompts = [
                format_chat(tok, HUMANVOICE_SYSTEM, r.get("prompt") or f"Write a short tweet about: {r.get('spark', '')}")
                for r in hv_rows
            ]
            print(f"[rival] {slug} HumanVoice {len(hv_rows)} ...", flush=True)
            hv_gens = gen_batch(model, tok, hv_prompts, max_new=128, eos_ids=eos_ids, bs=bs)
            hv_preds = [{"id": r["id"], "author": r.get("author"), **g} for r, g in zip(hv_rows, hv_gens)]
            write_jsonl(hv_path, hv_preds)

        # Quick rubric summary right away
        rubric_summary = hv_rubric.summarize_corpus([p["raw_output"] for p in hv_preds])
        clean_rate = float(rubric_summary["clean_pass_rate"])
        total_params = sum(p.numel() for p in model.parameters())
        meta = {
            "slug": slug,
            "model_id": repo_id,
            "status": "ok",
            "load_mode": load_mode,
            "quantization": "4bit_nf4" if use_4bit else str(dtype),
            "params_b": round(total_params / 1e9, 2) if total_params else params_b_hint,
            "dtype": str(dtype),
            "transformers_version": transformers.__version__,
            "eos_ids": eos_ids,
            "docvault_resumed": dv_done is not None,
            "siteforge_resumed": sf_done is not None,
            "humanvoice_resumed": hv_done is not None,
            "humanvoice_clean_pass_rate": round(clean_rate, 4),
            "elapsed_seconds": round(time.time() - t0, 2),
        }
        meta_path.write_text(json.dumps(meta, indent=2) + "\n", encoding="utf-8")
        print(f"[rival] {slug} DONE in {meta['elapsed_seconds']}s params={meta['params_b']}B hv_clean={clean_rate:.3f}", flush=True)
        return meta
    finally:
        del model
        gc.collect()
        torch.cuda.empty_cache()
        clear_hf_cache(repo_id)


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("--evals-dir", type=Path, default=Path("/content/evals"))
    ap.add_argument("--out-dir", type=Path, default=Path("/content/p5_out"))
    ap.add_argument("--batch-size", type=int, default=8)
    args = ap.parse_args()

    args.out_dir.mkdir(parents=True, exist_ok=True)
    gpu_name = torch.cuda.get_device_name(0)
    vram_gb = torch.cuda.get_device_properties(0).total_memory / (1024**3)
    dtype = torch.bfloat16 if torch.cuda.get_device_capability(0)[0] >= 8 else torch.float16
    print(f"[p5] GPU={gpu_name} VRAM={vram_gb:.1f}GB dtype={dtype} transformers={transformers.__version__}", flush=True)

    hv_path = Path(hf_hub_download(VOICE_REPO, "writer_eval_v5.jsonl", repo_type="dataset"))
    hv_rows = load_jsonl(hv_path)
    rivals = choose_rivals(vram_gb)
    print(f"[p5] planned rivals: {rivals}", flush=True)

    # Fallback Qwen3-14B if Qwen4-35B-A3B fails to load cleanly on installed transformers
    summary = {
        "task": "P5-COLAB-RIVALS",
        "gpu": gpu_name,
        "vram_gb": round(vram_gb, 1),
        "transformers_version": transformers.__version__,
        "dtype": str(dtype),
        "rivals": [],
    }
    index_path = args.out_dir / "rivals_run_index.json"
    qwen_done = False
    for slug, repo_id, pb, use_4bit in rivals:
        try:
            meta = eval_one(slug, repo_id, pb, use_4bit, args.evals_dir, hv_rows, args.out_dir, dtype, args.batch_size)
            summary["rivals"].append(meta)
            if slug.startswith("qwen"):
                qwen_done = True
        except Exception as exc:
            err_msg = f"{type(exc).__name__}: {str(exc)[:300]}"
            print(f"[p5] FAILED {slug} ({repo_id}): {err_msg}", flush=True)
            summary["rivals"].append({"slug": slug, "model_id": repo_id, "status": "failed", "error": err_msg})
            if slug.startswith("qwen") and not qwen_done and slug != "qwen3_14b":
                print("[p5] trying fallback Qwen/Qwen3-14B ...", flush=True)
                try:
                    meta = eval_one(
                        "qwen3_14b",
                        "Qwen/Qwen3-14B",
                        14.8,
                        vram_gb < 36.0,
                        args.evals_dir,
                        hv_rows,
                        args.out_dir,
                        dtype,
                        args.batch_size,
                    )
                    summary["rivals"].append(meta)
                    qwen_done = True
                except Exception as exc2:
                    summary["rivals"].append({"slug": "qwen3_14b", "model_id": "Qwen/Qwen3-14B", "status": "failed", "error": f"{type(exc2).__name__}: {str(exc2)[:300]}"})
            if slug.startswith("qwen") and not qwen_done:
                print("[p5] trying fallback Qwen/Qwen3.5-9B ...", flush=True)
                try:
                    meta = eval_one(
                        "qwen3.5_9b",
                        "Qwen/Qwen3.5-9B",
                        9.7,
                        vram_gb < 24.0,
                        args.evals_dir,
                        hv_rows,
                        args.out_dir,
                        dtype,
                        args.batch_size,
                    )
                    summary["rivals"].append(meta)
                    qwen_done = True
                except Exception as exc3:
                    summary["rivals"].append({"slug": "qwen3.5_9b", "model_id": "Qwen/Qwen3.5-9B", "status": "failed", "error": f"{type(exc3).__name__}: {str(exc3)[:300]}"})
        index_path.write_text(json.dumps(summary, indent=2) + "\n", encoding="utf-8")

    ok_count = sum(1 for r in summary["rivals"] if r.get("status") == "ok")
    print(f"[p5] ALL DONE: {ok_count} rivals succeeded", flush=True)
    if ok_count == 0:
        raise SystemExit(1)


if __name__ == "__main__":
    main()
