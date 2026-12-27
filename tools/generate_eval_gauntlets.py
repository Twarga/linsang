#!/usr/bin/env python3
"""Generate and verify locked deterministic Phase 1 evaluation gauntlets for Linsang.

Zero external dependencies (Python 3 stdlib only), zero LLM calls, deterministic seed.
"""

from __future__ import annotations

import argparse
import datetime as dt
import hashlib
import json
import random
import sys
from pathlib import Path
from typing import Any

SEED = 0x20261227


def sha256_bytes(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def fmt_cents(cents: int) -> str:
    sign = "-" if cents < 0 else ""
    mag = abs(cents)
    return f"{sign}{mag // 100}.{mag % 100:02d}"


def build_siteforge_gauntlet(rng: random.Random) -> list[dict[str, Any]]:
    industries = [
        ("offline CAD viewer", "architects", "graphite", "dark", "#4F8EF7", "technical"),
        ("sourdough bakery guide", "home bakers", "warm", "light", "#B84A24", "editorial"),
        ("marine weather logger", "sailors", "ink", "dark", "#3BA89A", "technical"),
        ("acoustic studio timer", "mixing engineers", "graphite", "dark", "#D9643A", "technical"),
        ("local ledger app", "solo accountants", "warm", "light", "#2D6A4F", "warm_human"),
        ("botanical seed archive", "gardeners", "warm", "light", "#3E6B48", "editorial"),
        ("battery telemetry CLI", "firmware teams", "ink", "dark", "#D99B26", "technical"),
        ("independent bookshop", "local readers", "warm", "light", "#9B3D2C", "editorial"),
        ("cycling route planner", "commuters", "graphite", "light", "#1E6091", "warm_human"),
        ("ceramic kiln logbook", "potters", "warm", "dark", "#D9643A", "warm_human"),
        ("podcast chapter tool", "producers", "graphite", "dark", "#C86D51", "bold_craft"),
        ("municipal water monitor", "civil engineers", "ink", "light", "#0F5C8C", "technical"),
        ("coffee roastery ledger", "roasters", "warm", "dark", "#D08446", "editorial"),
        ("chess endgame trainer", "club players", "graphite", "light", "#345995", "editorial"),
        ("solar inverter dashboard", "installers", "ink", "dark", "#E09F3E", "technical"),
        ("wildlife audio catalog", "biologists", "warm", "dark", "#5B9A68", "warm_human"),
        ("vinyl pressing tracker", "indie labels", "graphite", "dark", "#D9643A", "bold_craft"),
        ("clinic intake tablet", "nurses", "ink", "light", "#1B6B73", "warm_human"),
        ("drone flight logbook", "surveyors", "graphite", "dark", "#4C956C", "technical"),
        ("textile weave planner", "weavers", "warm", "light", "#8B4513", "editorial"),
        ("cold-chain sensor hub", "food logistics", "ink", "light", "#1D4E89", "technical"),
        ("jazz transcription deck", "musicians", "warm", "dark", "#D99B26", "editorial"),
        ("lab pipette tracker", "chemists", "graphite", "light", "#2B59C3", "technical"),
        ("beekeeper yard journal", "apiarists", "warm", "light", "#A66A14", "warm_human"),
        ("satellite pass notifier", "amateur radio", "ink", "dark", "#58A6FF", "technical"),
        ("woodshop cutlist maker", "cabinetmakers", "warm", "dark", "#C97A40", "bold_craft"),
        ("museum audio guide", "curators", "warm", "light", "#6D4C41", "editorial"),
        ("freight dock scheduler", "warehouse leads", "graphite", "light", "#1E5F74", "technical"),
        ("field geology notebook", "survey teams", "warm", "light", "#5F6F52", "warm_human"),
        ("open-source font foundry", "type designers", "graphite", "dark", "#D9643A", "bold_craft"),
    ]
    tasks: list[dict[str, Any]] = []
    for idx, (product, audience, ramp, mode, accent, font) in enumerate(industries, start=1):
        hero_kind = "hero_split" if idx % 2 == 1 else "hero_editorial"
        required = ["nav_quiet", hero_kind, "feature_asymmetric" if idx % 2 == 1 else "feature_grid", "cta_band", "footer_minimal"]
        if idx % 3 == 0:
            required.insert(3, "benchmark_table")
        elif idx % 3 == 1:
            required.insert(3, "workflow_steps")
        else:
            required.insert(3, "pricing_tiers")
        tasks.append(
            {
                "id": f"sf_gen_{idx:02d}",
                "mode": "generate",
                "prompt": f"Build a landing page for a {product} aimed at {audience}. Keep chrome quiet, avoid emojis and exclamation marks, and include structured proof.",
                "theme_target": {
                    "ramp": ramp,
                    "mode": mode,
                    "accent_hex": accent,
                    "font_pairing": font,
                },
                "required_blocks": required,
                "constraints": {
                    "min_verifier_score": 1.0,
                    "wcag_contrast_min": 4.5,
                    "max_hero_headline_chars": 85,
                },
            }
        )

    edit_templates = [
        ("update", "blk_hero_01", "Shorten the hero headline to under 48 characters while preserving the product focus."),
        ("update", "blk_cta_01", "Change the primary CTA label to 'Download v1.0' and point it to '#blk_bench_01'."),
        ("insert_after", "blk_hero_01", "Insert a metric_strip with 4 concise local-runtime benchmarks directly after the hero."),
        ("insert_after", "blk_arch_01", "Insert a code_showcase block demonstrating a single DeltaLock update batch."),
        ("remove", "blk_logos_01", "Remove the logo_bar section without altering any other section ID."),
        ("move", "blk_faq_01", "Move the faq_accordion directly above the cta_band."),
        ("update", "blk_nav_01", "Rename the third nav link to 'Docs' and keep the header quiet."),
        ("update", "blk_bench_01", "Add a footnote clarifying CPU-only measurement conditions."),
        ("insert_after", "blk_grid_01", "Insert a comparison_split block comparing naked 1.7B output against Linsang 1.7B."),
        ("update", "blk_footer_01", "Update the footer copyright line to 'MIT OR Apache-2.0'."),
    ]
    for idx in range(20):
        op_type, target_id, instruction = edit_templates[idx % len(edit_templates)]
        base_rev = rng.randint(0, 8)
        tasks.append(
            {
                "id": f"sf_edit_{idx + 1:02d}",
                "mode": "patch",
                "base_revision": base_rev,
                "target_id": target_id,
                "expected_op": op_type,
                "instruction": instruction,
                "starting_live_ids": [
                    "blk_nav_01",
                    "blk_hero_01",
                    "blk_logos_01",
                    "blk_grid_01",
                    "blk_arch_01",
                    "blk_bench_01",
                    "blk_faq_01",
                    "blk_cta_01",
                    "blk_footer_01",
                ],
                "constraints": {
                    "must_reject_stale_revision": True,
                    "must_reject_duplicate_keys": True,
                    "must_preserve_untouched_ids": True,
                    "post_patch_verifier_pass": True,
                },
            }
        )
    return tasks


def build_docvault_gauntlet(rng: random.Random) -> list[dict[str, Any]]:
    vendors = [
        "Atlas Hosting SARL",
        "Nordic Compute Ltd",
        "Cedar Freight Co",
        "Maghreb Optics SA",
        "Kestrel Cloud GmbH",
        "Harbor Tooling Inc",
        "Boreal Paper Mill",
        "Solstice Labs LLC",
        "Meridian Lab Supply",
        "Foundry Electronics",
    ]
    merchants = [
        "Cafe Rif",
        "Central Station Bakery",
        "Harbor Hardware",
        "Atlas Bookshop",
        "Greenleaf Grocer",
        "City Pharmacy",
        "QuickCopy Print Shop",
        "Metro Transit Kiosk",
    ]
    item_catalog = [
        "Dedicated NVMe node",
        "Backup storage TB",
        "Thermal paper roll",
        "Calibration service",
        "USB-C power adapter",
        "Fiber patch cable",
        "Field inspection kit",
        "Archival binder pack",
        "Sensor probe module",
        "Rack rail bracket",
    ]
    currencies = ["USD", "EUR", "GBP", "MAD", "CAD", "JPY"]
    laws = ["France", "Morocco", "England and Wales", "Delaware, USA", "Germany", "Ontario, Canada"]
    pay_methods = ["Card", "Cash", "Bank Transfer", "NFC"]
    records: list[dict[str, Any]] = []

    # 100 Invoices (including fractional quantities, discounts, tax exemptions, credit notes, missing optionals)
    for i in range(1, 101):
        vendor = vendors[i % len(vendors)]
        currency = currencies[i % len(currencies)]
        is_credit = i % 20 == 0
        is_tax_exempt = i % 7 == 0 or is_credit
        has_discount = i % 4 == 0 and not is_credit
        has_due = i % 5 != 0
        has_tax_id = i % 3 != 0
        has_terms = i % 3 == 0

        inv_date = dt.date(2026, 1, 1) + dt.timedelta(days=rng.randint(0, 320))
        due_date = (inv_date + dt.timedelta(days=rng.choice([15, 30, 45]))) if has_due else None
        inv_num = f"{'CN' if is_credit else 'INV'}-2026-{1000 + i}"

        n_items = rng.randint(1, 4)
        line_items: list[dict[str, Any]] = []
        subtotal = 0
        for j in range(n_items):
            desc = item_catalog[(i + j * 3) % len(item_catalog)]
            qty_milli = rng.choice([500, 1000, 1500, 2000, 2500, 3000, 4000])
            if is_credit:
                qty_milli = -qty_milli
            unit_cents = rng.randint(450, 25000)
            prod = qty_milli * unit_cents
            sign = -1 if prod < 0 else 1
            line_total = int((prod + sign * 500) / 1000)
            subtotal += line_total
            line_items.append(
                {
                    "description": desc,
                    "quantity_milli": qty_milli,
                    "unit_price_cents": unit_cents,
                    "line_total_cents": line_total,
                }
            )
        tax_cents = 0 if is_tax_exempt else (subtotal * rng.choice([5, 10, 20]) + 50) // 100
        discount_cents = rng.randint(100, max(100, subtotal // 10)) if has_discount else 0
        total_cents = subtotal + tax_cents - discount_cents

        gt = {
            "doc_type": "invoice",
            "vendor_name": vendor,
            "vendor_tax_id": f"{currency[:2]}-{200000 + i}" if has_tax_id else None,
            "invoice_number": inv_num,
            "invoice_date": inv_date.isoformat(),
            "due_date": due_date.isoformat() if due_date else None,
            "currency": currency,
            "line_items": line_items,
            "subtotal_cents": subtotal,
            "tax_cents": tax_cents,
            "discount_cents": discount_cents,
            "total_cents": total_cents,
            "payment_terms": rng.choice(["Net 15", "Net 30", "Due on receipt"]) if has_terms else None,
        }
        noisy_lines = [
            f"  *** {'CREDIT NOTE' if is_credit else 'INVOICE'} ***   {vendor}",
            f"No: {inv_num}   Date: {inv_date.isoformat()}" + (f"   Due: {due_date.isoformat()}" if due_date else ""),
            f"TaxID: {gt['vendor_tax_id']}" if has_tax_id else "TaxID: [unlisted]",
            f"Currency: {currency}",
        ]
        for li in line_items:
            noisy_lines.append(
                f"  - {li['description']}  qty={li['quantity_milli'] / 1000:.3f}  @{fmt_cents(li['unit_price_cents'])}  = {fmt_cents(li['line_total_cents'])}"
            )
        noisy_lines.append(f"Subtotal: {fmt_cents(subtotal)}  Tax: {fmt_cents(tax_cents)}  Disc: {fmt_cents(discount_cents)}")
        noisy_lines.append(f"TOTAL DUE: {currency} {fmt_cents(total_cents)}")
        if has_terms:
            noisy_lines.append(f"Terms: {gt['payment_terms']}")
        records.append({"id": f"dv_inv_{i:03d}", "doc_type": "invoice", "raw_text": "\n".join(noisy_lines), "ground_truth": gt})

    # 60 Receipts
    for i in range(1, 61):
        merchant = merchants[i % len(merchants)]
        currency = currencies[i % len(currencies)]
        r_date = dt.date(2026, 2, 1) + dt.timedelta(days=rng.randint(0, 290))
        n_items = rng.randint(1, 4)
        items: list[dict[str, Any]] = []
        subtotal = 0
        for j in range(n_items):
            desc = item_catalog[(i * 2 + j) % len(item_catalog)]
            qty_milli = rng.choice([1000, 2000, 3000])
            unit_cents = rng.randint(150, 4500)
            line_total = (qty_milli * unit_cents + 500) // 1000
            subtotal += line_total
            items.append(
                {
                    "description": desc,
                    "quantity_milli": qty_milli,
                    "unit_price_cents": unit_cents,
                    "line_total_cents": line_total,
                }
            )
        tax_cents = (subtotal * rng.choice([0, 7, 10, 20]) + 50) // 100
        tip_cents = rng.choice([0, 150, 300, 500])
        total_cents = subtotal + tax_cents + tip_cents
        method = pay_methods[i % len(pay_methods)] if i % 4 != 0 else None
        gt = {
            "doc_type": "receipt",
            "merchant_name": merchant,
            "receipt_date": r_date.isoformat(),
            "currency": currency,
            "items": items,
            "tax_cents": tax_cents,
            "tip_cents": tip_cents,
            "total_cents": total_cents,
            "payment_method": method,
        }
        noisy_lines = [f"{merchant} :: POS RECEIPT #{500 + i}", f"DT {r_date.isoformat()} ({currency})"]
        for li in items:
            noisy_lines.append(f"{li['quantity_milli'] // 1000}x {li['description']}  {fmt_cents(li['line_total_cents'])}")
        noisy_lines.append(f"TAX {fmt_cents(tax_cents)}  TIP {fmt_cents(tip_cents)}  AMT {fmt_cents(total_cents)}")
        if method:
            noisy_lines.append(f"PAID BY: {method}")
        records.append({"id": f"dv_rec_{i:03d}", "doc_type": "receipt", "raw_text": "\n".join(noisy_lines), "ground_truth": gt})

    # 40 Contract Summaries
    for i in range(1, 41):
        party_a = "Twarga AI Labs"
        party_b = vendors[i % len(vendors)]
        eff = dt.date(2026, 1, 1) + dt.timedelta(days=rng.randint(0, 200))
        has_exp = i % 5 != 0
        exp = (eff + dt.timedelta(days=rng.choice([180, 365, 730]))) if has_exp else None
        has_val = i % 4 != 0
        currency = currencies[i % len(currencies)] if has_val else None
        val_cents = rng.randint(5000, 500000) * 100 if has_val else None
        auto_renew = i % 2 == 0
        law = laws[i % len(laws)] if i % 3 != 0 else None
        obligations = [
            f"Deliver monthly service report within {5 + (i % 10)} business days",
            f"Maintain confidentiality of technical artifacts for {2 + (i % 3)} years",
        ]
        gt = {
            "doc_type": "contract_summary",
            "title": f"Master Services Agreement #{2026}-{i:02d}",
            "parties": [party_a, party_b],
            "effective_date": eff.isoformat(),
            "expiration_date": exp.isoformat() if exp else None,
            "currency": currency,
            "contract_value_cents": val_cents,
            "auto_renew": auto_renew,
            "governing_law": law,
            "key_obligations": obligations,
        }
        noisy_lines = [
            gt["title"],
            f"Between {party_a} and {party_b}",
            f"Effective: {eff.isoformat()}" + (f" | Expires: {exp.isoformat()}" if exp else " | Open-ended"),
            f"Value: {currency} {fmt_cents(val_cents)}" if has_val and val_cents is not None else "Value: Unspecified",
            f"Auto-renew: {'Yes' if auto_renew else 'No'}",
            f"Governing law: {law}" if law else "Governing law: Not specified",
            "Obligations: " + "; ".join(obligations),
        ]
        records.append({"id": f"dv_con_{i:03d}", "doc_type": "contract_summary", "raw_text": "\n".join(noisy_lines), "ground_truth": gt})

    return records


def build_humanvoice_protocol() -> dict[str, Any]:
    return {
        "protocol_version": 1,
        "dataset": "poseljacob/tweet-human-vs-ai-v5",
        "split_rule": {
            "method": "sha256_author_id_rank",
            "salt": "linsang-humanvoice-v1-2026",
            "holdout_unseen_authors": 327,
            "zero_author_overlap_enforced": True,
        },
        "metrics": {
            "humanpulse_detector": ["auroc", "f1", "ece_calibration"],
            "humanvoice_writer": [
                "blind_humanpulse_win_rate_vs_raw_lfm3",
                "distinct_2_ngram_diversity",
                "max_train_5gram_overlap_ratio",
            ],
        },
        "pass_gates": {
            "humanpulse_min_auroc": 0.90,
            "humanpulse_min_f1": 0.85,
            "humanvoice_min_win_rate_vs_raw": 0.70,
            "max_train_5gram_overlap_ratio": 0.05,
        },
    }


def write_jsonl(path: Path, rows: list[dict[str, Any]]) -> bytes:
    content = "\n".join(json.dumps(r, sort_keys=True) for r in rows) + "\n"
    data = content.encode("utf-8")
    path.write_bytes(data)
    return data


def generate(evals_dir: Path) -> None:
    evals_dir.mkdir(parents=True, exist_ok=True)
    rng = random.Random(SEED)

    sf_rows = build_siteforge_gauntlet(rng)
    dv_rows = build_docvault_gauntlet(rng)
    hv_proto = build_humanvoice_protocol()

    sf_bytes = write_jsonl(evals_dir / "siteforge_gauntlet_50.jsonl", sf_rows)
    dv_bytes = write_jsonl(evals_dir / "docvault_gauntlet_200.jsonl", dv_rows)
    hv_bytes = (json.dumps(hv_proto, indent=2, sort_keys=True) + "\n").encode("utf-8")
    (evals_dir / "humanvoice_protocol.json").write_bytes(hv_bytes)

    manifest = {
        "seed": hex(SEED),
        "files": {
            "siteforge_gauntlet_50.jsonl": {
                "count": len(sf_rows),
                "sha256": sha256_bytes(sf_bytes),
                "bytes": len(sf_bytes),
            },
            "docvault_gauntlet_200.jsonl": {
                "count": len(dv_rows),
                "sha256": sha256_bytes(dv_bytes),
                "bytes": len(dv_bytes),
            },
            "humanvoice_protocol.json": {
                "holdout_unseen_authors": hv_proto["split_rule"]["holdout_unseen_authors"],
                "sha256": sha256_bytes(hv_bytes),
                "bytes": len(hv_bytes),
            },
        },
    }
    (evals_dir / "GAUNTLET_MANIFEST.json").write_text(
        json.dumps(manifest, indent=2, sort_keys=True) + "\n", encoding="utf-8"
    )
    print(f"Generated locked gauntlets in {evals_dir} (siteforge={len(sf_rows)}, docvault={len(dv_rows)})")


def verify(evals_dir: Path) -> int:
    manifest_path = evals_dir / "GAUNTLET_MANIFEST.json"
    if not manifest_path.exists():
        print(f"ERROR: missing {manifest_path}", file=sys.stderr)
        return 1
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    for name, info in manifest["files"].items():
        path = evals_dir / name
        if not path.exists():
            print(f"ERROR: missing {path}", file=sys.stderr)
            return 1
        actual = sha256_bytes(path.read_bytes())
        if actual != info["sha256"]:
            print(f"ERROR: digest drift in {name}: expected {info['sha256']}, got {actual}", file=sys.stderr)
            return 1
        if "count" in info:
            lines = [ln for ln in path.read_text(encoding="utf-8").splitlines() if ln.strip()]
            if len(lines) != info["count"]:
                print(f"ERROR: count drift in {name}: expected {info['count']}, got {len(lines)}", file=sys.stderr)
                return 1
    print("OK: all locked evaluation gauntlets match GAUNTLET_MANIFEST.json")
    return 0


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--verify", action="store_true")
    parser.add_argument(
        "--out",
        type=Path,
        default=Path(__file__).resolve().parent.parent / "evals",
    )
    args = parser.parse_args()
    if args.verify:
        return verify(args.out)
    generate(args.out)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
