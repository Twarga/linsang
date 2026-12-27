//! Deterministic `DocVerifier` (calendar, currency, exact `i128` fixed-point math)
//! and ground-truth evaluation scorer (also serves as Phase 2 RLVR reward).

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::schema::{ExtractedDocument, LineItem};

const ISO_4217_CURRENCIES: &[&str] = &[
    "USD", "EUR", "GBP", "MAD", "CAD", "JPY", "CHF", "AUD", "NZD", "SEK", "NOK", "DKK", "AED",
    "SAR", "INR", "BRL", "MXN", "CNY", "SGD", "HKD",
];

/// A single structured verification error.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DocIssue {
    pub code: String,
    pub field: String,
    pub message: String,
}

/// Verification report returned by [`verify_document`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DocVerificationReport {
    pub passed: bool,
    pub math_consistent: bool,
    pub score: f32,
    pub errors: Vec<DocIssue>,
}

/// Deterministic evaluation score comparing predicted vs ground-truth extraction.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EvalScore {
    pub exact_type_match: bool,
    pub field_accuracy: f32,
    pub line_item_f1: f32,
    pub math_consistent: bool,
    pub composite_score: f32,
}

fn push_issue(errors: &mut Vec<DocIssue>, code: &str, field: &str, msg: impl Into<String>) {
    errors.push(DocIssue {
        code: code.to_string(),
        field: field.to_string(),
        message: msg.into(),
    });
}

fn is_leap_year(year: u32) -> bool {
    (year.is_multiple_of(4) && !year.is_multiple_of(100)) || year.is_multiple_of(400)
}

/// Validate strict ISO-8601 date (`YYYY-MM-DD`, years `1900..=2100`, exact leap years).
pub fn is_valid_iso_date(s: &str) -> bool {
    let bytes = s.as_bytes();
    if bytes.len() != 10 || bytes[4] != b'-' || bytes[7] != b'-' {
        return false;
    }
    if !bytes[..4].iter().all(u8::is_ascii_digit)
        || !bytes[5..7].iter().all(u8::is_ascii_digit)
        || !bytes[8..10].iter().all(u8::is_ascii_digit)
    {
        return false;
    }
    let Ok(year) = s[..4].parse::<u32>() else {
        return false;
    };
    let Ok(month) = s[5..7].parse::<u32>() else {
        return false;
    };
    let Ok(day) = s[8..10].parse::<u32>() else {
        return false;
    };
    if !(1900..=2100).contains(&year) || !(1..=12).contains(&month) {
        return false;
    }
    let max_day = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if is_leap_year(year) => 29,
        2 => 28,
        _ => return false,
    };
    (1..=max_day).contains(&day)
}

/// Validate uppercase ISO-4217 currency code against our supported allowlist.
pub fn is_valid_currency(s: &str) -> bool {
    ISO_4217_CURRENCIES.contains(&s)
}

fn verify_line_items(items: &[LineItem], field_prefix: &str, errors: &mut Vec<DocIssue>) -> (i128, bool) {
    let mut sum: i128 = 0;
    let mut math_ok = true;
    for (idx, item) in items.iter().enumerate() {
        if item.description.trim().is_empty() {
            push_issue(
                errors,
                "empty_field",
                &format!("{field_prefix}[{idx}].description"),
                "line item description cannot be empty",
            );
        }
        let prod = i128::from(item.quantity_milli) * i128::from(item.unit_price_cents);
        let sign = if prod < 0 { -1i128 } else { 1i128 };
        let expected = (prod + sign * 500) / 1000;
        let diff = (expected - i128::from(item.line_total_cents)).abs();
        if diff > 1 {
            math_ok = false;
            push_issue(
                errors,
                "line_math_mismatch",
                &format!("{field_prefix}[{idx}].line_total_cents"),
                format!(
                    "expected ~{expected} cents ({} * {} / 1000), got {}",
                    item.quantity_milli, item.unit_price_cents, item.line_total_cents
                ),
            );
        }
        sum += i128::from(item.line_total_cents);
    }
    (sum, math_ok)
}

/// Deterministically verify dates, currency, required fields, and exact `i128` arithmetic.
pub fn verify_document(doc: &ExtractedDocument) -> DocVerificationReport {
    let mut errors = Vec::new();
    let mut math_consistent = true;

    match doc {
        ExtractedDocument::Invoice(inv) => {
            if inv.vendor_name.trim().is_empty() {
                push_issue(&mut errors, "empty_field", "vendor_name", "vendor_name is empty");
            }
            if inv.invoice_number.trim().is_empty() {
                push_issue(&mut errors, "empty_field", "invoice_number", "invoice_number is empty");
            }
            if !is_valid_iso_date(&inv.invoice_date) {
                push_issue(&mut errors, "invalid_date", "invoice_date", "invalid ISO date");
            }
            if let Some(due) = &inv.due_date {
                if !is_valid_iso_date(due) {
                    push_issue(&mut errors, "invalid_date", "due_date", "invalid ISO date");
                } else if is_valid_iso_date(&inv.invoice_date) && due.as_str() < inv.invoice_date.as_str() {
                    push_issue(&mut errors, "date_order", "due_date", "due_date precedes invoice_date");
                }
            }
            if !is_valid_currency(&inv.currency) {
                push_issue(&mut errors, "invalid_currency", "currency", "unsupported ISO-4217 currency");
            }
            if inv.line_items.is_empty() {
                push_issue(&mut errors, "empty_items", "line_items", "invoice requires >= 1 line item");
            }
            if inv.tax_cents < 0 {
                math_consistent = false;
                push_issue(&mut errors, "negative_tax", "tax_cents", "tax_cents must be >= 0");
            }
            if inv.discount_cents < 0 {
                math_consistent = false;
                push_issue(&mut errors, "negative_discount", "discount_cents", "discount_cents must be >= 0");
            }
            let (line_sum, lines_ok) = verify_line_items(&inv.line_items, "line_items", &mut errors);
            math_consistent &= lines_ok;
            if line_sum != i128::from(inv.subtotal_cents) {
                math_consistent = false;
                push_issue(
                    &mut errors,
                    "subtotal_mismatch",
                    "subtotal_cents",
                    format!("sum of line items ({line_sum}) != subtotal ({})", inv.subtotal_cents),
                );
            }
            let expected_total =
                i128::from(inv.subtotal_cents) + i128::from(inv.tax_cents) - i128::from(inv.discount_cents);
            if expected_total != i128::from(inv.total_cents) {
                math_consistent = false;
                push_issue(
                    &mut errors,
                    "total_mismatch",
                    "total_cents",
                    format!("subtotal + tax - discount ({expected_total}) != total ({})", inv.total_cents),
                );
            }
        }
        ExtractedDocument::Receipt(rec) => {
            if rec.merchant_name.trim().is_empty() {
                push_issue(&mut errors, "empty_field", "merchant_name", "merchant_name is empty");
            }
            if !is_valid_iso_date(&rec.receipt_date) {
                push_issue(&mut errors, "invalid_date", "receipt_date", "invalid ISO date");
            }
            if !is_valid_currency(&rec.currency) {
                push_issue(&mut errors, "invalid_currency", "currency", "unsupported ISO-4217 currency");
            }
            if rec.items.is_empty() {
                push_issue(&mut errors, "empty_items", "items", "receipt requires >= 1 item");
            }
            if rec.tax_cents < 0 {
                math_consistent = false;
                push_issue(&mut errors, "negative_tax", "tax_cents", "tax_cents must be >= 0");
            }
            if rec.tip_cents < 0 {
                math_consistent = false;
                push_issue(&mut errors, "negative_tip", "tip_cents", "tip_cents must be >= 0");
            }
            let (line_sum, lines_ok) = verify_line_items(&rec.items, "items", &mut errors);
            math_consistent &= lines_ok;
            let expected_total = line_sum + i128::from(rec.tax_cents) + i128::from(rec.tip_cents);
            if expected_total != i128::from(rec.total_cents) {
                math_consistent = false;
                push_issue(
                    &mut errors,
                    "total_mismatch",
                    "total_cents",
                    format!("items + tax + tip ({expected_total}) != total ({})", rec.total_cents),
                );
            }
        }
        ExtractedDocument::ContractSummary(c) => {
            if c.title.trim().is_empty() {
                push_issue(&mut errors, "empty_field", "title", "contract title is empty");
            }
            if c.parties.len() < 2 || c.parties.iter().any(|p| p.trim().is_empty()) {
                push_issue(&mut errors, "invalid_parties", "parties", "contract requires >= 2 non-empty parties");
            }
            if !is_valid_iso_date(&c.effective_date) {
                push_issue(&mut errors, "invalid_date", "effective_date", "invalid ISO date");
            }
            if let Some(exp) = &c.expiration_date {
                if !is_valid_iso_date(exp) {
                    push_issue(&mut errors, "invalid_date", "expiration_date", "invalid ISO date");
                } else if is_valid_iso_date(&c.effective_date) && exp.as_str() < c.effective_date.as_str() {
                    push_issue(&mut errors, "date_order", "expiration_date", "expiration_date precedes effective_date");
                }
            }
            if let Some(curr) = &c.currency {
                if !is_valid_currency(curr) {
                    push_issue(&mut errors, "invalid_currency", "currency", "unsupported ISO-4217 currency");
                }
            }
            if let Some(val) = c.contract_value_cents {
                if val < 0 {
                    math_consistent = false;
                    push_issue(&mut errors, "negative_value", "contract_value_cents", "contract value must be >= 0");
                }
            }
            if c.key_obligations.is_empty() || c.key_obligations.iter().any(|o| o.trim().is_empty()) {
                push_issue(&mut errors, "empty_obligations", "key_obligations", "contract requires >= 1 non-empty obligation");
            }
        }
    }

    let passed = errors.is_empty();
    let score = (1.0 - (errors.len() as f32) * 0.2).clamp(0.0, 1.0);
    DocVerificationReport {
        passed,
        math_consistent,
        score,
        errors,
    }
}

fn norm_str(s: &str) -> String {
    s.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_ascii_lowercase()
}

fn norm_opt_str(opt: &Option<String>) -> Option<String> {
    opt.as_deref().map(norm_str)
}

fn line_item_key(item: &LineItem) -> (String, i64, i64, i64) {
    (
        norm_str(&item.description),
        item.quantity_milli,
        item.unit_price_cents,
        item.line_total_cents,
    )
}

fn multiset_line_f1(pred: &[LineItem], exp: &[LineItem]) -> f32 {
    if pred.is_empty() && exp.is_empty() {
        return 1.0;
    }
    if pred.is_empty() || exp.is_empty() {
        return 0.0;
    }
    let mut counts: HashMap<(String, i64, i64, i64), usize> = HashMap::new();
    for item in exp {
        *counts.entry(line_item_key(item)).or_insert(0) += 1;
    }
    let mut matched = 0usize;
    for item in pred {
        if let Some(c) = counts.get_mut(&line_item_key(item)) {
            if *c > 0 {
                *c -= 1;
                matched += 1;
            }
        }
    }
    if matched == 0 {
        return 0.0;
    }
    (2.0 * matched as f32) / (pred.len() as f32 + exp.len() as f32)
}

fn multiset_str_f1(pred: &[String], exp: &[String]) -> f32 {
    if pred.is_empty() && exp.is_empty() {
        return 1.0;
    }
    if pred.is_empty() || exp.is_empty() {
        return 0.0;
    }
    let mut counts: HashMap<String, usize> = HashMap::new();
    for s in exp {
        *counts.entry(norm_str(s)).or_insert(0) += 1;
    }
    let mut matched = 0usize;
    for s in pred {
        if let Some(c) = counts.get_mut(&norm_str(s)) {
            if *c > 0 {
                *c -= 1;
                matched += 1;
            }
        }
    }
    if matched == 0 {
        return 0.0;
    }
    (2.0 * matched as f32) / (pred.len() as f32 + exp.len() as f32)
}

/// Score a predicted [`ExtractedDocument`] against ground truth deterministically.
pub fn score_against_ground_truth(
    predicted: &ExtractedDocument,
    expected: &ExtractedDocument,
) -> EvalScore {
    let math_consistent = verify_document(predicted).math_consistent;
    let exact_type_match = predicted.doc_type() == expected.doc_type();
    if !exact_type_match {
        return EvalScore {
            exact_type_match: false,
            field_accuracy: 0.0,
            line_item_f1: 0.0,
            math_consistent,
            composite_score: 0.0,
        };
    }

    let (field_accuracy, line_item_f1) = match (predicted, expected) {
        (ExtractedDocument::Invoice(p), ExtractedDocument::Invoice(e)) => {
            let checks = [
                norm_str(&p.vendor_name) == norm_str(&e.vendor_name),
                norm_opt_str(&p.vendor_tax_id) == norm_opt_str(&e.vendor_tax_id),
                norm_str(&p.invoice_number) == norm_str(&e.invoice_number),
                p.invoice_date == e.invoice_date,
                p.due_date == e.due_date,
                p.currency == e.currency,
                p.subtotal_cents == e.subtotal_cents,
                p.tax_cents == e.tax_cents,
                p.discount_cents == e.discount_cents,
                p.total_cents == e.total_cents,
                norm_opt_str(&p.payment_terms) == norm_opt_str(&e.payment_terms),
            ];
            let acc = checks.iter().filter(|&&ok| ok).count() as f32 / checks.len() as f32;
            (acc, multiset_line_f1(&p.line_items, &e.line_items))
        }
        (ExtractedDocument::Receipt(p), ExtractedDocument::Receipt(e)) => {
            let checks = [
                norm_str(&p.merchant_name) == norm_str(&e.merchant_name),
                p.receipt_date == e.receipt_date,
                p.currency == e.currency,
                p.tax_cents == e.tax_cents,
                p.tip_cents == e.tip_cents,
                p.total_cents == e.total_cents,
                norm_opt_str(&p.payment_method) == norm_opt_str(&e.payment_method),
            ];
            let acc = checks.iter().filter(|&&ok| ok).count() as f32 / checks.len() as f32;
            (acc, multiset_line_f1(&p.items, &e.items))
        }
        (ExtractedDocument::ContractSummary(p), ExtractedDocument::ContractSummary(e)) => {
            let checks = [
                norm_str(&p.title) == norm_str(&e.title),
                p.effective_date == e.effective_date,
                p.expiration_date == e.expiration_date,
                p.currency == e.currency,
                p.contract_value_cents == e.contract_value_cents,
                p.auto_renew == e.auto_renew,
                norm_opt_str(&p.governing_law) == norm_opt_str(&e.governing_law),
            ];
            let acc = checks.iter().filter(|&&ok| ok).count() as f32 / checks.len() as f32;
            let parties_f1 = multiset_str_f1(&p.parties, &e.parties);
            let oblig_f1 = multiset_str_f1(&p.key_obligations, &e.key_obligations);
            (acc, (parties_f1 + oblig_f1) * 0.5)
        }
        _ => (0.0, 0.0),
    };

    let math_bonus = if math_consistent { 1.0 } else { 0.0 };
    let composite_score = (0.45 * field_accuracy + 0.40 * line_item_f1 + 0.15 * math_bonus).clamp(0.0, 1.0);

    EvalScore {
        exact_type_match: true,
        field_accuracy,
        line_item_f1,
        math_consistent,
        composite_score,
    }
}
