export type LensId = 'siteforge' | 'docvault' | 'humanvoice' | 'knowledge';
export type ThemeMode = 'dark' | 'light';

export interface DecodeTelemetry {
  prompt_tokens: number;
  generated_tokens: number;
  forced_tokens: number;
  decode_calls: number;
  tokenjump_pct: number;
  ttft_ms: number;
  total_ms: number;
  tok_per_sec: number;
  prefix_freeze_hit: boolean;
}

export interface AutoGearProfile {
  logical_cores: number;
  threads: number;
  total_mib: number;
  available_mib: number;
  avx2: boolean;
  avx512: boolean;
  neon: boolean;
  gpu: string | null;
  n_gpu_layers: number;
  reasoning: boolean;
  dflash2_enabled: boolean;
}

export interface TelemetryResponse {
  rss_mib: number;
  hwm_mib: number;
  autogear: AutoGearProfile;
  active_packs: string[];
  last_decode: DecodeTelemetry | null;
  switch_ms: number;
}

export interface RouteResponse {
  label: string;
  index: number;
  confidence: number;
  probabilities: number[];
}

export interface SiteDocument {
  schema_version: number;
  revision: number;
  lang: string;
  page_title: string;
  meta_description: string;
  theme: {
    ramp: string;
    mode: string;
    accent_hex: string;
    font_pairing: string;
  };
  blocks: Array<{ id: string; block: Record<string, unknown> }>;
}

export interface SiteForgeResponse {
  document: SiteDocument;
  html: string;
  score: number;
}

export interface InvoiceLine {
  description: string;
  quantity_milli: number;
  unit_price_cents: number;
  line_total_cents: number;
}

export interface InvoiceDoc {
  doc_type: 'invoice';
  vendor_name: string;
  vendor_tax_id: string | null;
  invoice_number: string;
  invoice_date: string;
  due_date: string | null;
  currency: string;
  line_items: InvoiceLine[];
  subtotal_cents: number;
  tax_cents: number;
  discount_cents: number;
  total_cents: number;
  payment_terms: string | null;
}

export interface ReceiptDoc {
  doc_type: 'receipt';
  merchant_name: string;
  receipt_date: string;
  currency: string;
  items: InvoiceLine[];
  tax_cents: number;
  tip_cents: number;
  total_cents: number;
  payment_method: string | null;
}

export interface ContractDoc {
  doc_type: 'contract_summary';
  title: string;
  parties: string[];
  effective_date: string;
  expiration_date: string | null;
  currency: string | null;
  contract_value_cents: number | null;
  auto_renew: boolean;
  governing_law: string | null;
  key_obligations: string[];
}

export type ExtractedDocument = InvoiceDoc | ReceiptDoc | ContractDoc;

export interface EvidenceCard {
  article_id?: string;
  section_title?: string;
  section?: string;
  text: string;
  score?: number;
  tokens?: number;
}

export interface KbQueryResponse {
  query?: string;
  rendered: string;
  token_count: number;
  token_budget: number;
  cards?: EvidenceCard[];
  hits?: EvidenceCard[];
}

export interface HumanVoiceResponse {
  text: string;
}

export interface RevisionEntry {
  revision: number;
  label: string;
  score: number;
}

export interface CartridgeMeta {
  id: string;
  kind: string;
  size: string;
  lens?: LensId;
}
