//! RFC-4180 CSV export (with formula-injection neutralization), pretty JSON, and BLAKE3 digest.

use std::fmt::Write as _;

use crate::schema::ExtractedDocument;
use crate::DocVaultError;

fn csv_escape_field(raw: &str, sanitize_formulas: bool) -> String {
    let mut value = raw.to_string();
    if sanitize_formulas
        && value
            .chars()
            .next()
            .is_some_and(|ch| matches!(ch, '=' | '+' | '-' | '@' | '\t' | '\r'))
    {
        value.insert(0, '\'');
    }
    if value.contains([',', '"', '\n', '\r']) {
        let escaped = value.replace('"', "\"\"");
        format!("\"{escaped}\"")
    } else {
        value
    }
}

/// Export extracted documents to RFC-4180 CSV, neutralizing spreadsheet formula
/// prefixes (`=`, `+`, `-`, `@`, `\t`, `\r`) when `sanitize_formulas` is `true`.
pub fn to_csv(docs: &[ExtractedDocument], sanitize_formulas: bool) -> String {
    let mut out = String::from(
        "doc_type,party,reference,date,due_or_expiry,currency,subtotal_cents,tax_cents,discount_or_tip_cents,total_cents,item_count\n",
    );
    for doc in docs {
        let cols: [String; 11] = match doc {
            ExtractedDocument::Invoice(inv) => [
                "invoice".into(),
                csv_escape_field(&inv.vendor_name, sanitize_formulas),
                csv_escape_field(&inv.invoice_number, sanitize_formulas),
                csv_escape_field(&inv.invoice_date, sanitize_formulas),
                csv_escape_field(inv.due_date.as_deref().unwrap_or(""), sanitize_formulas),
                csv_escape_field(&inv.currency, sanitize_formulas),
                inv.subtotal_cents.to_string(),
                inv.tax_cents.to_string(),
                inv.discount_cents.to_string(),
                inv.total_cents.to_string(),
                inv.line_items.len().to_string(),
            ],
            ExtractedDocument::Receipt(rec) => {
                let subtotal: i128 = rec.items.iter().map(|i| i128::from(i.line_total_cents)).sum();
                [
                    "receipt".into(),
                    csv_escape_field(&rec.merchant_name, sanitize_formulas),
                    csv_escape_field(rec.payment_method.as_deref().unwrap_or(""), sanitize_formulas),
                    csv_escape_field(&rec.receipt_date, sanitize_formulas),
                    String::new(),
                    csv_escape_field(&rec.currency, sanitize_formulas),
                    subtotal.to_string(),
                    rec.tax_cents.to_string(),
                    rec.tip_cents.to_string(),
                    rec.total_cents.to_string(),
                    rec.items.len().to_string(),
                ]
            }
            ExtractedDocument::ContractSummary(c) => [
                "contract_summary".into(),
                csv_escape_field(&c.parties.join(" | "), sanitize_formulas),
                csv_escape_field(&c.title, sanitize_formulas),
                csv_escape_field(&c.effective_date, sanitize_formulas),
                csv_escape_field(c.expiration_date.as_deref().unwrap_or(""), sanitize_formulas),
                csv_escape_field(c.currency.as_deref().unwrap_or(""), sanitize_formulas),
                String::new(),
                String::new(),
                String::new(),
                c.contract_value_cents.map(|v| v.to_string()).unwrap_or_default(),
                c.key_obligations.len().to_string(),
            ],
        };
        let _ = writeln!(out, "{}", cols.join(","));
    }
    out
}

/// Serialize an [`ExtractedDocument`] to pretty JSON.
pub fn to_json(doc: &ExtractedDocument) -> Result<String, DocVaultError> {
    serde_json::to_string_pretty(doc).map_err(|e| DocVaultError::Serialization(e.to_string()))
}

/// Compute a deterministic BLAKE3 digest over canonical serialized bytes.
pub fn content_blake3(doc: &ExtractedDocument) -> Result<[u8; 32], DocVaultError> {
    let bytes = serde_json::to_vec(doc).map_err(|e| DocVaultError::Serialization(e.to_string()))?;
    Ok(*blake3::hash(&bytes).as_bytes())
}
