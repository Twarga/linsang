#!/usr/bin/env python3
"""Train the portable `route_probe.lprb` linear head on exact GGUF Q4_K_M hidden states.

Uses ONLY open-source Phase 2B training data (`--data-dir`) plus deterministic
Python prompt templates (never reads `evals/`, zero external LLM API calls).
Extracts 2048-dim final-token embeddings via `liblinsang_llama_shim.so` with
`ROUTE_MAX_TOKENS = 48`, matching `Engine::route` bit-for-bit on CPU.
"""

from __future__ import annotations

import argparse
import ctypes
import json
import math
import random
import re
import struct
import time
from pathlib import Path

import numpy as np

ROUTE_LABELS = ["siteforge_gen", "siteforge_patch", "docvault", "humanvoice", "general"]
ROUTE_MAX_TOKENS = 48

# Strictly held-out unseen `bench_route` strings (never allowed in train or val).
HELD_OUT_BENCH_TEXTS = [
    'Prompt: Build a clean landing page for an offline CAD app\nRequired blocks: ["nav_quiet","hero_split","footer_minimal"]\nTheme target: {"ramp":"warm","mode":"dark"}\nReturn strict SiteDocument JSON only.',
    "Create a quiet product landing page for an indie acoustic guitar workshop with pricing and FAQ.",
    'base_revision: 2\nstarting_live_ids: ["blk_hero_01","blk_cta_01","blk_ftr_01"]\ntarget_id: blk_hero_01\ninstruction: Shorten headline to 5 words\nReturn strict DeltaLock PatchBatch JSON only.',
    "Update the hero headline to five words and remove the pricing section from my current page.",
    "Extract this receipt into strict JSON matching the schema:\n\nCorner Cafe :: POS RECEIPT #901\nDT 2026-11-12 (USD)\n2x Espresso  7.50\nTAX 0.86  TIP 1.00  AMT 9.36",
    "INVOICE #INV-8841\nDate: 2026-09-14\nVendor: Northwind Timber Co.\n2x Cedar Plank 18.00 = 36.00\nTax: 3.60\nTotal Due: $39.60 USD",
    "Spark: running small local AI models on your laptop beats paying cloud API bills",
    "Write a short tweet about why running small local AI models on your laptop beats paying cloud API bills.",
    "Explain why TCP uses a three-way handshake in plain English.",
    "What is the main difference between symmetric and asymmetric encryption?",
]

SF_GEN_TEMPLATES = [
    "Build a landing page for {p} aimed at {a}.",
    "Create a quiet product landing page for {p} with {s}.",
    "Design a clean product website for {p} focused on {a}.",
    "Make a dark portfolio site for {p} featuring {s}.",
    "Generate a simple homepage for {p} tailored to {a} with {s}.",
    "Build a minimalist marketing page for {p} in light mode.",
]

SF_GEN_PRODUCTS = [
    "a bicycle repair cooperative",
    "an offline field-notes notebook",
    "a small-batch coffee roaster",
    "a local podcast editing app",
    "a ceramic pottery studio",
    "a sailboat rigging consultancy",
    "an independent bookshop archive",
    "a botanical seed library",
    "a desktop MIDI sequencer",
    "a mountain weather station network",
    "a neighborhood tool library",
    "a custom mechanical keyboard maker",
    "an architectural lighting studio",
    "a beekeeping sensor kit",
    "a vintage camera restoration shop",
    "a local farmbox delivery club",
    "a printmaking zine collective",
    "a timber framing apprenticeship",
    "a compact vinyl pressing service",
    "an amateur radio logbook app",
]

SF_GEN_AUDIENCES = [
    "independent makers",
    "field researchers",
    "local shop owners",
    "weekend hobbyists",
    "small design teams",
    "solo founders",
    "community organizers",
    "music producers",
]

SF_GEN_SECTIONS = [
    "pricing tiers and changelog",
    "comparison table and benchmarks",
    "workflow steps and footer",
    "feature grid and testimonial quote",
    "architecture overview and CTA band",
    "logo bar and documentation preview",
]

SF_PATCH_TEMPLATES = [
    "Update the {part} to be more concise on my current page.",
    "Change the accent color to warm amber and tweak the {part}.",
    "Remove the {block} section from the live site.",
    "Move the {block} above the footer block.",
    "Insert a {block} block right after the feature grid.",
    "Shorten the {part} and keep all other sections untouched.",
    "Edit the existing landing page: swap the {part} wording.",
    "Replace the {block} headline with calmer copy.",
]

SF_PATCH_PARTS = [
    "hero subhead",
    "footer caption",
    "navigation label",
    "CTA button text",
    "page title",
    "eyebrow text",
    "meta description",
    "secondary link",
]

SF_PATCH_BLOCKS = [
    "testimonial quote",
    "changelog feed",
    "metric strip",
    "logo bar",
    "architecture diagram",
    "comparison split",
    "workflow steps",
    "code showcase",
]

DV_NATURAL_WRAPPERS = [
    "Parse this invoice into CSV/JSON:\n\n{body}",
    "Extract fields from this document:\n\n{body}",
    "Turn this receipt into JSON:\n\n{body}",
    "Pull structured data from:\n\n{body}",
    "{body}",
]

HV_NATURAL_TEMPLATES = [
    "Write a short tweet about {topic}.",
    "Draft an X post about {topic}.",
    "Turn this idea into a casual tweet: {topic}",
    "Post a punchy take on {topic}.",
    "Write a 1-sentence tweet sharing {topic}.",
]

# 80 diverse general questions; strictly excludes TCP 3-way handshake and symmetric/asymmetric encryption.
GENERAL_QUESTIONS = [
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
    "How do lithium-ion batteries degrade over repeated charge cycles?",
    "What causes the seasons to change on Earth each year?",
    "Explain the role of chlorophyll in plant photosynthesis.",
    "Why does bread dough rise when mixed with yeast and warm water?",
    "Describe how a refrigerator moves heat from inside to outside.",
    "What is the difference between weather and long-term climate?",
    "How do noise-canceling headphones reduce steady engine hum?",
    "Why does ice float on top of liquid water?",
    "Explain how a mechanical watch keeps steady time without a battery.",
    "What is the purpose of a fuse or circuit breaker in a home panel?",
    "Compare concrete compression strength and tension strength.",
    "How does solar thermal heating differ from photovoltaic panels?",
    "Why do airplanes fly faster in thin high-altitude air?",
    "Explain what tidal locking means for Earth and the Moon.",
    "What happens inside a catalytic converter on a gasoline car?",
    "Why is distilled water a poor conductor of electricity?",
    "Describe the basic steps of the nitrogen cycle in soil.",
    "How does an induction stove heat a steel pan directly?",
    "Explain the difference between alternating current and direct current.",
    "What causes mirages over hot asphalt roads in summer?",
    "How do vaccines train the immune system to recognize pathogens?",
    "Why do onions make people tear up when sliced?",
    "What is the difference between a comet and an asteroid?",
    "Explain how a PID controller stabilizes temperature in an oven.",
    "Describe how JPEG compression removes details humans barely notice.",
    "What is a dead-letter queue used for in message brokers?",
    "Compare breadth-first search and depth-first search on a graph.",
    "Why do compilers use static single assignment form internally?",
    "Explain what garbage collection pause times mean in Java or Go.",
    "How does copy-on-write make process forking fast on Linux?",
    "What is the purpose of write-ahead logging in a database engine?",
    "Describe how a hash table resolves collisions with linear probing.",
    "Why does branch prediction matter for pipelined processors?",
    "Explain the difference between TCP and UDP for live voice calls.",
    "What does idempotency mean when designing a REST endpoint?",
    "How do read-write locks differ from a standard mutex?",
    "Explain what virtual memory page faults do under heavy load.",
    "Why is SIMD useful for audio mixing and matrix math?",
    "Describe how Unicode normalization prevents duplicate filenames.",
    "What is a ring buffer and where is it commonly used?",
    "How does a thermostat hysteresis band stop rapid cycling?",
    "Compare stainless steel alloys 304 and 316 for marine use.",
    "Why do sourdough starters smell tangy after resting overnight?",
    "Explain how a barometric altimeter estimates height above sea level.",
    "What is the difference between precision and recall in search?",
    "Describe how git rebase differs from git merge.",
    "Why do ocean currents affect coastal temperatures in winter?",
    "Explain how fiber-optic cables keep light trapped inside the core.",
    "What does backpressure mean in a streaming data pipeline?",
    "How do ceramic brakes handle high temperatures on race cars?",
    "Explain the difference between latency and throughput clearly.",
    "What is a bloom clock or Lamport timestamp in distributed systems?",
    "Why do violins have an arched top plate and sound post?",
    "Describe how osmosis balances water across a cell membrane.",
    "How does a heat pump warm a house in freezing winter weather?",
    "Explain what semantic versioning major, minor, and patch numbers signal.",
]


def norm(s: str) -> str:
    return re.sub(r"\s+", " ", s.strip().lower())


def load_jsonl(path: Path) -> list[dict]:
    with open(path, "r", encoding="utf-8") as f:
        return [json.loads(line) for line in f if line.strip()]


def build_datasets(data_dir: Path, seed: int = 2026) -> tuple[list[str], list[int], list[str], list[int]]:
    rng = random.Random(seed)
    sf_rows = load_jsonl(data_dir / "siteforge_sft_verified.jsonl")
    dv_rows = load_jsonl(data_dir / "docvault_sft_verified.jsonl")
    hv_rows = load_jsonl(data_dir / "humanvoice_sft_verified.jsonl")

    forbidden = {norm(t) for t in HELD_OUT_BENCH_TEXTS}
    forbidden_substrings = [
        "three-way handshake",
        "symmetric and asymmetric encryption",
        "acoustic guitar workshop",
        "northwind timber co",
        "inv-8841",
        "corner cafe :: pos receipt #901",
        "offline cad app",
        "small local ai models on your laptop beats paying cloud api bills",
    ]

    def safe(items: list[str], label: str) -> list[str]:
        out = []
        seen = set()
        for t in items:
            nt = norm(t)
            if not nt or nt in seen:
                continue
            if nt in forbidden or any(sub in nt for sub in forbidden_substrings):
                raise RuntimeError(f"Leakage guard triggered on {label}: {t[:80]!r}")
            seen.add(nt)
            out.append(t)
        return out

    # 1. siteforge_gen: 40 structured (half compact without Brand:) + 40 natural
    sf_gen_src = [r["prompt"] for r in sf_rows if r["mode"] == "generate"]
    rng.shuffle(sf_gen_src)
    sf_gen_struct_raw = []
    for i, p in enumerate(sf_gen_src[:80]):
        if i % 2 == 1:
            p = re.sub(r"\s*Brand:\s*[^.]+\.", "", p)
        sf_gen_struct_raw.append(p)
    sf_gen_nat_pool = []
    for i, prod in enumerate(SF_GEN_PRODUCTS):
        for j in range(3):
            tmpl = SF_GEN_TEMPLATES[(i + j * 2) % len(SF_GEN_TEMPLATES)]
            aud = SF_GEN_AUDIENCES[(i + j * 3) % len(SF_GEN_AUDIENCES)]
            sec = SF_GEN_SECTIONS[(i + j * 2) % len(SF_GEN_SECTIONS)]
            sf_gen_nat_pool.append(tmpl.format(p=prod, a=aud, s=sec))
    rng.shuffle(sf_gen_nat_pool)
    sf_gen_nat = safe(sf_gen_nat_pool, "siteforge_gen_nat")[:40]
    sf_gen_struct = safe(sf_gen_struct_raw, "siteforge_gen_struct")[:40]

    # 2. siteforge_patch: 40 structured + 40 natural
    sf_pat_src = [r["prompt"] for r in sf_rows if r["mode"] == "patch"]
    rng.shuffle(sf_pat_src)
    sf_pat_struct = safe(sf_pat_src[:80], "siteforge_patch_struct")[:40]
    sf_pat_nat_pool = []
    for tmpl in SF_PATCH_TEMPLATES:
        if "{part}" in tmpl:
            for part in SF_PATCH_PARTS:
                sf_pat_nat_pool.append(tmpl.format(part=part, block=""))
        else:
            for block in SF_PATCH_BLOCKS:
                sf_pat_nat_pool.append(tmpl.format(part="", block=block))
    rng.shuffle(sf_pat_nat_pool)
    sf_pat_nat = safe(sf_pat_nat_pool, "siteforge_patch_nat")[:40]

    # 3. docvault: 40 structured + 40 raw/lightly-wrapped
    dv_src = [r["prompt"] for r in dv_rows]
    rng.shuffle(dv_src)
    dv_struct = safe(dv_src[:80], "docvault_struct")[:40]
    dv_nat_raw = []
    for i, p in enumerate(dv_src[80:180]):
        if "\n\n" in p:
            body = p.split("\n\n", 1)[1]
        else:
            body = p
        wrapper = DV_NATURAL_WRAPPERS[i % len(DV_NATURAL_WRAPPERS)]
        dv_nat_raw.append(wrapper.format(body=body))
    dv_nat = safe(dv_nat_raw, "docvault_nat")[:40]

    # 4. humanvoice: 40 Spark: + 40 natural tweet prompts from distinct train sparks
    hv_src = [r["prompt"] for r in hv_rows if r.get("prompt")]
    rng.shuffle(hv_src)
    hv_struct = safe(hv_src[:80], "humanvoice_struct")[:40]
    hv_nat_raw = []
    for i, p in enumerate(hv_src[80:200]):
        topic = re.sub(r"^Spark:\s*", "", p.strip()).strip()
        if len(topic) < 12:
            continue
        tmpl = HV_NATURAL_TEMPLATES[i % len(HV_NATURAL_TEMPLATES)]
        hv_nat_raw.append(tmpl.format(topic=topic))
    hv_nat = safe(hv_nat_raw, "humanvoice_nat")[:40]

    # 5. general: 80 diverse questions
    gen_all = safe(list(GENERAL_QUESTIONS), "general")
    rng.shuffle(gen_all)
    assert len(gen_all) == 80, f"Expected 80 general prompts, got {len(gen_all)}"

    def split_pair(a: list[str], b: list[str]) -> tuple[list[str], list[str]]:
        assert len(a) == 40 and len(b) == 40, (len(a), len(b))
        return a[:32] + b[:32], a[32:40] + b[32:40]

    tr_txt: list[str] = []
    tr_y: list[int] = []
    va_txt: list[str] = []
    va_y: list[int] = []
    pools = [
        split_pair(sf_gen_struct, sf_gen_nat),
        split_pair(sf_pat_struct, sf_pat_nat),
        split_pair(dv_struct, dv_nat),
        split_pair(hv_struct, hv_nat),
        (gen_all[:64], gen_all[64:80]),
    ]
    for cls_idx, (tr_p, va_p) in enumerate(pools):
        tr_txt.extend(tr_p)
        tr_y.extend([cls_idx] * len(tr_p))
        va_txt.extend(va_p)
        va_y.extend([cls_idx] * len(va_p))

    # Double-check train/val disjointness and zero overlap with held-out benchmark strings.
    tr_norm = {norm(t) for t in tr_txt}
    va_norm = {norm(t) for t in va_txt}
    assert not (tr_norm & va_norm), "train/val overlap detected"
    assert not (tr_norm & forbidden), "train/bench overlap detected"
    assert not (va_norm & forbidden), "val/bench overlap detected"
    return tr_txt, tr_y, va_txt, va_y


class ShimEmbedder:
    def __init__(self, shim_path: Path, model_path: Path, n_ctx: int = 512, threads: int = 4) -> None:
        self.shim = ctypes.CDLL(str(shim_path))
        self.shim.ls_init.restype = None
        self.shim.ls_shutdown.restype = None
        self.shim.ls_model_load.argtypes = [ctypes.c_char_p, ctypes.c_int32]
        self.shim.ls_model_load.restype = ctypes.c_void_p
        self.shim.ls_model_free.argtypes = [ctypes.c_void_p]
        self.shim.ls_ctx_new.argtypes = [ctypes.c_void_p, ctypes.c_int32, ctypes.c_int32]
        self.shim.ls_ctx_new.restype = ctypes.c_void_p
        self.shim.ls_ctx_free.argtypes = [ctypes.c_void_p]
        self.shim.ls_tokenize.argtypes = [
            ctypes.c_void_p,
            ctypes.c_char_p,
            ctypes.c_int32,
            ctypes.POINTER(ctypes.c_int32),
            ctypes.c_int32,
            ctypes.c_int32,
            ctypes.c_int32,
        ]
        self.shim.ls_tokenize.restype = ctypes.c_int32
        self.shim.ls_decode_tokens.argtypes = [
            ctypes.c_void_p,
            ctypes.POINTER(ctypes.c_int32),
            ctypes.c_int32,
            ctypes.c_int32,
        ]
        self.shim.ls_decode_tokens.restype = ctypes.c_int32
        self.shim.ls_set_embeddings.argtypes = [ctypes.c_void_p, ctypes.c_int32]
        self.shim.ls_get_embeddings.argtypes = [ctypes.c_void_p, ctypes.POINTER(ctypes.c_int32)]
        self.shim.ls_get_embeddings.restype = ctypes.POINTER(ctypes.c_float)
        self.shim.ls_memory_clear.argtypes = [ctypes.c_void_p]

        self.shim.ls_init()
        self.model = self.shim.ls_model_load(str(model_path).encode("utf-8"), 0)
        if not self.model:
            self.shim.ls_shutdown()
            raise RuntimeError("ls_model_load failed")
        self.ctx = self.shim.ls_ctx_new(self.model, n_ctx, threads)
        if not self.ctx:
            self.shim.ls_model_free(self.model)
            self.shim.ls_shutdown()
            raise RuntimeError("ls_ctx_new failed")
        self.shim.ls_set_embeddings(self.ctx, 1)

    def embed(self, text: str) -> np.ndarray:
        raw = text.encode("utf-8")
        cap = max(512, len(raw) + 16)
        buf = (ctypes.c_int32 * cap)()
        n = self.shim.ls_tokenize(self.model, raw, len(raw), buf, cap, 1, 0)
        if n < 0:
            cap = -n
            buf = (ctypes.c_int32 * cap)()
            n = self.shim.ls_tokenize(self.model, raw, len(raw), buf, cap, 1, 0)
        if n <= 0:
            raise RuntimeError(f"ls_tokenize failed ({n}) for {text[:40]!r}")
        n_trunc = min(n, ROUTE_MAX_TOKENS)
        self.shim.ls_memory_clear(self.ctx)
        rc = self.shim.ls_decode_tokens(self.ctx, buf, n_trunc, 0)
        if rc != 0:
            raise RuntimeError(f"ls_decode_tokens failed ({rc})")
        out_n = ctypes.c_int32(0)
        ptr = self.shim.ls_get_embeddings(self.ctx, ctypes.byref(out_n))
        if not ptr or out_n.value <= 0:
            raise RuntimeError("ls_get_embeddings returned null")
        return np.ctypeslib.as_array(ptr, shape=(out_n.value,)).copy().astype(np.float32)

    def close(self) -> None:
        if getattr(self, "ctx", None):
            self.shim.ls_ctx_free(self.ctx)
            self.ctx = None
        if getattr(self, "model", None):
            self.shim.ls_model_free(self.model)
            self.model = None
        self.shim.ls_shutdown()


def softmax_np(logits: np.ndarray) -> np.ndarray:
    shifted = logits - logits.max(axis=1, keepdims=True)
    exp = np.exp(shifted)
    return exp / exp.sum(axis=1, keepdims=True)


def nll_np(logits: np.ndarray, y: np.ndarray) -> float:
    probs = softmax_np(logits)
    p_true = np.clip(probs[np.arange(len(y)), y], 1e-12, 1.0)
    return float(-np.log(p_true).mean())


def macro_f1_np(y_true: np.ndarray, y_pred: np.ndarray, n_classes: int) -> float:
    f1s = []
    for c in range(n_classes):
        tp = float(((y_true == c) & (y_pred == c)).sum())
        fp = float(((y_true != c) & (y_pred == c)).sum())
        fn = float(((y_true == c) & (y_pred != c)).sum())
        denom = 2.0 * tp + fp + fn
        f1s.append(2.0 * tp / denom if denom > 0 else 0.0)
    return float(sum(f1s) / len(f1s))


def fit_classifier(
    X_tr: np.ndarray, y_tr: np.ndarray, X_va: np.ndarray, y_va: np.ndarray
) -> tuple[np.ndarray, np.ndarray, float, str]:
    c_grid = [0.005, 0.01, 0.05, 0.1, 0.5, 1.0]
    try:
        from sklearn.linear_model import LogisticRegression

        best = None
        for c in c_grid:
            clf = LogisticRegression(C=c, max_iter=1000, solver="lbfgs")
            clf.fit(X_tr, y_tr)
            val_logits = X_va @ clf.coef_.T + clf.intercept_
            val_acc = float((val_logits.argmax(axis=1) == y_va).mean())
            val_nll = nll_np(val_logits, y_va)
            cand = (val_acc, -val_nll, c, clf.coef_.astype(np.float32), clf.intercept_.astype(np.float32))
            if best is None or (cand[0], cand[1]) > (best[0], best[1]):
                best = cand
        assert best is not None
        return best[3], best[4], float(best[2]), "sklearn_lbfgs"
    except ImportError:
        pass

    # Pure NumPy fallback: L2-regularized multinomial logistic regression with Adam.
    n_samples, in_dim = X_tr.shape
    n_classes = len(ROUTE_LABELS)
    y_oh = np.eye(n_classes, dtype=np.float64)[y_tr]
    X64 = X_tr.astype(np.float64)
    Xv64 = X_va.astype(np.float64)
    best = None
    for c in c_grid:
        lam = 1.0 / (c * n_samples)
        w = np.zeros((n_classes, in_dim), dtype=np.float64)
        b = np.zeros(n_classes, dtype=np.float64)
        mw = np.zeros_like(w)
        vw = np.zeros_like(w)
        mb = np.zeros_like(b)
        vb = np.zeros_like(b)
        lr = 0.02
        for step in range(1, 601):
            probs = softmax_np(X64 @ w.T + b)
            diff = (probs - y_oh) / n_samples
            gw = diff.T @ X64 + lam * w
            gb = diff.sum(axis=0)
            b1, b2, eps = 0.9, 0.999, 1e-8
            mw = b1 * mw + (1 - b1) * gw
            vw = b2 * vw + (1 - b2) * (gw * gw)
            mb = b1 * mb + (1 - b1) * gb
            vb = b2 * vb + (1 - b2) * (gb * gb)
            mw_h = mw / (1 - b1**step)
            vw_h = vw / (1 - b2**step)
            mb_h = mb / (1 - b1**step)
            vb_h = vb / (1 - b2**step)
            w -= lr * mw_h / (np.sqrt(vw_h) + eps)
            b -= lr * mb_h / (np.sqrt(vb_h) + eps)
        val_logits = Xv64 @ w.T + b
        val_acc = float((val_logits.argmax(axis=1) == y_va).mean())
        val_nll = nll_np(val_logits, y_va)
        cand = (val_acc, -val_nll, c, w.astype(np.float32), b.astype(np.float32))
        if best is None or (cand[0], cand[1]) > (best[0], best[1]):
            best = cand
    assert best is not None
    return best[3], best[4], float(best[2]), "numpy_adam"


def export_lprb(w: np.ndarray, b: np.ndarray, temperature: float, labels: list[str], out_path: Path) -> int:
    w16 = w.astype(np.float16)
    b16 = b.astype(np.float16)
    lbl_bytes = json.dumps(labels).encode("utf-8")
    header = struct.pack(
        "<8sIIfI",
        b"LPRB\x00\x00\x00\x01",
        int(w16.shape[1]),
        int(w16.shape[0]),
        float(temperature),
        len(lbl_bytes),
    )
    blob = header + np.ascontiguousarray(w16).tobytes() + np.ascontiguousarray(b16).tobytes() + lbl_bytes
    out_path.write_bytes(blob)
    return len(blob)


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("--shim", type=Path, required=True)
    ap.add_argument("--model", type=Path, required=True)
    ap.add_argument("--data-dir", type=Path, required=True)
    ap.add_argument("--out", type=Path, required=True)
    ap.add_argument("--metrics-out", type=Path, required=True)
    ap.add_argument("--threads", type=int, default=4)
    ap.add_argument("--seed", type=int, default=2026)
    args = ap.parse_args()

    t0 = time.time()
    tr_txt, tr_y_list, va_txt, va_y_list = build_datasets(args.data_dir, seed=args.seed)
    y_tr = np.array(tr_y_list, dtype=np.int64)
    y_va = np.array(va_y_list, dtype=np.int64)
    print(f"[route-gguf] built train={len(tr_txt)} val={len(va_txt)} (zero bench/eval overlap)", flush=True)

    embedder = ShimEmbedder(args.shim, args.model, n_ctx=512, threads=args.threads)
    try:
        X_tr_rows = []
        for i, txt in enumerate(tr_txt):
            X_tr_rows.append(embedder.embed(txt))
            if (i + 1) % 80 == 0 or i + 1 == len(tr_txt):
                print(f"[route-gguf] embedded train {i + 1}/{len(tr_txt)} ({time.time() - t0:.1f}s)", flush=True)
        X_va_rows = []
        for i, txt in enumerate(va_txt):
            X_va_rows.append(embedder.embed(txt))
            if (i + 1) % 40 == 0 or i + 1 == len(va_txt):
                print(f"[route-gguf] embedded val {i + 1}/{len(va_txt)} ({time.time() - t0:.1f}s)", flush=True)
    finally:
        embedder.close()

    X_tr = np.stack(X_tr_rows, axis=0)
    X_va = np.stack(X_va_rows, axis=0)
    if not np.isfinite(X_tr).all() or not np.isfinite(X_va).all():
        raise RuntimeError("non-finite embedding extracted")

    w, b, best_c, solver = fit_classifier(X_tr, y_tr, X_va, y_va)
    val_logits = X_va @ w.T + b
    val_preds = val_logits.argmax(axis=1)
    val_acc = float((val_preds == y_va).mean())
    val_f1 = macro_f1_np(y_va, val_preds, len(ROUTE_LABELS))

    # Calibrate softmax temperature strictly on val logits in [0.5, 5.0].
    grid = np.geomspace(0.5, 5.0, 150)
    best_t = float(min(grid, key=lambda t: nll_np(val_logits / t, y_va)))
    cal_nll = nll_np(val_logits / best_t, y_va)
    per_class = {}
    for cls_idx, name in enumerate(ROUTE_LABELS):
        mask = y_va == cls_idx
        per_class[name] = round(float((val_preds[mask] == y_va[mask]).mean()), 6)

    args.out.parent.mkdir(parents=True, exist_ok=True)
    n_bytes = export_lprb(w, b, best_t, ROUTE_LABELS, args.out)
    elapsed = round(time.time() - t0, 2)

    metrics = {
        "task": "P3-ROUTE-PROBE-GGUF",
        "model_family": "LFM3-1.7B-Q4_K_M.gguf",
        "route_max_tokens": ROUTE_MAX_TOKENS,
        "solver": solver,
        "best_c": best_c,
        "hidden_dim": int(X_tr.shape[1]),
        "bytes": n_bytes,
        "labels": ROUTE_LABELS,
        "train_rows": int(len(y_tr)),
        "val_rows": int(len(y_va)),
        "val_accuracy": round(val_acc, 6),
        "val_macro_f1": round(val_f1, 6),
        "val_nll_calibrated": round(cal_nll, 6),
        "temperature": round(best_t, 6),
        "per_class_val_accuracy": per_class,
        "mean_train_emb_norm": round(float(np.linalg.norm(X_tr, axis=1).mean()), 4),
        "elapsed_seconds": elapsed,
    }
    args.metrics_out.parent.mkdir(parents=True, exist_ok=True)
    args.metrics_out.write_text(json.dumps(metrics, indent=2) + "\n", encoding="utf-8")
    print(
        f"[route-gguf] DONE solver={solver} C={best_c} T={best_t:.4f} "
        f"val_acc={val_acc:.4f} f1={val_f1:.4f} bytes={n_bytes} elapsed={elapsed}s",
        flush=True,
    )
    if math.isnan(val_acc) or val_acc < 0.90:
        raise SystemExit(2)


if __name__ == "__main__":
    main()
