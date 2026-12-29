use crate::{
    Answer, ArgumentError, Contents, Exa, OperationInput, Search, decode, expand_schema_strings,
    ids,
    models::{AnswerModel, ContentsOptions, SearchType},
    validate,
};
use clap::{Args as ClapArgs, Parser, Subcommand};
use dekopon_provider_sdk::provider::{Proposal, Usage};
use serde_json::{Map, Value, json};

#[derive(Parser)]
#[command(
    name = "exa",
    version,
    about = "Broker-mediated Exa search, content retrieval, and buffered answers",
    after_help = "  exa search 'QUERY' [--num-results N] [--include-domain D]   find pages; quote the whole query\n  exa search '\"exact phrase\" other words'                      a phrase inside the one query\n  exa contents URL [URL...]                                    read public pages by URL\n  exa answer 'QUESTION'                                        a cited answer\nEach unquoted word is a separate argument. `exa <verb> --help` lists every flag."
)]
pub struct Args {
    #[command(subcommand)]
    operation: Operation,
}
#[derive(Subcommand)]
enum Operation {
    /// Find pages for one quoted query
    Search(Box<SearchArgs>),
    /// Read public pages by URL
    Contents(Box<ContentsArgs>),
    /// Get a cited answer to one quoted question
    Answer(Box<AnswerArgs>),
}
#[derive(ClapArgs)]
#[command(
    after_help = "Example: exa search 'red apple' --type auto --num-results 3\nEach invocation makes one billable Exa request."
)]
struct SearchArgs {
    query: Option<String>,
    #[arg(long)]
    input_json: Option<String>,
    #[command(flatten)]
    extraction: Extraction,
    #[arg(long)]
    include_domain: Vec<String>,
    #[arg(long)]
    exclude_domain: Vec<String>,
    #[arg(long)]
    additional_query: Vec<String>,
    #[arg(long, help = SearchType::CHOICES)]
    r#type: Option<String>,
    #[arg(
        long,
        allow_negative_numbers = true,
        help = "Number of results (1 to 100)"
    )]
    num_results: Option<String>,
    #[arg(long)]
    start_published_date: Option<String>,
    #[arg(long)]
    end_published_date: Option<String>,
    #[arg(long)]
    category: Option<String>,
    #[arg(long)]
    user_location: Option<String>,
    #[arg(long)]
    compliance: Option<String>,
    #[arg(long)]
    output_schema_json: Option<String>,
    #[arg(long)]
    system_prompt: Option<String>,
    #[arg(long)]
    moderation: bool,
}
#[derive(ClapArgs)]
struct ContentsArgs {
    #[arg(num_args=0..)]
    urls: Vec<String>,
    #[arg(long = "id")]
    ids: Vec<String>,
    #[arg(long)]
    compliance: Option<String>,
    #[arg(long)]
    input_json: Option<String>,
    #[command(flatten)]
    extraction: Extraction,
}
#[derive(ClapArgs)]
#[command(
    after_help = "Example: exa answer 'Why are apples red?' --model exa-fast\nEach invocation makes one billable Exa request."
)]
struct AnswerArgs {
    query: Option<String>,
    #[arg(long)]
    input_json: Option<String>,
    #[arg(long)]
    text: bool,
    #[arg(long, help = AnswerModel::CHOICES)]
    model: Option<String>,
    #[arg(long)]
    system_prompt: Option<String>,
    #[arg(long)]
    user_location: Option<String>,
    #[arg(long)]
    output_schema_json: Option<String>,
}
#[derive(ClapArgs)]
struct Extraction {
    #[arg(long)]
    text: bool,
    #[arg(long)]
    highlights: bool,
    #[arg(long)]
    contents_json: Option<String>,
    #[arg(long, allow_hyphen_values = true)]
    max_age_hours: Option<String>,
    #[arg(long, allow_negative_numbers = true)]
    subpages: Option<String>,
}
impl Extraction {
    fn supplied(&self) -> bool {
        self.text
            || self.highlights
            || self.contents_json.is_some()
            || self.max_age_hours.is_some()
            || self.subpages.is_some()
    }
}
fn usage(message: &'static str) -> Usage {
    Usage::new(message)
}
fn put(map: &mut Map<String, Value>, key: &str, value: Option<impl Into<Value>>) {
    if let Some(value) = value {
        map.insert(key.into(), value.into());
    }
}
fn list(map: &mut Map<String, Value>, key: &str, value: Vec<String>) {
    if !value.is_empty() {
        map.insert(key.into(), json!(value));
    }
}
// Defer malformed counts to validation so clap never prints the raw argument.
fn integer(raw: String) -> Value {
    if let Ok(n) = raw.parse::<i128>()
        && let Some(number) = serde_json::Number::from_i128(n)
    {
        Value::Number(number)
    } else {
        Value::String(raw)
    }
}
fn extraction(map: &mut Map<String, Value>, args: Extraction, id: &str) -> Result<(), Usage> {
    let mut options = Map::new();
    if let Some(text) = args.contents_json {
        if args.text || args.highlights || args.max_age_hours.is_some() || args.subpages.is_some() {
            return Err(usage("--contents-json conflicts with extraction flags"));
        }
        let value: Value =
            serde_json::from_str(&text).map_err(|_| usage("expected valid contents JSON"))?;
        let Value::Object(fields) = &value else {
            return Err(usage("--contents-json accepts contents options only"));
        };
        decode::<ContentsOptions>(id, &value).map_err(|error| Usage::new(error.to_string()))?;
        options = fields.clone();
        // Preserve --contents-json's object syntax while the typed proposal uses a string leaf.
        if let Some(schema) = options.get_mut("summary").and_then(|v| v.get_mut("schema"))
            && !schema.is_null()
        {
            *schema = Value::String(schema.to_string());
        }
    } else {
        if args.text {
            options.insert("text".into(), json!(true));
        }
        if args.highlights {
            options.insert("highlights".into(), json!(true));
        }
        put(&mut options, "maxAgeHours", args.max_age_hours.map(integer));
        put(&mut options, "subpages", args.subpages.map(integer));
    }
    if id == ids::SEARCH {
        if !options.is_empty() {
            map.insert("contents".into(), Value::Object(options));
        }
    } else {
        map.extend(options);
    }
    Ok(())
}
fn input_json(
    text: Option<String>,
    others: bool,
    stdin_piped: bool,
) -> Result<Option<Value>, Usage> {
    let Some(text) = text else {
        return Ok(None);
    };
    if others {
        return Err(usage(
            "--input-json cannot be combined with flags or positional input",
        ));
    }
    if text == "-" {
        if !stdin_piped {
            return Err(usage("--input-json - requires stdin"));
        }
        return Ok(Some(json!({"stdin_json":true})));
    }
    Ok(Some(
        serde_json::from_str(&text).map_err(|_| usage("--input-json requires valid JSON"))?,
    ))
}
impl ArgumentError {
    pub(super) fn message(&self) -> String {
        match self {
            Self::SearchQuery => "Supply a search query or use --input-json.".into(),
            Self::SearchType => format!("--type accepts {}.", SearchType::CHOICES),
            Self::NumResults => "--num-results accepts integers from 1 to 100.".into(),
            Self::ContentsSource => {
                "Supply URLs or --id values separately, or use --input-json.".into()
            }
            Self::MixedSources => "Use URLs or --id values, not both.".into(),
            Self::Question => "Supply a question or use --input-json.".into(),
            Self::AnswerModel => format!("--model accepts {}.", AnswerModel::CHOICES),
            Self::Range(field, min, max) => format!("{field} accepts integers from {min} to {max}."),
            Self::Date(field) => format!("{field} accepts YYYY-MM-DD or an RFC 3339 timestamp."),
            Self::DateOrder => "startPublishedDate must be on or before endPublishedDate.".into(),
            Self::Domains(field) => format!("{field} accepts up to 1200 nonempty strings."),
            Self::Queries => "additionalQueries accepts 1 to 10 nonempty strings.".into(),
            Self::DeepSearch => "additionalQueries needs type deep-lite, deep or deep-reasoning.".into(),
            Self::Category => "category must be a nonempty string.".into(),
            Self::CategoryFilters => "category people or company can't be used with published dates or excludeDomains.".into(),
            Self::Country => "userLocation needs a two-letter uppercase ASCII country code.".into(),
            Self::Source(field) => format!("{field} accepts 1 to 100 nonempty strings of at most 2048 bytes each."),
            Self::SubpageTarget => "subpageTarget accepts one nonempty string or up to 100 nonempty strings of at most 100 bytes each.".into(),
            Self::Highlights => "highlights.maxCharacters can't be used with dynamic or verbosity.".into(),
            Self::SchemaNull(field) => format!("outputSchema.{field} cannot be null."),
            Self::Stream => "Omit stream or set it to false for a buffered answer.".into(),
        }
    }
}

fn checked(id: &str, input: &Value) -> Result<(), Usage> {
    if input == &json!({"stdin_json":true}) {
        return Ok(());
    }
    let mut expanded = input.clone();
    expand_schema_strings(id, &mut expanded)
        .and_then(|()| validate(id, &expanded))
        .map(|_| ())
        .map_err(|error| Usage::new(error.to_string()))
}
pub fn propose(args: Args, stdin_piped: bool) -> Result<Proposal<Exa>, Usage> {
    match args.operation {
        Operation::Search(a) => {
            let others = a.query.is_some()
                || a.extraction.supplied()
                || !a.include_domain.is_empty()
                || !a.exclude_domain.is_empty()
                || !a.additional_query.is_empty()
                || a.r#type.is_some()
                || a.num_results.is_some()
                || a.start_published_date.is_some()
                || a.end_published_date.is_some()
                || a.category.is_some()
                || a.user_location.is_some()
                || a.compliance.is_some()
                || a.output_schema_json.is_some()
                || a.system_prompt.is_some()
                || a.moderation;
            let input = if let Some(value) = input_json(a.input_json, others, stdin_piped)? {
                value
            } else {
                let mut map = Map::new();
                put(&mut map, "query", a.query);
                list(&mut map, "includeDomains", a.include_domain);
                list(&mut map, "excludeDomains", a.exclude_domain);
                list(&mut map, "additionalQueries", a.additional_query);
                put(&mut map, "type", a.r#type);
                put(&mut map, "numResults", a.num_results.map(integer));
                put(&mut map, "startPublishedDate", a.start_published_date);
                put(&mut map, "endPublishedDate", a.end_published_date);
                put(&mut map, "category", a.category);
                put(&mut map, "userLocation", a.user_location);
                put(&mut map, "compliance", a.compliance);
                put(&mut map, "systemPrompt", a.system_prompt);
                put(&mut map, "outputSchema", a.output_schema_json);
                if a.moderation {
                    map.insert("moderation".into(), json!(true));
                }
                extraction(&mut map, a.extraction, ids::SEARCH)?;
                Value::Object(map)
            };
            checked(ids::SEARCH, &input)?;
            Ok(Proposal::to::<Search>(OperationInput::new(input)))
        }
        Operation::Contents(a) => {
            let others = !a.urls.is_empty()
                || !a.ids.is_empty()
                || a.compliance.is_some()
                || a.extraction.supplied();
            let input = if let Some(value) = input_json(a.input_json, others, stdin_piped)? {
                value
            } else {
                let mut map = Map::new();
                list(&mut map, "urls", a.urls);
                list(&mut map, "ids", a.ids);
                put(&mut map, "compliance", a.compliance);
                extraction(&mut map, a.extraction, ids::CONTENTS)?;
                Value::Object(map)
            };
            checked(ids::CONTENTS, &input)?;
            Ok(Proposal::to::<Contents>(OperationInput::new(input)))
        }
        Operation::Answer(a) => {
            let others = a.query.is_some()
                || a.text
                || a.model.is_some()
                || a.system_prompt.is_some()
                || a.user_location.is_some()
                || a.output_schema_json.is_some();
            let input = if let Some(value) = input_json(a.input_json, others, stdin_piped)? {
                value
            } else {
                let mut map = Map::new();
                put(&mut map, "query", a.query);
                if a.text {
                    map.insert("text".into(), json!(true));
                }
                put(&mut map, "model", a.model);
                put(&mut map, "systemPrompt", a.system_prompt);
                put(&mut map, "userLocation", a.user_location);
                put(&mut map, "outputSchema", a.output_schema_json);
                Value::Object(map)
            };
            checked(ids::ANSWER, &input)?;
            Ok(Proposal::to::<Answer>(OperationInput::new(input)))
        }
    }
}
