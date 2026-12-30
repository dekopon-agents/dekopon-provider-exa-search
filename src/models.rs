// Exa OpenAPI 2.0.0 (https://exa.ai/docs/exa-spec.yaml), pinned spec SHA-256
// 0c7eafdb8baac39ddfdab53e82c8053868bbbb2a289f9ee856524dcbef41a5c7.
// Handwritten: generated models lost nested outputSchema properties and refused new fields in replies.
// Check with these, then send the original JSON, because Option<T> loses an explicit null.
#![allow(dead_code)] // Wire fields are inspected by serde; only cross-field constraints are read here.

use serde::Deserialize;
use serde_json::Value;

// Keep unknown spellings distinguishable until validation can report all bad arguments.
macro_rules! modes {
    ($name:ident { $first:ident => $wire:literal, $($variant:ident => $value:literal),+ $(,)? }) => {
        #[derive(Deserialize)]
        pub(crate) enum $name {
            #[serde(rename = $wire)]
            $first,
            $(#[serde(rename = $value)] $variant,)+
            #[serde(other)]
            Unknown,
        }
        impl $name {
            pub const NAMES: &[&str] = &[$wire, $($value),+];
            pub const CHOICES: &str = concat!($wire, $(", ", $value),+);
        }
    };
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct Search {
    #[serde(default)]
    pub query: String,
    pub include_domains: Option<Vec<String>>,
    pub exclude_domains: Option<Vec<String>>,
    pub start_published_date: Option<String>,
    pub end_published_date: Option<String>,
    pub num_results: Option<Value>,
    pub moderation: Option<bool>,
    pub contents: Option<ContentsOptions>,
    pub additional_queries: Option<Vec<String>>,
    #[serde(rename = "type")]
    pub search_type: Option<SearchType>,
    pub category: Option<String>,
    pub user_location: Option<String>,
    pub compliance: Option<Compliance>,
    pub output_schema: Option<SearchOutputSchema>,
    pub system_prompt: Option<String>,
}

modes!(SearchType {
    Instant => "instant",
    Fast => "fast",
    Auto => "auto",
    DeepLite => "deep-lite",
    Deep => "deep",
    DeepReasoning => "deep-reasoning",
});

#[derive(Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum Compliance {
    Hipaa,
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub(crate) enum SearchOutputSchema {
    Text {
        description: Option<String>,
    },
    Object {
        description: Option<String>,
        properties: Option<serde_json::Map<String, Value>>,
        required: Option<Vec<String>>,
        #[serde(rename = "additionalProperties")]
        additional_properties: Option<bool>,
    },
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Contents {
    pub ids: Option<Vec<String>>,
    pub urls: Option<Vec<String>>,
    pub compliance: Option<Compliance>,
}

// Contents is decoded by removing ids/urls/compliance first because serde's deny_unknown_fields
// cannot correctly enforce unknowns on a flattened struct.
#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct ContentsOptions {
    pub text: Option<BoolOr<TextOptions>>,
    pub highlights: Option<BoolOr<HighlightOptions>>,
    pub summary: Option<SummaryOptions>,
    pub extras: Option<ExtrasOptions>,
    // Keep both signed and unsigned JSON integers until the range checks.
    pub livecrawl_timeout: Option<i128>,
    pub max_age_hours: Option<i128>,
    pub snapshot_as_of: Option<String>,
    pub subpages: Option<i128>,
    pub subpage_target: Option<StringOrList>,
}

pub(crate) enum BoolOr<T> {
    Bool(bool),
    Options(T),
}

// Untagged backtracking would discard the failing option's field name.
impl<'de, T: Deserialize<'de>> Deserialize<'de> for BoolOr<T> {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Visitor<T>(std::marker::PhantomData<T>);
        impl<'de, T: Deserialize<'de>> serde::de::Visitor<'de> for Visitor<T> {
            type Value = BoolOr<T>;
            fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                f.write_str("a boolean or options object")
            }
            fn visit_bool<E>(self, value: bool) -> Result<Self::Value, E> {
                Ok(BoolOr::Bool(value))
            }
            fn visit_seq<A: serde::de::SeqAccess<'de>>(
                self,
                seq: A,
            ) -> Result<Self::Value, A::Error> {
                T::deserialize(serde::de::value::SeqAccessDeserializer::new(seq))
                    .map(BoolOr::Options)
            }
            fn visit_map<A: serde::de::MapAccess<'de>>(
                self,
                map: A,
            ) -> Result<Self::Value, A::Error> {
                T::deserialize(serde::de::value::MapAccessDeserializer::new(map))
                    .map(BoolOr::Options)
            }
        }
        deserializer.deserialize_any(Visitor(std::marker::PhantomData))
    }
}

#[derive(Deserialize)]
#[serde(untagged)]
pub(crate) enum StringOrList {
    String(String),
    List(Vec<String>),
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct TextOptions {
    pub max_characters: Option<i128>,
    pub include_html_tags: Option<bool>,
    pub verbosity: Option<TextVerbosity>,
    pub include_sections: Option<Vec<Section>>,
    pub exclude_sections: Option<Vec<Section>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum TextVerbosity {
    Compact,
    Standard,
    Full,
}

#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Section {
    Header,
    Navigation,
    Banner,
    Body,
    Sidebar,
    Footer,
    Metadata,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct HighlightOptions {
    pub query: Option<String>,
    pub verbosity: Option<HighlightVerbosity>,
    pub dynamic: Option<bool>,
    pub max_characters: Option<i128>,
}

#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum HighlightVerbosity {
    Low,
    Medium,
    High,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct SummaryOptions {
    pub query: Option<String>,
    pub schema: Option<serde_json::Map<String, Value>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct ExtrasOptions {
    pub links: Option<i128>,
    pub image_links: Option<i128>,
    pub rich_image_links: Option<i128>,
    pub rich_links: Option<i128>,
    pub code_blocks: Option<i128>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct Answer {
    #[serde(default)]
    pub query: String,
    pub stream: Option<bool>,
    pub text: Option<bool>,
    pub model: Option<AnswerModel>,
    pub system_prompt: Option<String>,
    pub user_location: Option<String>,
    pub output_schema: Option<AnswerOutputSchema>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct AnswerOutputSchema {
    #[serde(rename = "type")]
    pub schema_type: Option<String>,
    pub properties: Option<serde_json::Map<String, Value>>,
    pub required: Option<Vec<String>>,
    pub description: Option<String>,
    pub additional_properties: Option<bool>,
    #[serde(flatten)]
    pub extensions: serde_json::Map<String, Value>,
}

modes!(AnswerModel {
    Exa => "exa",
    ExaPro => "exa-pro",
    ExaResearch => "exa-research",
    ExaFast => "exa-fast",
});
