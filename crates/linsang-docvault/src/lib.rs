//! `linsang-docvault` — strict fixed-point document schemas, deterministic `DocVerifier`,
//! RLVR ground-truth scorer, and formula-safe CSV export.

pub mod export;
pub mod schema;
pub mod verifier;

use linsang_deltalock::DeltaLockError;
use thiserror::Error;

pub use export::{content_blake3, to_csv, to_json};
pub use schema::{
    parse_extracted_document, ContractSummaryRecord, ExtractedDocument, InvoiceRecord, LineItem,
    ReceiptRecord, MAX_DOC_JSON_BYTES, MAX_DOC_JSON_DEPTH,
};
pub use verifier::{
    is_valid_currency, is_valid_iso_date, score_against_ground_truth, verify_document, DocIssue,
    DocVerificationReport, EvalScore,
};

/// Errors returned by `linsang-docvault`.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum DocVaultError {
    #[error("invalid JSON: {0}")]
    InvalidJson(String),
    #[error("serialization error: {0}")]
    Serialization(String),
    #[error("deltalock validation error: {0}")]
    DeltaLock(#[from] DeltaLockError),
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_invoice() -> ExtractedDocument {
        ExtractedDocument::Invoice(InvoiceRecord {
            vendor_name: "Atlas Hosting SARL".into(),
            vendor_tax_id: Some("MA-4482019".into()),
            invoice_number: "INV-2026-0412".into(),
            invoice_date: "2026-12-01".into(),
            due_date: Some("2026-12-31".into()),
            currency: "USD".into(),
            line_items: vec![
                LineItem {
                    description: "Dedicated NVMe node".into(),
                    quantity_milli: 2000,
                    unit_price_cents: 4500,
                    line_total_cents: 9000,
                },
                LineItem {
                    description: "Backup storage (TB)".into(),
                    quantity_milli: 1500,
                    unit_price_cents: 1000,
                    line_total_cents: 1500,
                },
            ],
            subtotal_cents: 10500,
            tax_cents: 2100,
            discount_cents: 500,
            total_cents: 12100,
            payment_terms: Some("Net 30".into()),
        })
    }

    #[test]
    fn validates_invoice_receipt_contract_and_round_trips_json() {
        let inv = sample_invoice();
        let report = verify_document(&inv);
        assert!(report.passed, "{:?}", report.errors);
        assert!(report.math_consistent);
        assert!((report.score - 1.0).abs() < f32::EPSILON);

        let raw = to_json(&inv).expect("json");
        let parsed = parse_extracted_document(&raw).expect("parse");
        assert_eq!(parsed, inv);
        assert_ne!(content_blake3(&inv).unwrap(), [0u8; 32]);

        let rec = ExtractedDocument::Receipt(ReceiptRecord {
            merchant_name: "Cafe Rif".into(),
            receipt_date: "2026-11-18".into(),
            currency: "MAD".into(),
            items: vec![LineItem {
                description: "Espresso".into(),
                quantity_milli: 2000,
                unit_price_cents: 1800,
                line_total_cents: 3600,
            }],
            tax_cents: 360,
            tip_cents: 500,
            total_cents: 4460,
            payment_method: Some("Card".into()),
        });
        assert!(verify_document(&rec).passed);

        let con = ExtractedDocument::ContractSummary(ContractSummaryRecord {
            title: "Hardware Supply Agreement".into(),
            parties: vec!["Twarga AI Labs".into(), "Nordic Compute Ltd".into()],
            effective_date: "2026-01-01".into(),
            expiration_date: Some("2027-01-01".into()),
            currency: Some("EUR".into()),
            contract_value_cents: Some(25_000_000),
            auto_renew: true,
            governing_law: Some("France".into()),
            key_obligations: vec!["Deliver 4 racks within 30 days".into()],
        });
        assert!(verify_document(&con).passed);
    }

    #[test]
    fn rejects_duplicate_keys_bad_dates_and_math_mismatch() {
        let dup = r#"{"doc_type":"receipt","merchant_name":"A","merchant_name":"B","receipt_date":"2026-12-01","currency":"USD","items":[],"tax_cents":0,"tip_cents":0,"total_cents":0,"payment_method":null}"#;
        assert!(matches!(
            parse_extracted_document(dup),
            Err(DocVaultError::DeltaLock(_))
        ));

        assert!(is_valid_iso_date("2024-02-29"));
        assert!(!is_valid_iso_date("2025-02-29"));
        assert!(!is_valid_iso_date("1899-01-01"));
        assert!(is_valid_currency("MAD"));
        assert!(!is_valid_currency("XYZ"));

        let mut bad = sample_invoice();
        if let ExtractedDocument::Invoice(inv) = &mut bad {
            inv.due_date = Some("2026-11-01".into()); // precedes invoice_date
            inv.total_cents = 99999;
        }
        let report = verify_document(&bad);
        assert!(!report.passed);
        assert!(!report.math_consistent);
        assert!(report.errors.iter().any(|e| e.code == "date_order"));
        assert!(report.errors.iter().any(|e| e.code == "total_mismatch"));
    }

    #[test]
    fn scores_ground_truth_and_neutralizes_csv_formula_injection() {
        let expected = sample_invoice();
        let exact = score_against_ground_truth(&expected, &expected);
        assert!(exact.exact_type_match);
        assert!((exact.composite_score - 1.0).abs() < f32::EPSILON);

        let mut formula_inv = expected.clone();
        if let ExtractedDocument::Invoice(inv) = &mut formula_inv {
            inv.vendor_name = "=HYPERLINK(\"https://evil.example\")".into();
        }
        let partial = score_against_ground_truth(&formula_inv, &expected);
        assert!(partial.composite_score < 1.0 && partial.composite_score > 0.8);

        let csv = to_csv(&[formula_inv], true);
        assert!(csv.contains("\"'=HYPERLINK(") || csv.contains("'=HYPERLINK("));
        assert!(!csv.contains(",=HYPERLINK("));
    }
}
