//! Standalone adapter defaults. A mounted grammar takes precedence.
use serde_json::{json, Value};

pub fn docvault() -> Value {
    let text = json!({"type":"string"});
    let optional = json!({"type":["string","null"]});
    let amount = json!({"type":"integer"});
    let lines = json!({
      "type":"array","items":{
        "type":"object","additionalProperties":false,
        "properties":{"description":text,"quantity_milli":amount,
                      "unit_price_cents":amount,"line_total_cents":amount},
        "required":["description","quantity_milli","unit_price_cents","line_total_cents"]
      }
    });
    let strings = json!({"type":"array","items":text});
    json!({"anyOf":[
    {
      "type":"object","additionalProperties":false,
      "properties":{
        "doc_type":{"const":"invoice"},"vendor_name":text,"vendor_tax_id":optional,
        "invoice_number":text,"invoice_date":text,"due_date":optional,"currency":text,
        "line_items":lines,"subtotal_cents":amount,"tax_cents":amount,
        "discount_cents":amount,"total_cents":amount,"payment_terms":optional
      },
      "required":["doc_type","vendor_name","invoice_number","invoice_date","currency",
                  "line_items","subtotal_cents","tax_cents","discount_cents","total_cents"]
    },
    {
      "type":"object","additionalProperties":false,
      "properties":{
        "doc_type":{"const":"receipt"},"merchant_name":text,"receipt_date":text,
        "currency":text,"items":lines,"tax_cents":amount,"tip_cents":amount,
        "total_cents":amount,"payment_method":optional
      },
      "required":["doc_type","merchant_name","receipt_date","currency","items",
                  "tax_cents","tip_cents","total_cents"]
    },
    {
      "type":"object","additionalProperties":false,
      "properties":{
        "doc_type":{"const":"contract_summary"},"title":text,"parties":strings,
        "effective_date":text,"expiration_date":optional,"currency":optional,
        "contract_value_cents":{"type":["integer","null"]},"auto_renew":{"type":"boolean"},
        "governing_law":optional,"key_obligations":strings
      },
      "required":["doc_type","title","parties","effective_date","auto_renew","key_obligations"]
    }
    ]})
}

pub fn siteforge() -> Value {
    let text = json!({"type":"string"});
    json!({
      "type":"object","additionalProperties":false,
      "properties":{
        "schema_version":{"const":1},"revision":{"const":0},"lang":text,
        "page_title":text,"meta_description":text,
        "theme":{
          "type":"object","additionalProperties":false,
          "properties":{"ramp":text,"mode":text,"accent_hex":text,"font_pairing":text},
          "required":["ramp","mode","accent_hex","font_pairing"]
        },
        "blocks":{"type":"array","items":{
          "type":"object","additionalProperties":false,
          "properties":{"id":text,"block":{
            "type":"object","properties":{"kind":{"enum":linsang_siteforge::BlockKind::ALL_NAMES}},
            "required":["kind"]
          }},
          "required":["id","block"]
        }}
      },
      "required":["schema_version","revision","lang","page_title","meta_description","theme","blocks"]
    })
}
