//! Strict fixed-point document schemas for `DocVault` extraction lenses.
//!
//! All monetary amounts use integer cents (`*_cents: i64`) and quantities use
//! milli-units (`quantity_milli: i64`, e.g., `1.5` = `1500`) to eliminate floating-point
//! rounding discrepancies during deterministic verification.

use linsang_deltalock::validate_no_duplicate_keys;
use serde::{Deserialize, Serialize};

use crate::DocVaultError;

/// Hard maximum raw JSON payload size accepted by [`parse_extracted_document`].
pub const MAX_DOC_JSON_BYTES: usize = 256 * 1024;
/// Hard maximum JSON nesting depth accepted by [`parse_extracted_document`].
pub const MAX_DOC_JSON_DEPTH: usize = 32;

/// One structured line item using exact integer fixed-point math.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LineItem {
    pub description: String,
    pub quantity_milli: i64,
    pub unit_price_cents: i64,
    pub line_total_cents: i64,
}

/// Extracted invoice record.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InvoiceRecord {
    pub vendor_name: String,
    pub vendor_tax_id: Option<String>,
    pub invoice_number: String,
    pub invoice_date: String,
    pub due_date: Option<String>,
    pub currency: String,
    pub line_items: Vec<LineItem>,
    pub subtotal_cents: i64,
    pub tax_cents: i64,
    pub discount_cents: i64,
    pub total_cents: i64,
    pub payment_terms: Option<String>,
}

/// Extracted receipt record.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReceiptRecord {
    pub merchant_name: String,
    pub receipt_date: String,
    pub currency: String,
    pub items: Vec<LineItem>,
    pub tax_cents: i64,
    pub tip_cents: i64,
    pub total_cents: i64,
    pub payment_method: Option<String>,
}

/// Extracted contract summary record.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ContractSummaryRecord {
    pub title: String,
    pub parties: Vec<String>,
    pub effective_date: String,
    pub expiration_date: Option<String>,
    pub currency: Option<String>,
    pub contract_value_cents: Option<i64>,
    pub auto_renew: bool,
    pub governing_law: Option<String>,
    pub key_obligations: Vec<String>,
}

/// Tagged union of all structured document types supported by `DocVault`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "doc_type", rename_all = "snake_case", deny_unknown_fields)]
pub enum ExtractedDocument {
    Invoice(InvoiceRecord),
    Receipt(ReceiptRecord),
    ContractSummary(ContractSummaryRecord),
}

impl ExtractedDocument {
    pub fn doc_type(&self) -> &'static str {
        match self {
            Self::Invoice(_) => "invoice",
            Self::Receipt(_) => "receipt",
            Self::ContractSummary(_) => "contract_summary",
        }
    }
}

/// Strictly parse raw JSON into an [`ExtractedDocument`], rejecting duplicate
/// object keys, oversized payloads, excessive nesting, and unknown fields.
pub fn parse_extracted_document(raw_json: &str) -> Result<ExtractedDocument, DocVaultError> {
    validate_no_duplicate_keys(raw_json, MAX_DOC_JSON_DEPTH, MAX_DOC_JSON_BYTES)?;
    serde_json::from_str(raw_json).map_err(|e| DocVaultError::InvalidJson(e.to_string()))
}
