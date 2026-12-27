//! Typed catalog of all 18 responsive `unslop`-crafted `SiteForge` blocks
//! plus transactional conversion to/from [`linsang_deltalock::TrackedDocument`].

use linsang_deltalock::{validate_node_id, DocNode, PatchLimits, SchemaCache, TrackedDocument};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::theme::SiteTheme;
use crate::SiteForgeError;

/// All 18 supported block kinds in `SiteForge` v1.0.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BlockKind {
    NavQuiet,
    HeroSplit,
    HeroEditorial,
    MetricStrip,
    LogoBar,
    FeatureAsymmetric,
    FeatureGrid,
    ArchitectureDiagram,
    BenchmarkTable,
    CodeShowcase,
    WorkflowSteps,
    ComparisonSplit,
    TestimonialQuote,
    PricingTiers,
    FaqAccordion,
    CtaBand,
    ChangelogFeed,
    FooterMinimal,
}

impl BlockKind {
    pub const ALL: [BlockKind; 18] = [
        Self::NavQuiet,
        Self::HeroSplit,
        Self::HeroEditorial,
        Self::MetricStrip,
        Self::LogoBar,
        Self::FeatureAsymmetric,
        Self::FeatureGrid,
        Self::ArchitectureDiagram,
        Self::BenchmarkTable,
        Self::CodeShowcase,
        Self::WorkflowSteps,
        Self::ComparisonSplit,
        Self::TestimonialQuote,
        Self::PricingTiers,
        Self::FaqAccordion,
        Self::CtaBand,
        Self::ChangelogFeed,
        Self::FooterMinimal,
    ];

    pub const ALL_NAMES: [&'static str; 18] = [
        "nav_quiet",
        "hero_split",
        "hero_editorial",
        "metric_strip",
        "logo_bar",
        "feature_asymmetric",
        "feature_grid",
        "architecture_diagram",
        "benchmark_table",
        "code_showcase",
        "workflow_steps",
        "comparison_split",
        "testimonial_quote",
        "pricing_tiers",
        "faq_accordion",
        "cta_band",
        "changelog_feed",
        "footer_minimal",
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::NavQuiet => "nav_quiet",
            Self::HeroSplit => "hero_split",
            Self::HeroEditorial => "hero_editorial",
            Self::MetricStrip => "metric_strip",
            Self::LogoBar => "logo_bar",
            Self::FeatureAsymmetric => "feature_asymmetric",
            Self::FeatureGrid => "feature_grid",
            Self::ArchitectureDiagram => "architecture_diagram",
            Self::BenchmarkTable => "benchmark_table",
            Self::CodeShowcase => "code_showcase",
            Self::WorkflowSteps => "workflow_steps",
            Self::ComparisonSplit => "comparison_split",
            Self::TestimonialQuote => "testimonial_quote",
            Self::PricingTiers => "pricing_tiers",
            Self::FaqAccordion => "faq_accordion",
            Self::CtaBand => "cta_band",
            Self::ChangelogFeed => "changelog_feed",
            Self::FooterMinimal => "footer_minimal",
        }
    }
}

/// Simple validated link/button descriptor.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NavLink {
    pub label: String,
    pub href: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MetricItem {
    pub label: String,
    pub value: String,
    pub comparison: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FeatureItem {
    pub title: String,
    pub body: String,
    pub icon: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DiagramNode {
    pub title: String,
    pub meta: String,
    pub detail: String,
    pub highlight: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BenchmarkRow {
    pub model: String,
    pub values: Vec<String>,
    pub highlight: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StepItem {
    pub number: String,
    pub title: String,
    pub body: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PricingPlan {
    pub name: String,
    pub price: String,
    pub period: String,
    pub description: String,
    pub features: Vec<String>,
    pub cta: NavLink,
    pub featured: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FaqItem {
    pub question: String,
    pub answer: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChangelogEntry {
    pub date: String,
    pub version: String,
    pub summary: String,
}

/// Strictly typed payload for each of the 18 `SiteForge` blocks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum BlockSpec {
    NavQuiet {
        brand: String,
        links: Vec<NavLink>,
        action: Option<NavLink>,
    },
    HeroSplit {
        eyebrow: String,
        headline: String,
        subhead: String,
        primary_cta: NavLink,
        secondary_cta: Option<NavLink>,
        preview_title: String,
        preview_lines: Vec<String>,
        preview_metrics: Vec<MetricItem>,
    },
    HeroEditorial {
        eyebrow: String,
        headline: String,
        subhead: String,
        primary_cta: NavLink,
        secondary_cta: Option<NavLink>,
        caption: String,
    },
    MetricStrip {
        items: Vec<MetricItem>,
    },
    LogoBar {
        caption: String,
        names: Vec<String>,
    },
    FeatureAsymmetric {
        title: String,
        lead: String,
        primary: FeatureItem,
        supporting: Vec<FeatureItem>,
    },
    FeatureGrid {
        title: String,
        subhead: String,
        items: Vec<FeatureItem>,
    },
    ArchitectureDiagram {
        title: String,
        subhead: String,
        nodes: Vec<DiagramNode>,
        caption: String,
    },
    BenchmarkTable {
        title: String,
        subhead: String,
        columns: Vec<String>,
        rows: Vec<BenchmarkRow>,
        footnote: String,
    },
    CodeShowcase {
        title: String,
        body: String,
        filename: String,
        language: String,
        code: String,
    },
    WorkflowSteps {
        title: String,
        subhead: String,
        steps: Vec<StepItem>,
    },
    ComparisonSplit {
        title: String,
        left_label: String,
        left_points: Vec<String>,
        right_label: String,
        right_points: Vec<String>,
    },
    TestimonialQuote {
        quote: String,
        author: String,
        role: String,
    },
    PricingTiers {
        title: String,
        subhead: String,
        plans: Vec<PricingPlan>,
    },
    FaqAccordion {
        title: String,
        items: Vec<FaqItem>,
    },
    CtaBand {
        headline: String,
        body: String,
        primary_cta: NavLink,
        secondary_cta: Option<NavLink>,
    },
    ChangelogFeed {
        title: String,
        entries: Vec<ChangelogEntry>,
    },
    FooterMinimal {
        brand: String,
        note: String,
        links: Vec<NavLink>,
        copyright: String,
    },
}

impl BlockSpec {
    pub fn kind(&self) -> BlockKind {
        match self {
            Self::NavQuiet { .. } => BlockKind::NavQuiet,
            Self::HeroSplit { .. } => BlockKind::HeroSplit,
            Self::HeroEditorial { .. } => BlockKind::HeroEditorial,
            Self::MetricStrip { .. } => BlockKind::MetricStrip,
            Self::LogoBar { .. } => BlockKind::LogoBar,
            Self::FeatureAsymmetric { .. } => BlockKind::FeatureAsymmetric,
            Self::FeatureGrid { .. } => BlockKind::FeatureGrid,
            Self::ArchitectureDiagram { .. } => BlockKind::ArchitectureDiagram,
            Self::BenchmarkTable { .. } => BlockKind::BenchmarkTable,
            Self::CodeShowcase { .. } => BlockKind::CodeShowcase,
            Self::WorkflowSteps { .. } => BlockKind::WorkflowSteps,
            Self::ComparisonSplit { .. } => BlockKind::ComparisonSplit,
            Self::TestimonialQuote { .. } => BlockKind::TestimonialQuote,
            Self::PricingTiers { .. } => BlockKind::PricingTiers,
            Self::FaqAccordion { .. } => BlockKind::FaqAccordion,
            Self::CtaBand { .. } => BlockKind::CtaBand,
            Self::ChangelogFeed { .. } => BlockKind::ChangelogFeed,
            Self::FooterMinimal { .. } => BlockKind::FooterMinimal,
        }
    }
}

/// One stable-ID section inside a [`SiteDocument`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SiteBlock {
    pub id: String,
    pub block: BlockSpec,
}

/// Complete revisioned landing-page document ready for `DeltaLock` edits and HTML export.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SiteDocument {
    pub schema_version: u32,
    pub revision: u64,
    pub lang: String,
    pub page_title: String,
    pub meta_description: String,
    pub theme: SiteTheme,
    pub blocks: Vec<SiteBlock>,
}

impl SiteDocument {
    /// Convert this typed document into a [`TrackedDocument`] for `DeltaLock` patching.
    pub fn to_tracked_document(&self) -> Result<TrackedDocument, SiteForgeError> {
        let mut nodes = Vec::with_capacity(self.blocks.len());
        for site_block in &self.blocks {
            validate_node_id(&site_block.id)?;
            let mut val = serde_json::to_value(&site_block.block)
                .map_err(|e| SiteForgeError::Serialization(e.to_string()))?;
            let obj = val
                .as_object_mut()
                .ok_or_else(|| SiteForgeError::Serialization("block must serialize to object".into()))?;
            obj.remove("kind");
            nodes.push(DocNode {
                id: site_block.id.clone(),
                kind: site_block.block.kind().as_str().to_string(),
                props: obj.clone(),
            });
        }
        let mut meta = Map::new();
        meta.insert("lang".into(), Value::String(self.lang.clone()));
        meta.insert("page_title".into(), Value::String(self.page_title.clone()));
        meta.insert(
            "meta_description".into(),
            Value::String(self.meta_description.clone()),
        );
        meta.insert(
            "theme".into(),
            serde_json::to_value(&self.theme)
                .map_err(|e| SiteForgeError::Serialization(e.to_string()))?,
        );
        Ok(TrackedDocument {
            schema_version: self.schema_version,
            revision: self.revision,
            nodes,
            meta,
        })
    }

    /// Parse a [`TrackedDocument`] back into a strictly typed [`SiteDocument`].
    pub fn from_tracked_document(doc: &TrackedDocument) -> Result<Self, SiteForgeError> {
        let lang = doc
            .meta
            .get("lang")
            .and_then(Value::as_str)
            .ok_or_else(|| SiteForgeError::InvalidBlock("missing meta.lang".into()))?
            .to_string();
        let page_title = doc
            .meta
            .get("page_title")
            .and_then(Value::as_str)
            .ok_or_else(|| SiteForgeError::InvalidBlock("missing meta.page_title".into()))?
            .to_string();
        let meta_description = doc
            .meta
            .get("meta_description")
            .and_then(Value::as_str)
            .ok_or_else(|| SiteForgeError::InvalidBlock("missing meta.meta_description".into()))?
            .to_string();
        let theme_val = doc
            .meta
            .get("theme")
            .ok_or_else(|| SiteForgeError::InvalidBlock("missing meta.theme".into()))?;
        let theme: SiteTheme = serde_json::from_value(theme_val.clone())
            .map_err(|e| SiteForgeError::InvalidTheme(e.to_string()))?;

        let mut blocks = Vec::with_capacity(doc.nodes.len());
        for node in &doc.nodes {
            validate_node_id(&node.id)?;
            let mut obj = node.props.clone();
            obj.insert("kind".into(), Value::String(node.kind.clone()));
            let spec: BlockSpec = serde_json::from_value(Value::Object(obj))
                .map_err(|e| SiteForgeError::InvalidBlock(format!("{}: {e}", node.id)))?;
            blocks.push(SiteBlock {
                id: node.id.clone(),
                block: spec,
            });
        }
        Ok(Self {
            schema_version: doc.schema_version,
            revision: doc.revision,
            lang,
            page_title,
            meta_description,
            theme,
            blocks,
        })
    }

    /// Apply a raw `DeltaLock` JSON patch transactionally; rolls back completely on any error.
    pub fn apply_patch_json(
        &self,
        raw_json: &str,
        cache: Option<&mut SchemaCache>,
    ) -> Result<Self, SiteForgeError> {
        let tracked = self.to_tracked_document()?;
        if let Some(schema_cache) = cache {
            let tok_hash = *blake3::hash(b"lfm3-128k-siteforge-v1").as_bytes();
            let _ = schema_cache.get_or_compile(&tracked, tok_hash, &BlockKind::ALL_NAMES, 16)?;
        }
        let next_tracked = tracked.apply_batch_json(raw_json, &PatchLimits::default())?;
        Self::from_tracked_document(&next_tracked)
    }
}
