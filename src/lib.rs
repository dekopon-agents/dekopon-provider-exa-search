//! Exa search, contents and buffered answers over broker-mediated HTTP.
mod commands;
mod models;

dekopon_provider_sdk::skills!("exa-search-with-highlights/SKILL.md");

use dekopon_provider_sdk::provider::endpoint::Base;
use dekopon_provider_sdk::provider::{
    self, Capability, Code, Failure, Header, Http, HttpError, HttpErrorCode, Proposal, Provider,
    Request, Response, Settings, Stdout, Usage, method,
};
use dekopon_provider_sdk::{EffectKind, RiskLevel};
use models::{AnswerModel, BoolOr, ContentsOptions, SearchType, StringOrList};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use std::{
    fmt,
    io::{Read, Write},
};

pub(crate) mod ids {
    pub const SEARCH: &str = "exa.search";
    pub const CONTENTS: &str = "exa.contents";
    pub const ANSWER: &str = "exa.answer";
}

const EXA_API: Base = Base::from_static("https://api.exa.ai");

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ExaSettings {
    #[serde(default = "default_base")]
    base_url: Base,
}

fn default_base() -> Base {
    EXA_API
}

pub struct Exa;
pub struct Search;
pub struct Contents;
pub struct Answer;

impl Provider for Exa {
    const ID: &'static str = "exa";
    const COMMAND_WORDS: &'static [&'static str] = &["exa"];
    const DESCRIPTION: &'static str = "Fixed Exa search, contents and buffered answer requests";
    type Args = commands::Args;
    type Capabilities = (Search, Contents, Answer);
    fn propose(args: Self::Args, stdin_piped: bool) -> Result<Proposal<Self>, Usage> {
        commands::propose(args, stdin_piped)
    }
}

#[derive(Debug)]
enum ArgumentError {
    SearchQuery,
    SearchType,
    NumResults,
    ContentsSource,
    MixedSources,
    Question,
    AnswerModel,
    Range(&'static str, i128, i128),
    Date(&'static str),
    DateOrder,
    Domains(&'static str),
    Queries,
    DeepSearch,
    Category,
    CategoryFilters,
    Country,
    Source(&'static str),
    SubpageTarget,
    Highlights,
    SchemaNull(&'static str),
    Stream,
}

#[derive(Debug)]
pub struct ProviderError {
    code: Code,
    message: String,
    arguments: Vec<ArgumentError>,
}
impl ProviderError {
    fn new(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            code: Code::new(code),
            message: message.into(),
            arguments: Vec::new(),
        }
    }
    fn usage(message: &'static str) -> Self {
        Self {
            code: Code::USAGE,
            message: message.into(),
            arguments: Vec::new(),
        }
    }
}
impl fmt::Display for ProviderError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.arguments.is_empty() {
            return f.write_str(&self.message);
        }
        for (index, error) in self.arguments.iter().enumerate() {
            if index != 0 {
                f.write_str(" ")?;
            }
            f.write_str(&error.message())?;
        }
        Ok(())
    }
}
impl Failure for ProviderError {
    fn code(&self) -> Code {
        self.code
    }
}

// Operation is statically selected; its validated request retains explicit JSON nulls.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(transparent)]
pub struct OperationInput<T> {
    value: Value,
    #[serde(skip)]
    marker: std::marker::PhantomData<T>,
}
impl<T> OperationInput<T> {
    fn new(value: Value) -> Self {
        Self {
            value,
            marker: std::marker::PhantomData,
        }
    }
}
macro_rules! schema_for {
    ($type:ident, $properties:ident) => {
        impl schemars::JsonSchema for OperationInput<$type> {
            fn schema_name() -> std::borrow::Cow<'static, str> {
                stringify!($type).into()
            }
            fn json_schema(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
                input_schema($properties())
            }
        }
    };
}
schema_for!(Search, search_properties);
schema_for!(Contents, contents_properties);
schema_for!(Answer, answer_properties);

fn input_schema(mut fields: Map<String, Value>) -> schemars::Schema {
    fields.insert("stdin_json".into(), json!({"type":"boolean"}));
    // A marker-only proposal cannot contain a query. Expanded inputs still validate it.
    schemars::json_schema!({
        "type":"object", "properties":fields, "required":[], "additionalProperties":false
    })
}

macro_rules! operation {
    ($type:ident, $name:literal, $description:literal, $id:expr) => {
        impl Capability for $type {
            type Provider = Exa;
            const NAME: &'static str = $name;
            const DESCRIPTION: &'static str = $description;
            const EFFECT: EffectKind = EffectKind::ReadOnly;
            const RISK: RiskLevel = RiskLevel::Medium;
            type Input = OperationInput<$type>;
            type Needs = (Settings<ExaSettings>, Http);
            type Error = ProviderError;
            fn run(
                input: Self::Input,
                (settings, http): Self::Needs,
                out: &mut Stdout,
            ) -> Result<(), ProviderError> {
                let base = settings.into_inner().base_url;
                run_operation($id, input.value, &base, http, out)
            }
        }
    };
}
operation!(
    Search,
    "search",
    "Search with optional extraction and synchronous synthesis",
    ids::SEARCH
);
operation!(
    Contents,
    "contents",
    "Retrieve content by document IDs or URLs",
    ids::CONTENTS
);
operation!(
    Answer,
    "answer",
    "Generate a buffered cited answer",
    ids::ANSWER
);

#[allow(unsafe_code)]
mod export {
    dekopon_provider_sdk::export!(super::Exa);
}

// Keep property sets as maps so they can be nested or extended directly.
macro_rules! properties {
    ($($name:literal : $shape:tt),+ $(,)?) => {
        Map::from_iter([$(($name.into(), json!($shape))),+])
    };
}

fn search_properties() -> Map<String, Value> {
    let contents = json!({
        "type":"object", "properties":extraction_properties(), "additionalProperties":false
    });
    properties! {
        "query": {"type":"string","minLength":1},
        "includeDomains": {"type":["array","null"],"items":{"type":"string"}},
        "excludeDomains": {"type":["array","null"],"items":{"type":"string"}},
        "startPublishedDate": {"type":["string","null"]},
        "endPublishedDate": {"type":["string","null"]},
        "numResults": {"type":["integer","null"],"minimum":1,"maximum":100},
        "moderation": {"type":["boolean","null"]},
        "contents": {"anyOf":[contents,{"type":"null"}]},
        "additionalQueries": {"type":["array","null"]},
        "type": {"enum": SearchType::NAMES.iter().copied().map(Some).chain([None]).collect::<Vec<_>>()},
        "category": {"type":["string","null"]},
        "userLocation": {"type":["string","null"]},
        "compliance": {"enum":["hipaa",null]},
        "outputSchema": {"type":["string","null"],"maxLength":65536},
        "systemPrompt": {"type":["string","null"]}
    }
}

fn contents_properties() -> Map<String, Value> {
    let mut fields = extraction_properties();
    fields.extend(properties! {
        "ids":{"type":"array","minItems":1,"maxItems":100},
        "urls":{"type":"array","minItems":1,"maxItems":100},
        "compliance":{"enum":["hipaa",null]}
    });
    fields
}

fn answer_properties() -> Map<String, Value> {
    properties! {
        "query":{"type":"string","minLength":1},
        "text":{"type":"boolean"},
        "model":{"enum":AnswerModel::NAMES},
        "systemPrompt":{"type":"string"},
        "userLocation":{"type":["string","null"]},
        "outputSchema":{"type":"string","maxLength":65536}
    }
}

fn extraction_properties() -> Map<String, Value> {
    let object =
        |props: Value| json!({"type":"object","properties":props,"additionalProperties":false});
    let nullable = |shape: Value| json!({"anyOf":[shape,{"type":"null"}]});
    let string_null = json!({"type":["string","null"], "maxLength":65536});
    let schema_string = json!({"type":"string", "maxLength":65536});
    let text = object(json!({
        "maxCharacters":{"type":"integer"}, "includeHtmlTags":{"type":"boolean"},
        "verbosity":{"type":"string"}, "includeSections":{"type":"array","items":{"type":"string"}},
        "excludeSections":{"type":"array","items":{"type":"string"}}
    }));
    let highlights = object(json!({
        "query":{"type":"string"}, "verbosity":{"type":"string"},
        "dynamic":{"type":"boolean"}, "maxCharacters":{"type":"integer"}
    }));
    let summary = object(json!({"query":{"type":"string"}, "schema":nullable(schema_string)}));
    let extras = object(json!({
        "links":{"type":"integer"}, "imageLinks":{"type":"integer"},
        "richImageLinks":{"type":"integer"}, "richLinks":{"type":"integer"},
        "codeBlocks":{"type":"integer"}
    }));
    properties! {
        "text":{"anyOf":[{"type":"boolean"},text,{"type":"null"}]},
        "highlights":{"anyOf":[{"type":"boolean"},highlights,{"type":"null"}]},
        "summary":(nullable(summary)),"extras":(nullable(extras)),
        "livecrawlTimeout":{"type":["integer","null"]},
        "maxAgeHours":{"type":["integer","null"]},
        "snapshotAsOf":string_null,"subpages":{"type":["integer","null"]},
        "subpageTarget":{"anyOf":[{"type":"string"},{"type":"array","items":{"type":"string"}},{"type":"null"}]}
    }
}

fn invalid() -> ProviderError {
    ProviderError::new(
        "invalid-input",
        "input does not match the Exa operation contract",
    )
}
fn check_arguments(arguments: Vec<ArgumentError>) -> Result<(), ProviderError> {
    if arguments.is_empty() {
        Ok(())
    } else {
        Err(ProviderError {
            arguments,
            ..invalid()
        })
    }
}
fn decode<T: DeserializeOwned>(id: &str, value: &Value) -> Result<T, ProviderError> {
    serde_path_to_error::deserialize(value).map_err(|error| {
        // Serde's full diagnostic may contain the refused value. Use only field names.
        let path = one_line(&error.path().to_string());
        let field = path.strip_prefix("contents.").unwrap_or(&path);
        let message = match field {
            _ if error.inner().to_string().starts_with("unknown field ") => {
                format!("{path} isn't a field of this request.")
            }
            "compliance" => "compliance accepts hipaa.".into(),
            "text.verbosity" => "text.verbosity accepts compact, standard or full.".into(),
            "highlights.verbosity" => "highlights.verbosity accepts low, medium or high.".into(),
            _ if field.starts_with("text.includeSections[") || field.starts_with("text.excludeSections[") => {
                format!("{field} accepts header, navigation, banner, body, sidebar, footer or metadata.")
            }
            "maxAgeHours" | "subpages" => format!("{field} accepts integers."),
            "summary.schema" => "summary.schema needs a JSON object.".into(),
            "outputSchema" if id == ids::SEARCH => "Search outputSchema needs type text or object. Use an object for properties, a list of strings for required and a boolean for additionalProperties.".into(),
            "outputSchema.type" if id == ids::SEARCH => "outputSchema.type accepts text or object.".into(),
            "outputSchema.properties" => "outputSchema.properties needs a JSON object.".into(),
            "outputSchema.additionalProperties" => "outputSchema.additionalProperties accepts true or false.".into(),
            "outputSchema.type" | "outputSchema.description" => format!("{field} needs a string."),
            _ if field.starts_with("outputSchema.required") => "outputSchema.required needs a list of strings.".into(),
            _ => return invalid(),
        };
        ProviderError::new("invalid-input", message)
    })
}
fn nonempty(value: &str) -> bool {
    !value.trim().is_empty()
}
fn strings(values: &[String], min: usize, max: usize, max_len: usize) -> bool {
    (min..=max).contains(&values.len())
        && values
            .iter()
            .all(|value| nonempty(value) && value.len() <= max_len)
}
fn country(value: Option<&str>) -> bool {
    value.is_none_or(|code| code.len() == 2 && code.bytes().all(|c| c.is_ascii_uppercase()))
}
fn date_time(value: &str) -> Option<time::OffsetDateTime> {
    use time::format_description::well_known::Rfc3339;
    // The pinned spec documents both RFC 3339 and "2023-01-01 00:00:00 UTC".
    let normalized = if let Some(value) = value.strip_suffix(" UTC") {
        format!("{}Z", value.replace(' ', "T"))
    } else {
        value.to_owned()
    };
    time::OffsetDateTime::parse(&normalized, &Rfc3339).ok()
}
fn date_only(value: &str) -> Option<time::Date> {
    let format = time::format_description::parse_borrowed::<3>("[year]-[month]-[day]").ok()?;
    time::Date::parse(value, &format).ok()
}
fn published_date(value: &str) -> Option<time::OffsetDateTime> {
    date_time(value).or_else(|| date_only(value).map(|date| date.midnight().assume_utc()))
}
fn validate_options(options: &ContentsOptions, errors: &mut Vec<ArgumentError>) -> bool {
    let mut range = |field, value: Option<i128>, min, max| {
        if value.is_some_and(|n| !(min..=max).contains(&n)) {
            errors.push(ArgumentError::Range(field, min, max));
        }
    };
    range("livecrawlTimeout", options.livecrawl_timeout, 1, 90_000);
    range("maxAgeHours", options.max_age_hours, -1, 720);
    range("subpages", options.subpages, 0, 100);
    if let Some(BoolOr::Options(text)) = &options.text {
        range("text.maxCharacters", text.max_characters, 1, 1_000_000);
    }
    if let Some(extras) = &options.extras {
        for (field, value) in [
            ("extras.links", extras.links),
            ("extras.imageLinks", extras.image_links),
            ("extras.richImageLinks", extras.rich_image_links),
            ("extras.richLinks", extras.rich_links),
            ("extras.codeBlocks", extras.code_blocks),
        ] {
            range(field, value, 0, 1000);
        }
    }
    let mut beta = false;
    if let Some(BoolOr::Options(highlights)) = &options.highlights {
        beta = highlights.verbosity.is_some() || highlights.dynamic.is_some();
        range(
            "highlights.maxCharacters",
            highlights.max_characters,
            1,
            1_000_000,
        );
        if highlights.max_characters.is_some()
            && (highlights.dynamic == Some(true) || highlights.verbosity.is_some())
        {
            errors.push(ArgumentError::Highlights);
        }
    }
    if options
        .snapshot_as_of
        .as_deref()
        .is_some_and(|v| published_date(v).is_none())
    {
        errors.push(ArgumentError::Date("snapshotAsOf"));
    }
    if let Some(target) = &options.subpage_target {
        let valid = match target {
            StringOrList::String(s) => nonempty(s) && s.len() <= 100,
            StringOrList::List(v) => strings(v, 0, 100, 100),
        };
        if !valid {
            errors.push(ArgumentError::SubpageTarget);
        }
    }
    beta
}

/// Returns whether the request requires Exa's fixed dynamic-highlights beta header.
fn validate(id: &str, input: &Value) -> Result<bool, ProviderError> {
    let Some(fields) = input.as_object() else {
        return Err(invalid());
    };
    let mut errors = Vec::new();
    let mut beta = false;
    match id {
        ids::SEARCH => {
            let request: models::Search = decode(id, input)?;
            if !nonempty(&request.query) {
                errors.push(ArgumentError::SearchQuery);
            }
            if matches!(request.search_type, Some(SearchType::Unknown)) {
                errors.push(ArgumentError::SearchType);
            }
            if request
                .num_results
                .is_some_and(|n| !matches!(n.as_u64(), Some(1..=100)))
            {
                errors.push(ArgumentError::NumResults);
            }
            for (field, domains) in [
                ("includeDomains", request.include_domains.as_deref()),
                ("excludeDomains", request.exclude_domains.as_deref()),
            ] {
                if domains.is_some_and(|v| !strings(v, 0, 1200, usize::MAX)) {
                    errors.push(ArgumentError::Domains(field));
                }
            }
            if let Some(queries) = request.additional_queries {
                if !strings(&queries, 1, 10, usize::MAX) {
                    errors.push(ArgumentError::Queries);
                }
                if !matches!(
                    request.search_type,
                    Some(SearchType::DeepLite | SearchType::Deep | SearchType::DeepReasoning)
                ) {
                    errors.push(ArgumentError::DeepSearch);
                }
            }
            if !country(request.user_location.as_deref()) {
                errors.push(ArgumentError::Country);
            }
            let mut date = |field, value: Option<&str>| {
                let parsed = published_date(value?);
                if parsed.is_none() {
                    errors.push(ArgumentError::Date(field));
                }
                parsed
            };
            let start = date(
                "startPublishedDate",
                request.start_published_date.as_deref(),
            );
            let end = date("endPublishedDate", request.end_published_date.as_deref());
            if start.zip(end).is_some_and(|(start, end)| start > end) {
                errors.push(ArgumentError::DateOrder);
            }
            if request.category.as_deref().is_some_and(|v| !nonempty(v)) {
                errors.push(ArgumentError::Category);
            }
            if matches!(request.category.as_deref(), Some("people" | "company"))
                && (request.start_published_date.is_some()
                    || request.end_published_date.is_some()
                    || request.exclude_domains.is_some())
            {
                errors.push(ArgumentError::CategoryFilters);
            }
            if let Some(options) = request.contents {
                beta = validate_options(&options, &mut errors);
            }
        }
        ids::CONTENTS => {
            let request: models::Contents = decode(id, input)?;
            match (fields.contains_key("ids"), fields.contains_key("urls")) {
                (false, false) => errors.push(ArgumentError::ContentsSource),
                (true, true) => errors.push(ArgumentError::MixedSources),
                _ => {}
            }
            for (field, values) in [("ids", request.ids), ("urls", request.urls)] {
                if fields.get(field).is_some_and(Value::is_null)
                    || values.is_some_and(|v| !strings(&v, 1, 100, 2048))
                {
                    errors.push(ArgumentError::Source(field));
                }
            }
            let mut options = fields.clone();
            options.remove("ids");
            options.remove("urls");
            options.remove("compliance");
            beta = validate_options(&decode(id, &Value::Object(options))?, &mut errors);
        }
        ids::ANSWER => {
            let request: models::Answer = decode(id, input)?;
            if !nonempty(&request.query) {
                errors.push(ArgumentError::Question);
            }
            if matches!(request.model, Some(AnswerModel::Unknown)) {
                errors.push(ArgumentError::AnswerModel);
            }
            if request.stream == Some(true) {
                errors.push(ArgumentError::Stream);
            }
            if !country(request.user_location.as_deref()) {
                errors.push(ArgumentError::Country);
            }
        }
        _ => {
            return Err(ProviderError::new(
                "unknown-capability",
                "unsupported Exa capability",
            ));
        }
    }
    // Serde's Option allows null for members that the schema only permits omitting.
    if let Some(schema) = fields.get("outputSchema") {
        for field in [
            "type",
            "description",
            "properties",
            "required",
            "additionalProperties",
        ] {
            if schema.get(field).is_some_and(Value::is_null) {
                errors.push(ArgumentError::SchemaNull(field));
            }
        }
    }
    check_arguments(errors)?;
    Ok(beta)
}

fn transport_failure(id: &str, code: HttpErrorCode) -> ProviderError {
    let message = match code {
        HttpErrorCode::Timeout => {
            let mut message =
                String::from("Exa didn't answer in time. The request may have been billed");
            if id == ids::SEARCH {
                message.push_str(". --type fast takes less time");
            }
            let mut error = ProviderError::new("http-failed", message);
            error.code = error.code.exiting(124);
            return error;
        }
        HttpErrorCode::Dns | HttpErrorCode::Connect | HttpErrorCode::Tls => {
            format!("Exa couldn't be reached ({code}). Nothing was sent")
        }
        _ => format!("The connection to Exa failed ({code}). The request may have been billed"),
    };
    ProviderError::new("http-failed", message)
}

fn one_line(text: &str) -> String {
    let mut chars = text.trim().chars().map(|c| {
        if c.is_control() || matches!(c, '\u{2028}' | '\u{2029}') {
            ' '
        } else {
            c
        }
    });
    let mut line: String = chars.by_ref().take(300).collect();
    if chars.next().is_some() {
        line.push('…');
    }
    line
}

fn refusal(response: &Response) -> ProviderError {
    let status = response.status;
    let code = match status {
        401 => "unauthorized",
        403 => "forbidden",
        429 => "rate-limited",
        400 | 422 => "unprocessable",
        _ => "unexpected-status",
    };
    let mut error = ProviderError::new(code, format!("Exa answered {status}"));
    if let Ok(body) = serde_json::from_slice::<Value>(&response.body)
        && let Some(reason) = body.get("error").and_then(Value::as_str).map(one_line)
        && !reason.trim().is_empty()
    {
        error.message.push_str(": ");
        error.message.push_str(&reason);
    }
    let wait = response
        .headers
        .iter()
        .find(|header| header.name.eq_ignore_ascii_case("Retry-After"))
        .map(|header| one_line(&String::from_utf8_lossy(&header.value)))
        .filter(|value| !value.trim().is_empty());
    let advice = match (status, wait) {
        (429 | 503, Some(mut delay)) => {
            error.code = error.code.exiting(75);
            if delay.bytes().all(|b| b.is_ascii_digit()) {
                delay.push_str(" seconds");
            }
            format!("Try again after {delay}")
        }
        (429, None) => {
            error.code = error.code.exiting(75);
            "Try again later".into()
        }
        (401, _) => "The key was refused: ask the operator".into(),
        (402, _) => "Ask the operator to check the key, credits or budget".into(),
        (500..=599, _) => "Trying again later may help".into(),
        _ => return error,
    };
    if !error.message.ends_with(['.', '?', '!']) {
        error.message.push('.');
    }
    error.message.push(' ');
    error.message.push_str(&advice);
    error
}

fn invoke_with(
    id: &str,
    mut input: Value,
    base: &Base,
    mut send: impl FnMut(Request) -> Result<Response, HttpError>,
) -> Result<Value, ProviderError> {
    expand_schema_strings(id, &mut input)?;
    let path = match id {
        ids::SEARCH => "/search",
        ids::CONTENTS => "/contents",
        ids::ANSWER => "/answer",
        _ => {
            return Err(ProviderError::new(
                "unknown-capability",
                "unsupported Exa capability",
            ));
        }
    };
    let beta = validate(id, &input)?;
    let header = |name, value| {
        Header::text(name, value)
            .map_err(|_| ProviderError::new("invalid-request", "could not construct Exa request"))
    };
    let mut request = Request::new(
        method::POST,
        base.join(path).map_err(|_| {
            ProviderError::new("invalid-request", "could not construct Exa request")
        })?,
    )
    .map_err(|_| ProviderError::new("invalid-request", "could not construct Exa request"))?
    .with_header(header("content-type", "application/json")?)
    .with_header(header("accept", "application/json")?)
    .with_body(serde_json::to_vec(&input).map_err(|_| invalid())?);
    if beta {
        request = request.with_header(header("Exa-Beta", "dynamic-highlights-2026-08-28")?);
    }
    let response = send(request).map_err(|error| transport_failure(id, error.code))?;
    if response.status != 200 {
        return Err(refusal(&response));
    }
    let output: Value = serde_json::from_slice(&response.body)
        .map_err(|_| ProviderError::new("invalid-response", "Exa returned invalid JSON"))?;
    let valid = match id {
        ids::ANSWER => output
            .get("answer")
            .is_some_and(|value| value.is_string() || value.is_object()),
        ids::SEARCH => output.get("results").and_then(Value::as_array).is_some(),
        ids::CONTENTS => output.get("results").and_then(Value::as_array).is_some(),
        _ => false,
    };
    if !valid {
        return Err(ProviderError::new(
            "invalid-response",
            "Exa returned an invalid response",
        ));
    }
    Ok(output)
}

fn expand_schema_strings(id: &str, input: &mut Value) -> Result<(), ProviderError> {
    fn expand(slot: &mut Value, field: &str) -> Result<(), ProviderError> {
        let malformed = || {
            ProviderError::new(
                "invalid-input",
                format!("{field} needs a JSON object encoded as a string of at most 65536 bytes."),
            )
        };
        let text = slot
            .as_str()
            .filter(|s| s.len() <= 65_536)
            .ok_or_else(malformed)?;
        let object: Map<String, Value> = serde_json::from_str(text).map_err(|_| malformed())?;
        *slot = Value::Object(object);
        Ok(())
    }
    let Some(root) = input.as_object_mut() else {
        return Err(invalid());
    };
    if matches!(id, ids::SEARCH | ids::ANSWER)
        && let Some(slot) = root.get_mut("outputSchema")
        && (!slot.is_null() || id == ids::ANSWER)
    {
        expand(slot, "outputSchema")?;
    }
    let options = match id {
        ids::SEARCH => root.get_mut("contents"),
        ids::CONTENTS => Some(input),
        _ => None,
    };
    if let Some(slot) = options
        .and_then(|v| v.get_mut("summary"))
        .and_then(|v| v.get_mut("schema"))
        && !slot.is_null()
    {
        expand(slot, "summary.schema")?;
    }
    Ok(())
}

fn run_operation(
    id: &str,
    mut input: Value,
    base: &Base,
    http: Http,
    out: &mut Stdout,
) -> Result<(), ProviderError> {
    if let Some(object) = input.as_object_mut()
        && object.get("stdin_json") == Some(&Value::Bool(true))
    {
        object.remove("stdin_json");
        if !object.is_empty() {
            return Err(ProviderError::new(
                "invalid-input",
                "stdin_json must be the only field.",
            ));
        }
        let mut stdin = provider::stdin()
            .ok_or_else(|| ProviderError::usage("--input-json - requires stdin"))?;
        let mut raw = Vec::new();
        stdin
            .by_ref()
            .take(65_537)
            .read_to_end(&mut raw)
            .map_err(|_| ProviderError::usage("--input-json - requires valid JSON"))?;
        if raw.is_empty() {
            return Err(ProviderError::usage(
                "--input-json - requires nonempty JSON",
            ));
        }
        if raw.len() > 65_536 {
            return Err(ProviderError::usage("--input-json - exceeds input limit"));
        }
        input = serde_json::from_slice(&raw)
            .map_err(|_| ProviderError::usage("--input-json - requires valid JSON"))?;
    }
    let output = invoke_with(id, input, base, |request| http.send(request))?;
    serde_json::to_writer(&mut *out, &output)
        .map_err(|_| ProviderError::new("output-failed", "could not write Exa response"))?;
    out.write_all(b"\n")
        .map_err(|_| ProviderError::new("output-failed", "could not write Exa response"))?;
    Ok(())
}

#[cfg(test)]
mod tests;
