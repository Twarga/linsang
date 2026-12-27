#!/usr/bin/env python3
"""Build open-source, Rust-verified DocVault SFT + DPO datasets (zero LLM API calls).

Specifically targets the Phase 2A raw LFM3-1.7B failure mode: receipts scored 0/60
because raw POS text (`2x Item  36.00`) omits unit price, requiring exact integer
`unit_price_cents = line_total_cents / qty` arithmetic.

Strictly disjoint vocabularies & invoice IDs from evals/docvault_gauntlet_200.jsonl.
"""

from __future__ import annotations

import argparse
import datetime as dt
import json
import random
from pathlib import Path
from typing import Any

REPO_ROOT = Path(__file__).resolve().parent.parent
SEED = 0x2026D0C1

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

# Strictly disjoint from tools/generate_eval_gauntlets.py!
VENDORS = [
    "BlueRidge Industrial Corp", "Casablanca Logistics SARL", "Fjord Telemetry AS",
    "Silverpine Packaging Ltd", "Vanguard Optics GmbH", "Redwood Supply Group",
    "Alpen Metalworks AG", "Sunbelt Energy Partners", "Danube Print Systems",
    "Iberia Marine Parts SL", "Pacific Lab Instruments", "Celtic Fiber Networks",
    "Savannah Timber LLC", "Kyoto Precision Co", "Baltic Cold Storage",
    "Andes Mining Services",
]
MERCHANTS = [
    "Bistro Medina", "Northgate Coffee Roasters", "Oakridge Hardware Supply",
    "Cornerstone Stationery", "MarketSquare Grocers", "HealthFirst Chemist",
    "RapidBind Copy Center", "Harborview Transit Booth", "Saffron Spice Deli",
    "Pinecone Bakery", "MetroFuel Convenience", "Sunburst Produce",
]
ITEMS = [
    "Industrial adhesive tape", "Shielded Ethernet spool", "Stainless fastener box",
    "Safety glove pair", "Laser toner cartridge", "Barcode label pack",
    "Lithium coin battery tray", "Silicone gasket ring", "Insulated wire stripper",
    "Precision caliper tool", "Polypropylene shipping tote", "Thermal paste tube",
    "Microfiber wipe roll", "Circuit breaker switch", "LED workbench lamp",
    "Cardboard mailer bundle", "Brass valve fitting", "Moisture barrier bag",
    "Notebook grid pad", "Ballpoint pen carton",
]
CURRENCIES = [
    "USD", "EUR", "GBP", "MAD", "CAD", "JPY", "CHF", "AUD",
    "NZD", "SEK", "NOK", "DKK", "AED", "SAR", "INR", "BRL",
]
LAWS = [
    "Switzerland", "Spain", "Netherlands", "Ireland", "New York, USA",
    "Singapore", "Japan", "Sweden", "Norway", "Portugal",
]
PAY_METHODS = ["Debit Card", "Credit Card", "Wire", "Cash", "Mobile Pay", "Check"]


def fmt_cents(cents: int) -> str:
    sign = "-" if cents < 0 else ""
    mag = abs(cents)
    return f"{sign}{mag // 100}.{mag % 100:02d}"


def check_optional_liquid_dataset() -> dict[str, Any]:
    # Gracefully check if pyarrow is present; keep stdlib-only execution clean.
    try:
        import pyarrow  # type: ignore  # noqa: F401
        return {"available": True, "source": "LiquidAI/structured-extraction", "note": "pyarrow installed"}
    except ImportError:
        return {
            "available": False,
            "source": "LiquidAI/structured-extraction",
            "note": "pyarrow not installed locally; generated multi-template fixed-point dataset directly",
        }


def make_invoice(idx: int, rng: random.Random) -> tuple[str, dict[str, Any]]:
    vendor = rng.choice(VENDORS)
    currency = rng.choice(CURRENCIES)
    is_credit = (idx % 18 == 0)
    is_tax_exempt = (idx % 7 == 0) or is_credit
    has_discount = (idx % 4 == 0) and not is_credit
    has_due = (idx % 5 != 0)
    has_tax_id = (idx % 3 != 0)
    has_terms = (idx % 3 == 0)

    inv_date = dt.date(2024, 1, 1) + dt.timedelta(days=rng.randint(0, 1000))
    due_date = (inv_date + dt.timedelta(days=rng.choice([10, 15, 30, 45, 60]))) if has_due else None
    inv_num = f"{'CNT' if is_credit else 'TRN'}-{2024 + (idx % 3)}-{10000 + idx}"

    n_items = rng.randint(1, 5)
    line_items = []
    subtotal = 0
    for _ in range(n_items):
        desc = rng.choice(ITEMS)
        qty_milli = rng.choice([250, 500, 500, 500, 750, 1000, 1250, 1500, 2000, 2500, 3000, 3500, 4000])
        if is_credit:
            qty_milli = -qty_milli
        unit_cents = rng.randint(200, 35000)
        prod = qty_milli * unit_cents
        sign = -1 if prod < 0 else 1
        line_total = int((prod + sign * 500) // 1000) if sign > 0 else -int((abs(prod) + 500) // 1000)
        subtotal += line_total
        line_items.append(
            {
                "description": desc,
                "quantity_milli": qty_milli,
                "unit_price_cents": unit_cents,
                "line_total_cents": line_total,
            }
        )
    tax_rate = 0 if is_tax_exempt else rng.choice([5, 7, 10, 15, 20])
    tax_cents = 0 if subtotal <= 0 or tax_rate == 0 else (subtotal * tax_rate + 50) // 100
    discount_cents = rng.randint(50, max(50, subtotal // 10)) if (has_discount and subtotal > 100) else 0
    total_cents = subtotal + tax_cents - discount_cents

    gt = {
        "doc_type": "invoice",
        "vendor_name": vendor,
        "vendor_tax_id": f"{currency[:2]}T-{300000 + idx}" if has_tax_id else None,
        "invoice_number": inv_num,
        "invoice_date": inv_date.isoformat(),
        "due_date": due_date.isoformat() if due_date else None,
        "currency": currency,
        "line_items": line_items,
        "subtotal_cents": subtotal,
        "tax_cents": tax_cents,
        "discount_cents": discount_cents,
        "total_cents": total_cents,
        "payment_terms": rng.choice(["Net 10", "Net 15", "Net 30", "Net 45", "Due on receipt"]) if has_terms else None,
    }
    style = idx % 4
    lines = []
    if style == 0:
        lines.append(f"  *** {'CREDIT NOTE' if is_credit else 'INVOICE'} ***   {vendor}")
        lines.append(f"No: {inv_num}   Date: {inv_date.isoformat()}" + (f"   Due: {due_date.isoformat()}" if due_date else ""))
        lines.append(f"TaxID: {gt['vendor_tax_id']}" if has_tax_id else "TaxID: [unlisted]")
        lines.append(f"Currency: {currency}")
        for li in line_items:
            lines.append(f"  - {li['description']}  qty={li['quantity_milli']/1000:.3f}  @{fmt_cents(li['unit_price_cents'])}  = {fmt_cents(li['line_total_cents'])}")
        lines.append(f"Subtotal: {fmt_cents(subtotal)}  Tax: {fmt_cents(tax_cents)}  Disc: {fmt_cents(discount_cents)}")
        lines.append(f"TOTAL DUE: {currency} {fmt_cents(total_cents)}")
    elif style == 1:
        lines.append(f"Vendor: {vendor} | {'Credit Memo' if is_credit else 'Billing Invoice'} {inv_num}")
        lines.append(f"Issued {inv_date.isoformat()}" + (f", Due {due_date.isoformat()}" if due_date else "") + f" ({currency})")
        if has_tax_id:
            lines.append(f"VAT/Tax ID: {gt['vendor_tax_id']}")
        for li in line_items:
            lines.append(f"{li['description']} | {li['quantity_milli']/1000:.3f} x {fmt_cents(li['unit_price_cents'])} = {fmt_cents(li['line_total_cents'])}")
        lines.append(f"Net: {fmt_cents(subtotal)} | Tax: {fmt_cents(tax_cents)} | Discount: {fmt_cents(discount_cents)} | Grand Total: {fmt_cents(total_cents)}")
    elif style == 2:
        lines.append(f"{vendor}\nREF {inv_num} {'CREDIT' if is_credit else 'INV'}\nDATE={inv_date.isoformat()}")
        if due_date:
            lines.append(f"DUE={due_date.isoformat()}")
        if has_tax_id:
            lines.append(f"TAX_ID={gt['vendor_tax_id']}")
        lines.append(f"CUR={currency}")
        for li in line_items:
            lines.append(f"* {li['description']}: qty {li['quantity_milli']/1000:.3f} at {fmt_cents(li['unit_price_cents'])} each -> {fmt_cents(li['line_total_cents'])}")
        lines.append(f"SUB={fmt_cents(subtotal)} TAX={fmt_cents(tax_cents)} DISC={fmt_cents(discount_cents)} TOTAL={fmt_cents(total_cents)}")
    else:
        lines.append(f"{'CREDIT NOTE' if is_credit else 'TAX INVOICE'} #{inv_num} FROM {vendor}")
        lines.append(f"Invoice Date: {inv_date.isoformat()}" + (f" | Payment Due: {due_date.isoformat()}" if due_date else ""))
        lines.append(f"Tax Registration: {gt['vendor_tax_id'] if has_tax_id else 'N/A'} | Currency: {currency}")
        for li in line_items:
            lines.append(f"  {li['quantity_milli']/1000:.3f} units  {li['description']}  unit {fmt_cents(li['unit_price_cents'])}  total {fmt_cents(li['line_total_cents'])}")
        lines.append(f"Subtotal {fmt_cents(subtotal)} + Tax {fmt_cents(tax_cents)} - Discount {fmt_cents(discount_cents)} = {currency} {fmt_cents(total_cents)}")
    if has_terms:
        lines.append(f"Terms: {gt['payment_terms']}")
    return "\n".join(lines), gt


def make_receipt(idx: int, rng: random.Random) -> tuple[str, dict[str, Any]]:
    merchant = rng.choice(MERCHANTS)
    currency = rng.choice(CURRENCIES)
    r_date = dt.date(2024, 1, 1) + dt.timedelta(days=rng.randint(0, 1000))
    n_items = rng.randint(1, 5)
    items = []
    subtotal = 0
    for _ in range(n_items):
        desc = rng.choice(ITEMS)
        qty_milli = rng.choice([1000, 2000, 3000, 4000, 5000])
        unit_cents = rng.randint(100, 8500)
        # Integer exact multiplication so line_total_cents / qty_milli is always exact!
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
    tax_cents = (subtotal * rng.choice([0, 5, 7, 8, 10, 15, 20]) + 50) // 100
    tip_cents = rng.choice([0, 0, 100, 150, 250, 300, 500, 750])
    total_cents = subtotal + tax_cents + tip_cents
    method = rng.choice(PAY_METHODS) if idx % 4 != 0 else None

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
    # 75% POS format omitting unit price (directly targets Phase 2A's 0/60 receipt baseline failure!).
    omit_unit_price = (idx % 4 != 3)
    lines = []
    style = idx % 3
    if omit_unit_price:
        if style == 0:
            lines.append(f"{merchant} :: POS RECEIPT #{2000 + idx}")
            lines.append(f"DT {r_date.isoformat()} ({currency})")
            for li in items:
                lines.append(f"{li['quantity_milli']//1000}x {li['description']}  {fmt_cents(li['line_total_cents'])}")
            lines.append(f"TAX {fmt_cents(tax_cents)}  TIP {fmt_cents(tip_cents)}  AMT {fmt_cents(total_cents)}")
        elif style == 1:
            lines.append(f"{merchant} - Register {1 + (idx % 5)}")
            lines.append(f"Date: {r_date.isoformat()}  Curr: {currency}")
            for li in items:
                lines.append(f"  {li['quantity_milli']//1000} x {li['description']}    {fmt_cents(li['line_total_cents'])}")
            lines.append(f"Tax: {fmt_cents(tax_cents)} | Tip: {fmt_cents(tip_cents)} | TOTAL: {fmt_cents(total_cents)}")
        else:
            lines.append(f"*** {merchant} ***")
            lines.append(f"{r_date.isoformat()} | {currency}")
            for li in items:
                lines.append(f"{li['description']} ({li['quantity_milli']//1000})  {fmt_cents(li['line_total_cents'])}")
            lines.append(f"Sales Tax {fmt_cents(tax_cents)}  Gratuity {fmt_cents(tip_cents)}  Paid {fmt_cents(total_cents)}")
    else:
        lines.append(f"{merchant} :: RECEIPT #{2000 + idx}")
        lines.append(f"Date: {r_date.isoformat()} ({currency})")
        for li in items:
            lines.append(f"{li['quantity_milli']//1000}x {li['description']} @ {fmt_cents(li['unit_price_cents'])} = {fmt_cents(li['line_total_cents'])}")
        lines.append(f"Tax: {fmt_cents(tax_cents)}  Tip: {fmt_cents(tip_cents)}  Total: {fmt_cents(total_cents)}")
    if method:
        lines.append(f"PAID BY: {method}")
    return "\n".join(lines), gt


def make_contract(idx: int, rng: random.Random) -> tuple[str, dict[str, Any]]:
    party_a = rng.choice(["Northstar Research Lab", "Crescent Systems Ltd", "Boreal Civic Group", "Harbor Labs Inc"])
    party_b = rng.choice(VENDORS)
    eff = dt.date(2024, 1, 1) + dt.timedelta(days=rng.randint(0, 900))
    has_exp = (idx % 5 != 0)
    exp = (eff + dt.timedelta(days=rng.choice([90, 180, 365, 545, 730]))) if has_exp else None
    has_val = (idx % 4 != 0)
    currency = rng.choice(CURRENCIES) if has_val else None
    val_cents = rng.randint(2500, 750000) * 100 if has_val else None
    auto_renew = (idx % 2 == 0)
    law = rng.choice(LAWS) if (idx % 3 != 0) else None
    obligations = [
        f"Provide quarterly status summary within {3 + (idx % 12)} business days",
        f"Retain technical documentation securely for {1 + (idx % 5)} years",
    ]
    if idx % 3 == 0:
        obligations.append(f"Respond to priority support notices within {4 + (idx % 20)} hours")
    parties = [party_a, party_b]
    if idx % 6 == 0:
        parties.append(rng.choice(MERCHANTS))
    title = f"{rng.choice(['Service Agreement', 'Supply Contract', 'Maintenance MSA', 'Data Processing Deed'])} #{2024 + (idx % 3)}-{idx:03d}"
    gt = {
        "doc_type": "contract_summary",
        "title": title,
        "parties": parties,
        "effective_date": eff.isoformat(),
        "expiration_date": exp.isoformat() if exp else None,
        "currency": currency,
        "contract_value_cents": val_cents,
        "auto_renew": auto_renew,
        "governing_law": law,
        "key_obligations": obligations,
    }
    if idx % 2 == 0:
        lines = [
            title,
            "Between " + ", ".join(parties),
            f"Effective: {eff.isoformat()}" + (f" | Expires: {exp.isoformat()}" if exp else " | Open-ended"),
            f"Value: {currency} {fmt_cents(val_cents)}" if (has_val and val_cents is not None) else "Value: Unspecified",
            f"Auto-renew: {'Yes' if auto_renew else 'No'}",
            f"Governing law: {law}" if law else "Governing law: Not specified",
            "Obligations: " + "; ".join(obligations),
        ]
    else:
        lines = [
            f"AGREEMENT: {title}",
            "PARTIES: " + " / ".join(parties),
            f"START DATE: {eff.isoformat()}",
            f"END DATE: {exp.isoformat() if exp else 'None'}",
            f"AMOUNT: {currency} {fmt_cents(val_cents)}" if (has_val and val_cents is not None) else "AMOUNT: Not stated",
            f"AUTO RENEWAL: {'true' if auto_renew else 'false'}",
            f"LAW: {law if law else 'Unspecified'}",
        ]
        for ob in obligations:
            lines.append(f"- {ob}")
    return "\n".join(lines), gt


def corrupt_doc(gt: dict[str, Any], rng: random.Random) -> str:
    bad = json.loads(json.dumps(gt))
    raw = json.dumps(gt, ensure_ascii=False)
    if gt["doc_type"] == "invoice":
        frac_items = [it for it in bad["line_items"] if 0 < it["quantity_milli"] < 1000]
        if frac_items and rng.random() < 0.50:
            # Mirror exact Loop 1 bug: extracting qty=0.500 as 5000 instead of 500!
            frac_items[0]["quantity_milli"] *= 10
            return json.dumps(bad, ensure_ascii=False)
    if gt["doc_type"] == "receipt" and any(it["quantity_milli"] >= 2000 for it in bad["items"]):
        r = rng.random()
        if r < 0.50:
            # Mirror exact Phase 2A bug: copying line_total_cents into unit_price_cents!
            for it in bad["items"]:
                if it["quantity_milli"] >= 2000:
                    it["unit_price_cents"] = it["line_total_cents"]
                    break
            return json.dumps(bad, ensure_ascii=False)
        if r < 0.80:
            # Mirror exact Loop 1 POS division error: off-by-small-cents unit price!
            for it in bad["items"]:
                if it["quantity_milli"] >= 2000:
                    delta = rng.choice([-10, -3, -2, 2, 3, 10])
                    it["unit_price_cents"] = max(1, it["unit_price_cents"] + delta)
                    break
            return json.dumps(bad, ensure_ascii=False)
    mode = rng.randint(0, 4)
    if mode == 0:
        # Duplicate JSON key
        return raw.replace('"currency":', '"currency": "USD", "currency":', 1)
    if mode == 1:
        # Invalid leap-year date
        key = {"invoice": "invoice_date", "receipt": "receipt_date", "contract_summary": "effective_date"}[gt["doc_type"]]
        bad[key] = "2025-02-29"
        return json.dumps(bad, ensure_ascii=False)
    if mode == 2:
        if gt["doc_type"] in ("invoice", "receipt"):
            bad["total_cents"] += 150
        else:
            bad["contract_value_cents"] = -500
        return json.dumps(bad, ensure_ascii=False)
    if mode == 3:
        if gt["doc_type"] == "invoice" and bad["line_items"]:
            bad["line_items"][0]["quantity_milli"] = 2  # wrong milli-unit scale
        elif gt["doc_type"] == "receipt" and bad["items"]:
            bad["items"][0]["quantity_milli"] = 2
        else:
            bad["parties"] = [bad["parties"][0]]  # < 2 parties
        return json.dumps(bad, ensure_ascii=False)
    if gt["doc_type"] in ("invoice", "receipt"):
        bad["currency"] = "XYZ"
    else:
        bad["key_obligations"] = []
    return json.dumps(bad, ensure_ascii=False)


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("--out-dir", type=Path, default=Path("out/phase2b_data"))
    ap.add_argument("--n-inv", type=int, default=1050)
    ap.add_argument("--n-rec", type=int, default=950)
    ap.add_argument("--n-con", type=int, default=600)
    ap.add_argument("--n-dpo", type=int, default=450)
    args = ap.parse_args()

    rng = random.Random(SEED)
    args.out_dir.mkdir(parents=True, exist_ok=True)

    # Load locked gauntlet texts and invoice numbers for strict zero-overlap check.
    eval_raws: set[str] = set()
    eval_inv_nums: set[str] = set()
    with open(REPO_ROOT / "evals" / "docvault_gauntlet_200.jsonl", "r", encoding="utf-8") as f:
        for line in f:
            row = json.loads(line)
            eval_raws.add(row["raw_text"].strip())
            if row["doc_type"] == "invoice":
                eval_inv_nums.add(row["ground_truth"]["invoice_number"])

    sft_rows: list[dict[str, Any]] = []
    dpo_pairs: list[dict[str, Any]] = []
    dpo_chosen_check: list[dict[str, Any]] = []
    dpo_rejected_check: list[dict[str, Any]] = []
    pos_omitted = 0

    for i in range(1, args.n_inv + 1):
        raw_text, gt = make_invoice(i, rng)
        assert raw_text.strip() not in eval_raws
        assert gt["invoice_number"] not in eval_inv_nums
        prompt = f"Extract this invoice into strict JSON matching the schema:\n\n{raw_text}"
        target_json = json.dumps(gt, ensure_ascii=False)
        sft_rows.append({"id": f"dv_tr_inv_{i:04d}", "doc_type": "invoice", "system": DOCVAULT_SYSTEM, "prompt": prompt, "target_json": target_json})
        if len(dpo_pairs) < 180 and i % 5 == 0:
            rej = corrupt_doc(gt, rng)
            dpo_pairs.append({"id": f"dv_dpo_inv_{i:04d}", "doc_type": "invoice", "system": DOCVAULT_SYSTEM, "prompt": prompt, "chosen": target_json, "rejected": rej})
            dpo_chosen_check.append({"id": f"dv_dpo_inv_{i:04d}", "doc_type": "invoice", "target_json": target_json})
            dpo_rejected_check.append({"id": f"dv_dpo_inv_{i:04d}", "doc_type": "invoice", "target_json": rej})

    for i in range(1, args.n_rec + 1):
        raw_text, gt = make_receipt(i, rng)
        if i % 4 != 3:
            pos_omitted += 1
        assert raw_text.strip() not in eval_raws
        prompt = f"Extract this receipt into strict JSON matching the schema:\n\n{raw_text}"
        target_json = json.dumps(gt, ensure_ascii=False)
        sft_rows.append({"id": f"dv_tr_rec_{i:04d}", "doc_type": "receipt", "system": DOCVAULT_SYSTEM, "prompt": prompt, "target_json": target_json})
        if len(dpo_pairs) < 380 and i % 4 == 0:
            rej = corrupt_doc(gt, rng)
            dpo_pairs.append({"id": f"dv_dpo_rec_{i:04d}", "doc_type": "receipt", "system": DOCVAULT_SYSTEM, "prompt": prompt, "chosen": target_json, "rejected": rej})
            dpo_chosen_check.append({"id": f"dv_dpo_rec_{i:04d}", "doc_type": "receipt", "target_json": target_json})
            dpo_rejected_check.append({"id": f"dv_dpo_rec_{i:04d}", "doc_type": "receipt", "target_json": rej})

    for i in range(1, args.n_con + 1):
        raw_text, gt = make_contract(i, rng)
        assert raw_text.strip() not in eval_raws
        prompt = f"Extract this contract_summary into strict JSON matching the schema:\n\n{raw_text}"
        target_json = json.dumps(gt, ensure_ascii=False)
        sft_rows.append({"id": f"dv_tr_con_{i:04d}", "doc_type": "contract_summary", "system": DOCVAULT_SYSTEM, "prompt": prompt, "target_json": target_json})
        if len(dpo_pairs) < args.n_dpo and i % 7 == 0:
            rej = corrupt_doc(gt, rng)
            dpo_pairs.append({"id": f"dv_dpo_con_{i:04d}", "doc_type": "contract_summary", "system": DOCVAULT_SYSTEM, "prompt": prompt, "chosen": target_json, "rejected": rej})
            dpo_chosen_check.append({"id": f"dv_dpo_con_{i:04d}", "doc_type": "contract_summary", "target_json": target_json})
            dpo_rejected_check.append({"id": f"dv_dpo_con_{i:04d}", "doc_type": "contract_summary", "target_json": rej})

    def dump(name: str, items: list[dict[str, Any]]) -> None:
        with open(args.out_dir / name, "w", encoding="utf-8") as f:
            for it in items:
                f.write(json.dumps(it, ensure_ascii=False) + "\n")

    dump("docvault_sft_candidates.jsonl", sft_rows)
    dump("docvault_dpo_pairs.jsonl", dpo_pairs)
    dump("docvault_dpo_chosen_check.jsonl", dpo_chosen_check)
    dump("docvault_dpo_rejected_check.jsonl", dpo_rejected_check)
    meta = {
        "seed": hex(SEED),
        "optional_liquid_dataset": check_optional_liquid_dataset(),
        "candidate_invoices": args.n_inv,
        "candidate_receipts": args.n_rec,
        "receipts_unit_price_omitted_pos": pos_omitted,
        "receipts_unit_price_omitted_ratio": round(pos_omitted / args.n_rec, 4),
        "candidate_contracts": args.n_con,
        "dpo_pairs": len(dpo_pairs),
        "gauntlet_raw_overlap": 0,
        "gauntlet_invoice_number_overlap": 0,
    }
    (args.out_dir / "docvault_source_meta.json").write_text(json.dumps(meta, indent=2) + "\n", encoding="utf-8")
    print(f"[docvault] wrote {len(sft_rows)} SFT candidates ({pos_omitted}/{args.n_rec} POS unit-price-omitted) and {len(dpo_pairs)} DPO pairs -> {args.out_dir}")


if __name__ == "__main__":
    main()
