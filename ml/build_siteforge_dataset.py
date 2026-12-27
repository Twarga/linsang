#!/usr/bin/env python3
"""Build open-source, Rust-verified SiteForge SFT + DPO datasets (zero LLM API calls).

Sources:
  - KalnRangelov/landing-page-training-data (MIT, `data_md/train.jsonl` ONLY; never valid/test)
  - Strictly disjoint domain briefs (zero overlap with evals/siteforge_gauntlet_50.jsonl)

Outputs (in --out-dir, default scratch/phase2b_data):
  - siteforge_sft_candidates.jsonl
  - siteforge_dpo_pairs.jsonl
  - siteforge_dpo_chosen_check.jsonl
  - siteforge_dpo_rejected_check.jsonl
  - siteforge_source_meta.json
"""

from __future__ import annotations

import argparse
import html.parser
import json
import random
import re
import urllib.request
from pathlib import Path
from typing import Any

REPO_ROOT = Path(__file__).resolve().parent.parent
SEED = 0x20265F01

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

BANNED_HYPE = (
    "supercharge",
    "revolutionize",
    "game-changing",
    "unlock the power",
    "seamless magic",
)
PLACEHOLDERS = ("lorem ipsum", "[insert", "123,456", "tbd")

HF_TRAIN_URL = (
    "https://huggingface.co/datasets/KalnRangelov/landing-page-training-data"
    "/resolve/main/data_md/train.jsonl"
)

RAMPS = ["warm", "graphite", "ink"]
MODES = ["dark", "light"]
FONTS = ["technical", "warm_human", "editorial", "bold_craft"]
ACCENTS = [
    "#D9643A", "#B84A24", "#4F8EF7", "#2D6A4F", "#3E6B48", "#D99B26",
    "#9B3D2C", "#1E6091", "#0F5C8C", "#345995", "#5B9A68", "#1B6B73",
    "#4C956C", "#8B4513", "#1D4E89", "#2B59C3", "#6D4C41", "#1E5F74",
    "#5F6F52", "#A66A14", "#C97A40", "#3BA89A", "#C86D51", "#2F6F4E",
]
ICONS = ["layers", "shield", "search", "bolt", "file", "clock", "check", "globe"]


def lin_channel(c: int) -> float:
    s = c / 255.0
    return s / 12.92 if s <= 0.04045 else ((s + 0.055) / 1.055) ** 2.4


def rel_lum(hex_c: str) -> float:
    h = hex_c.lstrip("#")
    return 0.2126 * lin_channel(int(h[0:2], 16)) + 0.7152 * lin_channel(int(h[2:4], 16)) + 0.0722 * lin_channel(int(h[4:6], 16))


def contrast_ratio(a: str, b: str) -> float:
    la, lb = rel_lum(a), rel_lum(b)
    hi, lo = (la, lb) if la >= lb else (lb, la)
    return (hi + 0.05) / (lo + 0.05)


SAFE_ACCENTS = [a for a in ACCENTS if max(contrast_ratio("#141413", a), contrast_ratio("#FAF8F4", a)) >= 4.6]


def clean_text(raw: str, max_len: int = 120, forbid_bang: bool = True) -> str:
    # Strip emoji ranges and non-printable chars.
    chars = []
    for ch in raw:
        code = ord(ch)
        if 0x1F300 <= code <= 0x1FAFF or 0x2600 <= code <= 0x27BF:
            continue
        if code < 32 and ch not in " \t":
            continue
        chars.append(ch)
    s = re.sub(r"\s+", " ", "".join(chars)).strip()
    if forbid_bang:
        s = s.replace("!", "")
    for phrase in BANNED_HYPE:
        s = re.sub(re.escape(phrase), "improve", s, flags=re.IGNORECASE)
    for ph in PLACEHOLDERS:
        s = re.sub(re.escape(ph), "sample detail", s, flags=re.IGNORECASE)
    s = s.strip(" -|,:;")
    if len(s) > max_len:
        cut = s[:max_len].rsplit(" ", 1)[0]
        s = cut if len(cut) >= 10 else s[:max_len]
    return s.strip()


class HtmlCopyExtractor(html.parser.HTMLParser):
    def __init__(self) -> None:
        super().__init__()
        self._skip = 0
        self._tag = ""
        self._buf: list[str] = []
        self.title = ""
        self.headings: list[str] = []
        self.paragraphs: list[str] = []
        self.items: list[str] = []
        self.links: list[str] = []

    def handle_starttag(self, tag: str, attrs: list[tuple[str, str | None]]) -> None:
        if tag in ("script", "style", "svg", "noscript"):
            self._skip += 1
            return
        if self._skip == 0 and tag in ("title", "h1", "h2", "h3", "p", "li", "a", "button"):
            self._tag = tag
            self._buf = []

    def handle_endtag(self, tag: str) -> None:
        if tag in ("script", "style", "svg", "noscript") and self._skip > 0:
            self._skip -= 1
            return
        if self._skip == 0 and tag == self._tag:
            text = clean_text("".join(self._buf), max_len=140, forbid_bang=True)
            if len(text) >= 3:
                if tag == "title" and not self.title:
                    self.title = text
                elif tag in ("h1", "h2", "h3") and len(text) <= 85:
                    self.headings.append(text)
                elif tag == "p" and len(text) >= 18:
                    self.paragraphs.append(text)
                elif tag == "li" and len(text) >= 6:
                    self.items.append(text)
                elif tag in ("a", "button") and 2 <= len(text) <= 24:
                    self.links.append(text)
            self._tag = ""
            self._buf = []

    def handle_data(self, data: str) -> None:
        if self._skip == 0 and self._tag:
            self._buf.append(data)


def fetch_kaln_train(cache_path: Path) -> list[dict[str, Any]]:
    cache_path.parent.mkdir(parents=True, exist_ok=True)
    if not cache_path.exists():
        print(f"[siteforge] downloading train split ONLY: {HF_TRAIN_URL}")
        urllib.request.urlretrieve(HF_TRAIN_URL, cache_path)
    records = []
    with open(cache_path, "r", encoding="utf-8") as f:
        for line in f:
            line = line.strip()
            if not line:
                continue
            row = json.loads(line)
            msgs = row.get("messages", [])
            user_txt = next((m.get("content", "") for m in msgs if m.get("role") == "user"), "")
            asst_txt = next((m.get("content", "") for m in msgs if m.get("role") == "assistant"), "")
            parser = HtmlCopyExtractor()
            try:
                parser.feed(asst_txt)
            except Exception:
                continue
            brand = parser.title.split("|")[0].split("—")[0].split("-")[0].strip() if parser.title else ""
            brand = clean_text(brand, max_len=28, forbid_bang=True)
            if not brand:
                continue
            # Require at least some real extracted copy.
            if not parser.headings and not parser.paragraphs:
                continue
            records.append(
                {
                    "brand": brand,
                    "brief": clean_text(user_txt, max_len=180, forbid_bang=True),
                    "headings": [h for h in parser.headings if len(h) >= 8][:6],
                    "paragraphs": parser.paragraphs[:8],
                    "items": parser.items[:8],
                    "links": [l for l in parser.links if len(l) <= 20][:6],
                }
            )
    print(f"[siteforge] parsed {len(records)} usable open-source train rows from KalnRangelov")
    return records


DISJOINT_DOMAINS: list[tuple[str, str, str]] = [
    ("HarborNote", "offline markdown research vault", "writers"),
    ("KilnScale", "clay shrinkage calculator", "ceramicists"),
    ("BrambleMap", "trail elevation atlas", "hikers"),
    ("PortLedger", "berth fee register", "marina operators"),
    ("TallyDesk", "freelance tax worksheet", "consultants"),
    ("LoomGrid", "knitting chart studio", "knitters"),
    ("DriftLog", "kayak tide journal", "paddlers"),
    ("QuietDiff", "contract clause comparer", "legal analysts"),
    ("SiltTrack", "river turbidity log", "hydrologists"),
    ("PressProof", "risograph color planner", "printmakers"),
    ("RackCheck", "homelab power monitor", "self-hosters"),
    ("Herbarium", "pressed leaf catalog", "botanists"),
    ("ChordPad", "guitar voicing notebook", "guitarists"),
    ("VaultKey", "air-gapped backup manager", "security teams"),
    ("ShelfSync", "community library scanner", "librarians"),
    ("GrainLog", "film negative archive", "photographers"),
    ("BrewRatio", "pour-over recipe notebook", "baristas"),
    ("PipeWatch", "irrigation valve timer", "orchard managers"),
    ("SlatePlan", "film shotlist organizer", "cinematographers"),
    ("SignalBox", "shortwave logbook", "radio listeners"),
    ("FrameRate", "stop-motion exposure log", "animators"),
    ("SoilIndex", "compost temperature tracker", "market growers"),
    ("DockTime", "ferry timetable viewer", "island commuters"),
    ("MintProof", "coin catalog register", "collectors"),
    ("ReedTune", "wind instrument tuner", "band directors"),
    ("QuarryMap", "stone inventory tracker", "masons"),
    ("SpanCalc", "timber beam estimator", "carpenters"),
    ("PatchBay", "modular synth planner", "sound designers"),
    ("FrostCast", "vineyard freeze alerter", "viticulturists"),
    ("RouteCard", "courier manifest printer", "dispatchers"),
    ("TileGrid", "mosaic layout planner", "tile setters"),
    ("HerdBook", "pasture rotation record", "ranchers"),
    ("CueSheet", "theater lighting script", "stage managers"),
    ("LensLog", "microscope slide index", "pathologists"),
    ("BeamSync", "stage truss load sheet", "riggers"),
    ("LoomRoll", "fabric bolt inventory", "tailors"),
    ("CoreDrill", "borehole sample tracker", "geotechnicians"),
    ("DeckNote", "sailing watch logbook", "skippers"),
    ("CellarKey", "fermentation batch record", "cider makers"),
    ("PaperTrail", "archival box locator", "archivists"),
    ("MeshBench", "local network throughput tool", "sysadmins"),
    ("GlazeBook", "ceramic oxide formula log", "studio potters"),
    ("RunSheet", "relay race split tracker", "coaches"),
    ("MapPin", "field survey marker index", "cartographers"),
    ("PrintQueue", "3D filament spool ledger", "makers"),
    ("BookBind", "signature fold calculator", "bookbinders"),
    ("SoundCheck", "room reverb sweep logger", "acousticians"),
    ("StallLog", "farmers market sales pad", "vendors"),
    ("AnchorLog", "mooring chain inspector", "harbor masters"),
    ("FieldCard", "bird band capture ledger", "ornithologists"),
    ("GlassForm", "kiln annealing schedule", "glass artists"),
    ("ChartRoom", "nautical chart updater", "navigators"),
    ("BatchCard", "soap curing shelf tracker", "soapmakers"),
    ("ShiftBoard", "clinic roster builder", "coordinators"),
    ("SeedTray", "germination date calendar", "nursery staff"),
    ("SpecSheet", "audio cable pinout guide", "tech crews"),
    ("WaveGuide", "antenna SWR sweep chart", "radio builders"),
    ("CrateList", "moving box manifest app", "homeowners"),
    ("LoopTimer", "darkroom print timer", "analog printers"),
    ("MillWork", "CNC bit wear logbook", "machinists"),
]


def load_gauntlet_products() -> list[str]:
    products = []
    with open(REPO_ROOT / "evals" / "siteforge_gauntlet_50.jsonl", "r", encoding="utf-8") as f:
        for line in f:
            row = json.loads(line)
            if row.get("mode") == "generate":
                m = re.search(r"for a (.*?) aimed at (.*?)\.", row["prompt"])
                if m:
                    products.append(m.group(1).lower().strip())
    return products


def make_block(kind: str, brand: str, product: str, audience: str, pool: dict[str, Any] | None, rng: random.Random, idx: int) -> dict[str, Any]:
    bid_map = {
        "nav_quiet": "blk_nav_01",
        "hero_split": "blk_hero_01",
        "hero_editorial": "blk_hero_01",
        "metric_strip": "blk_metrics_01",
        "logo_bar": "blk_logos_01",
        "feature_asymmetric": "blk_asym_01",
        "feature_grid": "blk_grid_01",
        "architecture_diagram": "blk_arch_01",
        "benchmark_table": "blk_bench_01",
        "code_showcase": "blk_code_01",
        "workflow_steps": "blk_steps_01",
        "comparison_split": "blk_cmp_01",
        "testimonial_quote": "blk_quote_01",
        "pricing_tiers": "blk_price_01",
        "faq_accordion": "blk_faq_01",
        "cta_band": "blk_cta_01",
        "changelog_feed": "blk_log_01",
        "footer_minimal": "blk_footer_01",
    }
    def pick_para(fallback: str) -> str:
        if pool and pool["paragraphs"]:
            cand = clean_text(rng.choice(pool["paragraphs"]), max_len=125, forbid_bang=False)
            if len(cand) >= 18:
                return cand
        return fallback

    def pick_head(fallback: str, max_len: int = 68) -> str:
        if pool and pool["headings"]:
            cand = clean_text(rng.choice(pool["headings"]), max_len=max_len, forbid_bang=True)
            if len(cand) >= 8:
                return cand
        return clean_text(fallback, max_len=max_len, forbid_bang=True)

    if kind == "nav_quiet":
        spec = {
            "kind": "nav_quiet",
            "brand": clean_text(brand, max_len=24),
            "links": [
                {"label": "Overview", "href": "#blk_hero_01"},
                {"label": "Details", "href": "#blk_cta_01"},
            ],
            "action": {"label": "Get started", "href": "#blk_cta_01"},
        }
    elif kind == "hero_split":
        spec = {
            "kind": "hero_split",
            "eyebrow": clean_text(f"{brand} · Built for {audience}", max_len=56),
            "headline": pick_head(f"Dependable {product} for daily work", max_len=72),
            "subhead": pick_para(f"Designed for {audience} who prefer fast, predictable local software without clutter."),
            "primary_cta": {"label": "Start locally", "href": "#blk_cta_01"},
            "secondary_cta": {"label": "Read docs", "href": "https://example.org/docs"},
            "preview_title": clean_text(f"{brand} status", max_len=36),
            "preview_lines": [
                f"$ {brand.lower().replace(' ', '')[:12]} verify --strict",
                "ok: local index loaded cleanly",
                "mode: offline ready",
            ],
            "preview_metrics": [
                {"label": "Startup", "value": f"{rng.randint(12, 95)} ms", "comparison": "Cold launch"},
                {"label": "Memory", "value": f"{rng.randint(18, 140)} MB", "comparison": "Resident set"},
                {"label": "Offline", "value": "100%", "comparison": "No cloud call"},
            ],
        }
    elif kind == "hero_editorial":
        spec = {
            "kind": "hero_editorial",
            "eyebrow": clean_text(f"Edition {2026} · {brand}", max_len=48),
            "headline": pick_head(f"Calm {product} built for {audience}", max_len=72),
            "subhead": pick_para(f"Keep your {product} clear, searchable, and portable across standard laptops."),
            "primary_cta": {"label": "Explore release", "href": "#blk_cta_01"},
            "secondary_cta": {"label": "View source", "href": "https://example.org/source"},
            "caption": clean_text(f"MIT OR Apache-2.0 · Local-first for {audience}", max_len=72),
        }
    elif kind == "metric_strip":
        spec = {
            "kind": "metric_strip",
            "items": [
                {"label": "Latency p95", "value": f"{rng.randint(4, 38)} ms", "comparison": "Laptop CPU"},
                {"label": "Footprint", "value": f"{rng.randint(14, 180)} MB", "comparison": "Typical session"},
                {"label": "Checks", "value": "100%", "comparison": "Schema verified"},
                {"label": "License", "value": "Open", "comparison": "MIT or Apache"},
            ],
        }
    elif kind == "logo_bar":
        spec = {
            "kind": "logo_bar",
            "caption": "Compatible tooling",
            "names": ["Linux", "macOS", "Windows", "SQLite", "JSON"],
        }
    elif kind == "feature_asymmetric":
        spec = {
            "kind": "feature_asymmetric",
            "title": pick_head(f"Built around how {audience} work", max_len=64),
            "lead": pick_para(f"Core capabilities tuned for reliability inside a compact {product}."),
            "primary": {
                "title": "Predictable local storage",
                "body": pick_para("Every record saves atomically in plain documented formats you control."),
                "icon": rng.choice(ICONS),
            },
            "supporting": [
                {
                    "title": "Fast lookup",
                    "body": "Filter thousands of items in milliseconds without background indexing spikes.",
                    "icon": rng.choice(ICONS),
                },
                {
                    "title": "Clean exports",
                    "body": "Share structured reports cleanly in CSV, HTML, or archival JSON.",
                    "icon": rng.choice(ICONS),
                },
            ],
        }
    elif kind == "feature_grid":
        spec = {
            "kind": "feature_grid",
            "title": pick_head("Focused core workflow", max_len=60),
            "subhead": pick_para(f"Three essential tools for {audience}, kept intentionally small."),
            "items": [
                {
                    "title": "Structured capture",
                    "body": "Enter records cleanly with strict validation before anything hits disk.",
                    "icon": rng.choice(ICONS),
                },
                {
                    "title": "Offline reliability",
                    "body": "Works identically on airplanes, remote workshops, and air-gapped networks.",
                    "icon": rng.choice(ICONS),
                },
                {
                    "title": "Simple inspection",
                    "body": "Review exact diffs and rollback changes whenever needed.",
                    "icon": rng.choice(ICONS),
                },
            ],
        }
    elif kind == "architecture_diagram":
        spec = {
            "kind": "architecture_diagram",
            "title": "Clear three-stage flow",
            "subhead": "Deterministic steps from input file to verified output.",
            "nodes": [
                {"meta": "01 · input", "title": "Ingest", "detail": "Normalize raw records", "highlight": False},
                {"meta": "02 · check", "title": "Verify", "detail": "Enforce strict schema", "highlight": True},
                {"meta": "03 · save", "title": "Export", "detail": "Atomic disk write", "highlight": False},
            ],
            "caption": "No hidden telemetry or remote dependencies.",
        }
    elif kind == "benchmark_table":
        spec = {
            "kind": "benchmark_table",
            "title": "Measured local efficiency",
            "subhead": "Representative laptop CPU comparison run.",
            "columns": ["Latency", "Memory", "Verified"],
            "rows": [
                {"model": clean_text(brand, max_len=24), "values": [f"{rng.randint(8, 29)} ms", f"{rng.randint(24, 96)} MB", "100%"], "highlight": True},
                {"model": "Manual workflow", "values": [f"{rng.randint(180, 900)} ms", "N/A", "Variable"], "highlight": False},
            ],
            "footnote": "Measured on a single standard CPU without GPU acceleration.",
        }
    elif kind == "code_showcase":
        spec = {
            "kind": "code_showcase",
            "title": "Scriptable configuration",
            "body": "Keep workflows reproducible inside plain version-controlled files.",
            "filename": "config.json",
            "language": "json",
            "code": f'{{\n  "app": "{brand.lower().replace(" ", "-")[:20]}",\n  "offline": true,\n  "verify": true\n}}',
        }
    elif kind == "workflow_steps":
        spec = {
            "kind": "workflow_steps",
            "title": "Three straightforward steps",
            "subhead": f"From raw notes to organized output for {audience}.",
            "steps": [
                {"number": "01", "title": "Import records", "body": "Point the workspace at an existing local folder."},
                {"number": "02", "title": "Apply checks", "body": "Catch missing fields and formatting drift immediately."},
                {"number": "03", "title": "Publish output", "body": "Generate clean archival files ready to share."},
            ],
        }
    elif kind == "comparison_split":
        spec = {
            "kind": "comparison_split",
            "title": "Structured tool versus scattered files",
            "left_label": "Ad-hoc spreadsheets",
            "left_points": ["Silent rounding errors", "No version history", "Slow manual review"],
            "right_label": clean_text(brand, max_len=28),
            "right_points": ["Exact validation rules", "Undoable revisions", "Fast local search"],
        }
    elif kind == "testimonial_quote":
        spec = {
            "kind": "testimonial_quote",
            "quote": pick_para("Keeping every record deterministic and local saved hours during weekly reviews."),
            "author": rng.choice(["Nadia B.", "Martin K.", "Hanna L.", "Tariq M.", "Claire D.", "Kenji S."]),
            "role": clean_text(f"Lead · {audience}", max_len=36),
        }
    elif kind == "pricing_tiers":
        spec = {
            "kind": "pricing_tiers",
            "title": "Transparent licensing",
            "subhead": "Choose the distribution tier matching your team.",
            "plans": [
                {
                    "name": "Local",
                    "price": "$0",
                    "period": "Open source",
                    "description": f"Full offline {product} for individual use.",
                    "features": ["Unlimited local files", "Strict validation", "Plain export"],
                    "cta": {"label": "Download free", "href": "#blk_cta_01"},
                    "featured": True,
                },
                {
                    "name": "Team",
                    "price": f"${rng.choice([12, 19, 24])}",
                    "period": "per seat / month",
                    "description": "Shared archival rules and priority support.",
                    "features": ["Custom schemas", "Audit trail", "Email support"],
                    "cta": {"label": "Contact sales", "href": "https://example.org/team"},
                    "featured": False,
                },
            ],
        }
    elif kind == "faq_accordion":
        spec = {
            "kind": "faq_accordion",
            "title": "Common questions",
            "items": [
                {"question": "Does it require internet access?", "answer": "No. Core workflows run entirely offline on local storage."},
                {"question": "Can I export my records?", "answer": "Yes. Everything exports cleanly to documented JSON and CSV."},
            ],
        }
    elif kind == "cta_band":
        spec = {
            "kind": "cta_band",
            "headline": pick_head(f"Try {brand} on your own machine", max_len=64),
            "body": "Small binary, open documentation, and zero account requirement.",
            "primary_cta": {"label": "Download build", "href": "https://example.org/download"},
            "secondary_cta": None,
        }
    elif kind == "changelog_feed":
        spec = {
            "kind": "changelog_feed",
            "title": "Recent updates",
            "entries": [
                {"date": f"2026-{(idx % 12) + 1:02d}-14", "version": f"1.{idx % 4}.0", "summary": "Added stricter validation checks and faster local search."},
                {"date": f"2026-{(idx % 12) + 1:02d}-02", "version": f"1.{idx % 4}.0-rc1", "summary": "Refined keyboard navigation and offline export formatting."},
            ],
        }
    elif kind == "footer_minimal":
        spec = {
            "kind": "footer_minimal",
            "brand": clean_text(brand, max_len=24),
            "note": f"Built for {audience} with open standards.",
            "links": [{"label": "Docs", "href": "https://example.org/docs"}],
            "copyright": "MIT OR Apache-2.0",
        }
    else:
        raise ValueError(f"unknown block kind: {kind}")

    return {"id": bid_map[kind], "block": spec}


MIDDLE_KINDS = [
    "metric_strip", "logo_bar", "feature_asymmetric", "feature_grid",
    "architecture_diagram", "benchmark_table", "code_showcase", "workflow_steps",
    "comparison_split", "testimonial_quote", "pricing_tiers", "faq_accordion",
    "changelog_feed",
]


def build_site_doc(brand: str, product: str, audience: str, theme: dict[str, str], middle: list[str], hero_kind: str, pool: dict[str, Any] | None, rng: random.Random, idx: int, revision: int = 0) -> dict[str, Any]:
    blocks = [
        make_block("nav_quiet", brand, product, audience, pool, rng, idx),
        make_block(hero_kind, brand, product, audience, pool, rng, idx),
    ]
    for mk in middle:
        blocks.append(make_block(mk, brand, product, audience, pool, rng, idx))
    blocks.append(make_block("cta_band", brand, product, audience, pool, rng, idx))
    blocks.append(make_block("footer_minimal", brand, product, audience, pool, rng, idx))
    return {
        "schema_version": 1,
        "revision": revision,
        "lang": "en",
        "page_title": clean_text(f"{brand} — {product}", max_len=68),
        "meta_description": clean_text(f"Local-first {product} tailored for {audience}.", max_len=140),
        "theme": theme,
        "blocks": blocks,
    }


def make_patch_pair(rng: random.Random, idx: int, pool: dict[str, Any] | None) -> tuple[dict[str, Any], dict[str, Any], str, str, str]:
    brand, product, audience = DISJOINT_DOMAINS[idx % len(DISJOINT_DOMAINS)]
    rev = rng.randint(0, 15)
    theme = {
        "ramp": rng.choice(RAMPS),
        "mode": rng.choice(MODES),
        "accent_hex": rng.choice(SAFE_ACCENTS),
        "font_pairing": rng.choice(FONTS),
    }
    base_middle = ["logo_bar", "feature_grid", "architecture_diagram", "benchmark_table", "faq_accordion"]
    base_doc = build_site_doc(brand, product, audience, theme, base_middle, rng.choice(["hero_split", "hero_editorial"]), pool, rng, idx, revision=rev)
    op_choice = idx % 5
    if op_choice == 0:
        # update
        sub = idx % 4
        if sub == 0:
            new_head = clean_text(f"Compact {product} for {audience}", max_len=46)
            patch = {"base_revision": rev, "ops": [{"op": "update", "target_id": "blk_hero_01", "fields": {"headline": new_head}}]}
            target, instruction = "blk_hero_01", f"Shorten the hero headline to '{new_head}' while keeping product focus."
        elif sub == 1:
            lbl = rng.choice(["Download v1.0", "Open guide", "Install locally", "View benchmarks"])
            href = rng.choice(["#blk_bench_01", "#blk_arch_01", "https://example.org/get"])
            patch = {"base_revision": rev, "ops": [{"op": "update", "target_id": "blk_cta_01", "fields": {"primary_cta": {"label": lbl, "href": href}}}]}
            target, instruction = "blk_cta_01", f"Change the primary CTA label to '{lbl}' and point it to '{href}'."
        elif sub == 2:
            note = "Measured on standard laptop CPU without dedicated GPU."
            patch = {"base_revision": rev, "ops": [{"op": "update", "target_id": "blk_bench_01", "fields": {"footnote": note}}]}
            target, instruction = "blk_bench_01", "Add a footnote clarifying CPU-only measurement conditions."
        else:
            cp = rng.choice(["MIT OR Apache-2.0", "Apache-2.0", "MIT License"])
            patch = {"base_revision": rev, "ops": [{"op": "update", "target_id": "blk_footer_01", "fields": {"copyright": cp}}]}
            target, instruction = "blk_footer_01", f"Update the footer copyright line to '{cp}'."
    elif op_choice == 1:
        # insert_after
        new_kind = rng.choice(["metric_strip", "code_showcase", "comparison_split", "workflow_steps", "testimonial_quote"])
        after_id = rng.choice(["blk_hero_01", "blk_grid_01", "blk_arch_01"])
        blk = make_block(new_kind, brand, product, audience, pool, rng, idx + 100)
        new_id = f"blk_ins_{idx:03d}"
        props = {k: v for k, v in blk["block"].items() if k != "kind"}
        patch = {"base_revision": rev, "ops": [{"op": "insert_after", "after_id": after_id, "node": {"id": new_id, "kind": new_kind, "props": props}}]}
        target, instruction = after_id, f"Insert a {new_kind} block directly after {after_id}."
    elif op_choice == 2:
        # remove (safe non-hero, non-footer)
        rem_id = rng.choice(["blk_logos_01", "blk_faq_01", "blk_arch_01"])
        patch = {"base_revision": rev, "ops": [{"op": "remove", "target_id": rem_id}]}
        target, instruction = rem_id, f"Remove the {rem_id} section without altering any other section ID."
    elif op_choice == 3:
        # move
        mv_id = rng.choice(["blk_faq_01", "blk_bench_01", "blk_logos_01"])
        after_candidates = [b["id"] for b in base_doc["blocks"] if b["id"] not in (mv_id, "blk_footer_01")]
        after_id = rng.choice(after_candidates)
        patch = {"base_revision": rev, "ops": [{"op": "move", "target_id": mv_id, "after_id": after_id}]}
        target, instruction = mv_id, f"Move {mv_id} directly after {after_id}."
    else:
        # set_meta
        meta_title = clean_text(f"{brand} — {product} v2", max_len=68)
        patch = {"base_revision": rev, "ops": [{"op": "set_meta", "key": "page_title", "value": meta_title}]}
        target, instruction = "page_title", f"Update the page title metadata to '{meta_title}'."

    return base_doc, patch, target, instruction, patch["ops"][0]["op"]


def corrupt_generate(doc_json: str, rng: random.Random) -> str:
    doc = json.loads(doc_json)
    mode = rng.randint(0, 4)
    if mode == 0:
        # Duplicate JSON key
        return doc_json.replace('"lang": "en",', '"lang": "en", "lang": "fr",', 1)
    if mode == 1:
        # Remove footer_minimal
        doc["blocks"] = [b for b in doc["blocks"] if b["block"]["kind"] != "footer_minimal"]
        return json.dumps(doc, ensure_ascii=False)
    if mode == 2:
        # Emoji + exclamation + hype copy in hero
        for b in doc["blocks"]:
            if b["block"]["kind"] in ("hero_split", "hero_editorial"):
                b["block"]["headline"] = "Supercharge your workflow right now! 🚀"
        return json.dumps(doc, ensure_ascii=False)
    if mode == 3:
        # Unsafe URL
        for b in doc["blocks"]:
            if b["block"]["kind"] == "cta_band":
                b["block"]["primary_cta"]["href"] = "javascript:alert(1)"
        return json.dumps(doc, ensure_ascii=False)
    # Unknown block field
    doc["blocks"][0]["block"]["bogus_unknown_field"] = True
    return json.dumps(doc, ensure_ascii=False)


def corrupt_patch(base_doc: dict[str, Any], patch_json: str, rng: random.Random) -> str:
    p = json.loads(patch_json)
    mode = rng.randint(0, 2)
    if mode == 0:
        # Stale base_revision
        p["base_revision"] = base_doc["revision"] + 3
        return json.dumps(p, ensure_ascii=False)
    if mode == 1:
        # Duplicate key in patch object
        return patch_json.replace('"base_revision":', '"base_revision": 999, "base_revision":', 1)
    # Missing target ID
    p["ops"] = [{"op": "remove", "target_id": "blk_does_not_exist"}]
    return json.dumps(p, ensure_ascii=False)


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("--out-dir", type=Path, default=Path("out/phase2b_data"))
    ap.add_argument("--n-gen", type=int, default=1500)
    ap.add_argument("--n-patch", type=int, default=800)
    ap.add_argument("--n-dpo", type=int, default=450)
    args = ap.parse_args()

    rng = random.Random(SEED)
    args.out_dir.mkdir(parents=True, exist_ok=True)
    gauntlet_products = load_gauntlet_products()
    # Assert disjointness against locked SiteForge gauntlet.
    for _, prod, _ in DISJOINT_DOMAINS:
        pl = prod.lower()
        for gp in gauntlet_products:
            assert pl != gp and gp not in pl and pl not in gp, f"leakage detected: {pl!r} vs {gp!r}"

    kaln_rows = fetch_kaln_train(args.out_dir / "cache" / "kaln_train.jsonl")
    assert len(kaln_rows) >= 100, f"expected >=100 parsed KalnRangelov rows, got {len(kaln_rows)}"

    sft_rows: list[dict[str, Any]] = []
    dpo_pairs: list[dict[str, Any]] = []
    dpo_chosen_check: list[dict[str, Any]] = []
    dpo_rejected_check: list[dict[str, Any]] = []

    for idx in range(args.n_gen):
        brand, product, audience = DISJOINT_DOMAINS[idx % len(DISJOINT_DOMAINS)]
        pool = kaln_rows[idx % len(kaln_rows)] if idx % 2 == 0 else None
        ramp = RAMPS[idx % len(RAMPS)]
        mode = MODES[(idx // len(RAMPS)) % len(MODES)]
        font = FONTS[idx % len(FONTS)]
        accent = SAFE_ACCENTS[idx % len(SAFE_ACCENTS)]
        theme = {"ramp": ramp, "mode": mode, "accent_hex": accent, "font_pairing": font}
        hero_kind = "hero_split" if idx % 2 == 0 else "hero_editorial"
        # Systematically cycle through all 13 middle block kinds so every kind gets heavy coverage.
        k1 = MIDDLE_KINDS[idx % len(MIDDLE_KINDS)]
        k2 = MIDDLE_KINDS[(idx + 4) % len(MIDDLE_KINDS)]
        k3 = MIDDLE_KINDS[(idx + 8) % len(MIDDLE_KINDS)]
        middle = [k1, k2, k3]
        if idx % 3 == 0:
            k4 = MIDDLE_KINDS[(idx + 11) % len(MIDDLE_KINDS)]
            if k4 not in middle:
                middle.append(k4)
        required = ["nav_quiet", hero_kind] + middle + ["cta_band", "footer_minimal"]
        doc = build_site_doc(brand, product, audience, theme, middle, hero_kind, pool, rng, idx, revision=0)
        target_json = json.dumps(doc, ensure_ascii=False)
        prompt = (
            f"Prompt: Build a landing page for a {product} aimed at {audience}. "
            f"Brand: {brand}. Keep chrome quiet, avoid emojis and exclamation marks, and include structured proof.\n"
            f"Required blocks: {json.dumps(required)}\n"
            f"Theme target: {json.dumps(theme)}\n"
            "Return strict SiteDocument JSON only."
        )
        row = {
            "id": f"sf_train_gen_{idx:04d}",
            "mode": "generate",
            "source": "kaln_train_copy" if pool else "disjoint_domain",
            "system": SITEFORGE_GEN_SYSTEM,
            "prompt": prompt,
            "target_json": target_json,
            "required_blocks": required,
            "theme_target": theme,
        }
        sft_rows.append(row)
        if len(dpo_pairs) < args.n_dpo // 2:
            rej = corrupt_generate(target_json, rng)
            dpo_pairs.append({"id": f"sf_dpo_gen_{idx:04d}", "mode": "generate", "system": SITEFORGE_GEN_SYSTEM, "prompt": prompt, "chosen": target_json, "rejected": rej})
            dpo_chosen_check.append({"id": f"sf_dpo_gen_{idx:04d}", "mode": "generate", "target_json": target_json, "required_blocks": required})
            dpo_rejected_check.append({"id": f"sf_dpo_gen_{idx:04d}", "mode": "generate", "target_json": rej, "required_blocks": required})

    for idx in range(args.n_patch):
        pool = kaln_rows[idx % len(kaln_rows)] if idx % 3 == 0 else None
        base_doc, patch, target_id, instruction, op_kind = make_patch_pair(rng, idx, pool)
        target_json = json.dumps(patch, ensure_ascii=False)
        live_ids = [b["id"] for b in base_doc["blocks"]]
        if idx % 2 == 0:
            # Exact compact eval_baselines.py format
            prompt = (
                f"base_revision: {base_doc['revision']}\n"
                f"starting_live_ids: {json.dumps(live_ids)}\n"
                f"target_id: {target_id}\n"
                f"instruction: {instruction}\n"
                "Return strict DeltaLock PatchBatch JSON only."
            )
        else:
            # Context-rich document editing format
            summary_blocks = [{"id": b["id"], "kind": b["block"]["kind"]} for b in base_doc["blocks"]]
            prompt = (
                f"base_revision: {base_doc['revision']}\n"
                f"current_blocks: {json.dumps(summary_blocks)}\n"
                f"target_id: {target_id}\n"
                f"instruction: {instruction}\n"
                "Return strict DeltaLock PatchBatch JSON only."
            )
        row = {
            "id": f"sf_train_patch_{idx:04d}",
            "mode": "patch",
            "expected_op": op_kind,
            "system": SITEFORGE_PATCH_SYSTEM,
            "prompt": prompt,
            "target_json": target_json,
            "base_doc": base_doc,
        }
        sft_rows.append(row)
        if len(dpo_pairs) < args.n_dpo:
            rej = corrupt_patch(base_doc, target_json, rng)
            dpo_pairs.append({"id": f"sf_dpo_pat_{idx:04d}", "mode": "patch", "system": SITEFORGE_PATCH_SYSTEM, "prompt": prompt, "chosen": target_json, "rejected": rej})
            dpo_chosen_check.append({"id": f"sf_dpo_pat_{idx:04d}", "mode": "patch", "target_json": target_json, "base_doc": base_doc})
            dpo_rejected_check.append({"id": f"sf_dpo_pat_{idx:04d}", "mode": "patch", "target_json": rej, "base_doc": base_doc})

    def dump(name: str, items: list[dict[str, Any]]) -> None:
        with open(args.out_dir / name, "w", encoding="utf-8") as f:
            for it in items:
                f.write(json.dumps(it, ensure_ascii=False) + "\n")

    dump("siteforge_sft_candidates.jsonl", sft_rows)
    dump("siteforge_dpo_pairs.jsonl", dpo_pairs)
    dump("siteforge_dpo_chosen_check.jsonl", dpo_chosen_check)
    dump("siteforge_dpo_rejected_check.jsonl", dpo_rejected_check)
    meta = {
        "source_dataset": "KalnRangelov/landing-page-training-data",
        "source_license": "MIT",
        "source_split_used": "train_only",
        "parsed_source_rows": len(kaln_rows),
        "disjoint_domain_count": len(DISJOINT_DOMAINS),
        "gauntlet_overlap_count": 0,
        "candidate_sft_gen": args.n_gen,
        "candidate_sft_patch": args.n_patch,
        "dpo_pairs": len(dpo_pairs),
    }
    (args.out_dir / "siteforge_source_meta.json").write_text(json.dumps(meta, indent=2) + "\n", encoding="utf-8")
    print(f"[siteforge] wrote {len(sft_rows)} SFT candidates and {len(dpo_pairs)} DPO pairs -> {args.out_dir}")


if __name__ == "__main__":
    main()
