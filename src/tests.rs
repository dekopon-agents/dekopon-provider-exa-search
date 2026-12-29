use super::*;
use dekopon_provider_sdk::{CommandRunOutcome, provider};
use dekopon_provider_sdk_testkit::{HttpScript, Native};

fn proposal(args: &[&str], piped: bool, expected: &str) -> Value {
    let argv: Vec<_> = args.iter().map(|s| (*s).to_owned()).collect();
    let CommandRunOutcome::Proposed {
        capability,
        input,
        secret_use,
    } = provider::command::<Exa>(&argv, piped)
    else {
        panic!("expected proposal: {args:?}")
    };
    assert_eq!(capability.as_str(), expected);
    assert!(secret_use.is_none());
    input
}
fn response(body: Value) -> Response {
    Response {
        status: 200,
        headers: vec![],
        body: serde_json::to_vec(&body).unwrap(),
    }
}
#[test]
fn date_only_published_dates_propose_and_send_unchanged() {
    let input = proposal(
        &[
            "search",
            "q",
            "--start-published-date",
            "2024-01-01",
            "--end-published-date",
            "2024-12-31",
        ],
        false,
        ids::SEARCH,
    );
    assert_eq!(input["startPublishedDate"], "2024-01-01");
    assert_eq!(input["endPublishedDate"], "2024-12-31");
    let native = Native::<Exa>::new().http(HttpScript::new(
        "api.exa.ai",
        "POST",
        response(json!({"results":[]})),
    ));
    let result = native.call(ids::SEARCH, &input.to_string());
    assert_eq!(result.status, 0, "{}", result.stderr);
    assert_eq!(
        native.requests()[0].body,
        serde_json::to_vec(&input).unwrap()
    );
}
#[test]
fn exact_request_headers_shape_and_stdout_for_all_operations() {
    for (id, input, path, body) in [
        (
            ids::SEARCH,
            json!({"query":"orchards","type":"deep-reasoning","additionalQueries":["fruit"],"contents":{"highlights":{"dynamic":true,"verbosity":"medium"},"summary":{"schema":r#"{"properties":{"answer":{"type":"array"}}}"#}},"outputSchema":r#"{"type":"object","$schema":"https://json-schema.org/draft/2020-12/schema","properties":{"answer":{"type":"array"}}}"#}),
            "/search",
            json!({"results":[],"requestId":"abc","future":{"nested":true}}),
        ),
        (
            ids::CONTENTS,
            json!({"ids":["doc"],"text":{"verbosity":"full"},"snapshotAsOf":"2026-01-15"}),
            "/contents",
            json!({"results":[],"statuses":[],"future":true}),
        ),
        (
            ids::ANSWER,
            json!({"query":"Why?","model":"exa-research","outputSchema":r#"{"type":"object","properties":{"answer":{"type":"string"}}}"#}),
            "/answer",
            json!({"answer":{"result":"yes"},"citations":[],"future":1}),
        ),
    ] {
        let mut wire = input.clone();
        expand_schema_strings(id, &mut wire).unwrap();
        let native = Native::<Exa>::new().http(HttpScript::new(
            "api.exa.ai",
            "POST",
            response(body.clone()),
        ));
        let result = native.call(id, &input.to_string());
        assert_eq!(result.status, 0, "{}: {}", id, result.stderr);
        assert_eq!(result.stdout, format!("{}\n", body).as_bytes());
        assert!(result.stderr.is_empty());
        let requests = native.requests();
        assert_eq!(requests.len(), 1);
        assert_eq!(requests[0].uri, format!("https://api.exa.ai{path}"));
        assert_eq!(requests[0].method, "POST");
        assert_eq!(requests[0].body, serde_json::to_vec(&wire).unwrap());
        assert_eq!(
            requests[0]
                .headers
                .iter()
                .map(|h| (h.name.as_str(), h.value.as_slice()))
                .collect::<Vec<_>>(),
            if id == ids::SEARCH {
                vec![
                    ("content-type", b"application/json".as_slice()),
                    ("accept", b"application/json".as_slice()),
                    ("Exa-Beta", b"dynamic-highlights-2026-08-28".as_slice()),
                ]
            } else {
                vec![
                    ("content-type", b"application/json".as_slice()),
                    ("accept", b"application/json".as_slice()),
                ]
            }
        );
    }
}
#[test]
fn marker_only_proposal_and_bounded_stdin_at_invoke() {
    for (args, id, data) in [
        (
            vec!["search", "--input-json", "-"],
            ids::SEARCH,
            json!({"query":"q"}),
        ),
        (
            vec!["contents", "--input-json", "-"],
            ids::CONTENTS,
            json!({"urls":["https://example.org"]}),
        ),
        (
            vec!["answer", "--input-json", "-"],
            ids::ANSWER,
            json!({"query":"q"}),
        ),
    ] {
        let marker = proposal(&args, true, id);
        assert_eq!(marker, json!({"stdin_json":true}));
        let native = Native::<Exa>::new()
            .stdin(data.to_string().into_bytes())
            .http(HttpScript::new(
                "api.exa.ai",
                "POST",
                response(if id == ids::ANSWER {
                    json!({"answer":"yes"})
                } else {
                    json!({"results":[]})
                }),
            ));
        let run = native.call(id, &marker.to_string());
        assert_eq!(run.status, 0, "{}", run.stderr);
        assert_eq!(
            native.requests()[0].body,
            serde_json::to_vec(&data).unwrap()
        );
        for bytes in [
            Vec::new(),
            b"{".to_vec(),
            b"[]".to_vec(),
            vec![b'x'; 65_537],
        ] {
            let native = Native::<Exa>::new().stdin(bytes);
            let run = native.call(id, &marker.to_string());
            assert_ne!(run.status, 0);
            assert!(run.stdout.is_empty());
            assert!(native.requests().is_empty());
        }
    }
    assert!(matches!(
        provider::command::<Exa>(&["search", "--input-json", "-"].map(str::to_owned), false),
        CommandRunOutcome::Failed { .. }
    ));
}
#[test]
fn malformed_schema_and_invalid_input_never_send() {
    for (id, input, reason) in [
        (
            ids::SEARCH,
            json!({"query":"q","outputSchema":"[]"}),
            "outputSchema",
        ),
        (
            ids::SEARCH,
            json!({"query":"q","outputSchema":"{"}),
            "outputSchema",
        ),
        (
            ids::SEARCH,
            json!({"query":"q","outputSchema":"x".repeat(65_537)}),
            "outputSchema",
        ),
        (
            ids::SEARCH,
            json!({"query":"q","contents":{"summary":{"schema":"true"}}}),
            "summary.schema",
        ),
        (
            ids::SEARCH,
            json!({"query":"q","stdin_json":false}),
            "stdin_json",
        ),
        (
            ids::SEARCH,
            json!({"query":"q","stdin_json":"invalid"}),
            "stdin_json",
        ),
        (ids::SEARCH, json!({"query":"q","stream":true}), "stream"),
        (
            ids::SEARCH,
            json!({"query":"q","additionalQueries":["a"]}),
            "additionalQueries needs type deep-lite, deep or deep-reasoning.",
        ),
        (
            ids::CONTENTS,
            json!({"ids":["doc"],"urls":["https://x"]}),
            "Use URLs or --id values, not both.",
        ),
        (ids::ANSWER, json!({"query":"q","stream":true}), "stream"),
        (
            ids::ANSWER,
            json!({"query":"q","outputSchema":null}),
            "outputSchema",
        ),
        (
            ids::SEARCH,
            json!({"query":"q","contents":{"context":true}}),
            "context",
        ),
        (ids::SEARCH, json!({"query":"q","type":"neural"}), "--type"),
        (
            ids::SEARCH,
            json!({"query":"q","outputSchema":r#"{"type":"string"}"#}),
            "outputSchema.type accepts text or object.",
        ),
        (
            ids::SEARCH,
            json!({"query":"q","outputSchema":r#"{"type":"object","properties":[]}"#}),
            "Use an object for properties",
        ),
        (
            ids::SEARCH,
            json!({"query":"q","contents":{"highlights":{"dynamic":true,"maxCharacters":1}}}),
            "highlights.maxCharacters can't be used with dynamic or verbosity.",
        ),
        (
            ids::SEARCH,
            json!({"query":"q","startPublishedDate":"not a date"}),
            "startPublishedDate accepts YYYY-MM-DD or an RFC 3339 timestamp.",
        ),
        (
            ids::SEARCH,
            json!({"query":"q","startPublishedDate":"2026-02-01T00:00:00Z","endPublishedDate":"2026-01-01T00:00:00Z"}),
            "startPublishedDate must be on or before endPublishedDate.",
        ),
        (
            ids::SEARCH,
            json!({"query":"q","startPublishedDate":"2026-02-01","endPublishedDate":"2026-01-01T00:00:00Z"}),
            "startPublishedDate must be on or before endPublishedDate.",
        ),
        (
            ids::SEARCH,
            json!({"query":"q","startCrawlDate":"2026-01-01T00:00:00Z"}),
            "startCrawlDate",
        ),
        (ids::CONTENTS, json!({"ids":[]}), "ids"),
        (
            ids::CONTENTS,
            json!({"ids":null,"urls":["https://x"]}),
            "--id",
        ),
        (
            ids::CONTENTS,
            json!({"urls":["https://x"],"snapshotAsOf":"yesterday"}),
            "snapshotAsOf",
        ),
        (
            ids::CONTENTS,
            json!({"urls":["https://x"],"highlights":{"numSentences":2}}),
            "highlights.numSentences",
        ),
        (
            ids::CONTENTS,
            json!({"urls":["https://x"],"livecrawl":"always"}),
            "livecrawl isn't a field of this request.",
        ),
        (
            ids::CONTENTS,
            json!({"urls":["https://x"],"extras":{"links":1001}}),
            "extras.links",
        ),
        (
            ids::ANSWER,
            json!({"query":"q","summary":{"schema":{}}}),
            "summary isn't a field of this request.",
        ),
        (
            ids::ANSWER,
            json!({"query":"q","Authorization":"x"}),
            "Authorization",
        ),
        (
            ids::ANSWER,
            json!({"query":"q","model":"invalid"}),
            "--model",
        ),
        (
            ids::ANSWER,
            json!({"query":"q","outputSchema":r#"{"type":false,"properties":[]}"#}),
            "outputSchema.properties needs a JSON object.",
        ),
        (
            ids::ANSWER,
            json!({"query":"q","outputSchema":r#"{"type":false}"#}),
            "outputSchema.type needs a string.",
        ),
        (
            ids::ANSWER,
            json!({"query":"q","outputSchema":r#"{"type":"object","required":[3]}"#}),
            "outputSchema.required needs a list of strings.",
        ),
        (
            ids::ANSWER,
            json!({"query":"q","outputSchema":r#"{"type":null}"#}),
            "outputSchema.type cannot be null.",
        ),
        (
            ids::ANSWER,
            json!({"query":"q","outputSchema":r#"{"additionalProperties":"yes"}"#}),
            "outputSchema.additionalProperties accepts true or false.",
        ),
        (
            ids::ANSWER,
            json!({"query":"q","outputSchema":r#"{"type":"object","properties":[]}"#}),
            "outputSchema.properties needs a JSON object.",
        ),
        (
            ids::CONTENTS,
            json!({"urls":["https://x"],"summary":{"schema":"[]"}}),
            "summary.schema",
        ),
        (
            ids::CONTENTS,
            json!({"urls":["https://x"],"summary":{"schema":"{"}}),
            "summary.schema",
        ),
    ] {
        let native = Native::<Exa>::new();
        let result = native.call(id, &input.to_string());
        assert_eq!(result.status, 1, "{id}: {input}");
        assert!(result.stdout.is_empty());
        assert!(
            result.stderr.contains(reason),
            "{id}: {input}: {}",
            result.stderr
        );
        assert!(native.requests().is_empty());
    }
}
#[test]
fn http_failures_show_only_the_status_reason_and_next_step() {
    for (status, body, exit, expected) in [
        (400, "secret", 1, "Exa answered 400"),
        (
            401,
            "secret",
            1,
            "Exa answered 401. The key was refused: ask the operator",
        ),
        (403, "secret", 1, "Exa answered 403"),
        (422, "secret", 1, "Exa answered 422"),
        (429, "secret", 75, "Exa answered 429. Try again later"),
        (
            503,
            "secret",
            1,
            "Exa answered 503. Trying again later may help",
        ),
        (
            502,
            r#"{"error":{"message":"secret"},"detail":"secret"}"#,
            1,
            "Exa answered 502. Trying again later may help",
        ),
        (
            404,
            r#"{"error":"missing","requestId":"secret"}"#,
            1,
            "Exa answered 404: missing",
        ),
        (
            504,
            r#"{"error":"Slow."}"#,
            1,
            "Exa answered 504: Slow. Trying again later may help",
        ),
        (200, "not-json", 1, "Exa returned invalid JSON"),
        (200, "{}", 1, "Exa returned an invalid response"),
    ] {
        let native = Native::<Exa>::new().http(HttpScript::new(
            "api.exa.ai",
            "POST",
            Response {
                status,
                headers: vec![],
                body: body.into(),
            },
        ));
        let result = native.call(ids::SEARCH, &json!({"query":"q"}).to_string());
        assert_eq!(result.status, exit, "{status}");
        assert!(result.stdout.is_empty());
        assert_eq!(result.stderr, format!("{expected}\n"));
        assert_eq!(native.requests().len(), 1);
    }
}

#[test]
fn retry_dates_and_reasons_are_bounded_single_lines() {
    let date = "Wed, 21 Oct 2015 07:28:00 GMT";
    for (reason, wait, shown, delay) in [
        ("busy".into(), date.into(), "busy".into(), date.into()),
        (
            "é".repeat(300),
            "0".into(),
            "é".repeat(300),
            "0 seconds".into(),
        ),
        (
            "a\nb\u{1b}c\u{2028}d".into(),
            "30".into(),
            "a b c d".into(),
            "30 seconds".into(),
        ),
        (
            format!("a\n{}", "é".repeat(1000)),
            "x".repeat(1000),
            format!("a {}…", "é".repeat(298)),
            format!("{}…", "x".repeat(300)),
        ),
    ] {
        let err = invoke_with(ids::SEARCH, json!({"query":"q"}), &EXA_API, |_| {
            Ok(Response {
                status: 429,
                headers: vec![Header::text("rEtRy-AfTeR", &wait).unwrap()],
                ..response(json!({"error":reason,"other":"secret"}))
            })
        })
        .unwrap_err();
        assert_eq!(err.code().status().get(), 75);
        assert_eq!(
            err.to_string(),
            format!("Exa answered 429: {shown}. Try again after {delay}")
        );
    }
}

#[test]
fn transport_failures_distinguish_delivery_and_search_timeouts() {
    use dekopon_provider_sdk::provider::HttpErrorCode::*;
    for (id, code, exit, expected) in [
        (
            ids::SEARCH,
            Timeout,
            124,
            "Exa didn't answer in time. The request may have been billed. --type fast takes less time",
        ),
        (
            ids::ANSWER,
            Timeout,
            124,
            "Exa didn't answer in time. The request may have been billed",
        ),
        (
            ids::SEARCH,
            Dns,
            1,
            "Exa couldn't be reached (dns). Nothing was sent",
        ),
        (
            ids::SEARCH,
            Connect,
            1,
            "Exa couldn't be reached (connect). Nothing was sent",
        ),
        (
            ids::SEARCH,
            Tls,
            1,
            "Exa couldn't be reached (tls). Nothing was sent",
        ),
        (
            ids::SEARCH,
            Protocol,
            1,
            "The connection to Exa failed (protocol). The request may have been billed",
        ),
        (
            ids::SEARCH,
            Internal,
            1,
            "The connection to Exa failed (internal). The request may have been billed",
        ),
    ] {
        let mut calls = 0;
        let err = invoke_with(id, json!({"query":"q"}), &EXA_API, |_| {
            calls += 1;
            Err(HttpError {
                code,
                message: "secret".into(),
            })
        })
        .unwrap_err();
        assert_eq!(err.code().status().get(), exit);
        assert_eq!(err.to_string(), expected);
        assert_eq!(calls, 1);
    }
}

#[test]
fn validation_names_fields_and_rules_without_values() {
    for (id, input, expected) in [
        (
            ids::SEARCH,
            json!({
                "query":"q","includeDomains":[" "],"excludeDomains":[""],"additionalQueries":[],
                "type":"deep","endPublishedDate":"private","userLocation":"private","category":" "
            }),
            "includeDomains accepts up to 1200 nonempty strings. excludeDomains accepts up to 1200 nonempty strings. additionalQueries accepts 1 to 10 nonempty strings. userLocation needs a two-letter uppercase ASCII country code. endPublishedDate accepts YYYY-MM-DD or an RFC 3339 timestamp. category must be a nonempty string.",
        ),
        (
            ids::SEARCH,
            json!({"query":"q","category":"people","excludeDomains":[]}),
            "category people or company can't be used with published dates or excludeDomains.",
        ),
        (
            ids::SEARCH,
            json!({"query":"q","category":"company","endPublishedDate":"2026-01-01"}),
            "category people or company can't be used with published dates or excludeDomains.",
        ),
        (
            ids::CONTENTS,
            json!({"ids":["doc"],"highlights":{"verbosity":"low","maxCharacters":1}}),
            "highlights.maxCharacters can't be used with dynamic or verbosity.",
        ),
        (
            ids::SEARCH,
            json!({"query":"q","compliance":"private"}),
            "compliance accepts hipaa.",
        ),
        (
            ids::ANSWER,
            json!({"query":"q","userLocation":"private"}),
            "userLocation needs a two-letter uppercase ASCII country code.",
        ),
        (
            ids::CONTENTS,
            json!({"urls":null}),
            "urls accepts 1 to 100 nonempty strings of at most 2048 bytes each.",
        ),
        (
            ids::CONTENTS,
            json!({"ids":["doc"],"livecrawlTimeout":0,"maxAgeHours":-2,"subpages":101}),
            "livecrawlTimeout accepts integers from 1 to 90000. maxAgeHours accepts integers from -1 to 720. subpages accepts integers from 0 to 100.",
        ),
        (
            ids::CONTENTS,
            json!({"ids":["doc"],"maxAgeHours":u64::MAX,"extras":{"links":u64::MAX},"highlights":{"maxCharacters":u64::MAX}}),
            "maxAgeHours accepts integers from -1 to 720. extras.links accepts integers from 0 to 1000. highlights.maxCharacters accepts integers from 1 to 1000000.",
        ),
        (
            ids::CONTENTS,
            json!({"ids":["doc"],"subpageTarget":[""]}),
            "subpageTarget accepts one nonempty string or up to 100 nonempty strings of at most 100 bytes each.",
        ),
        (
            ids::CONTENTS,
            json!({"ids":["doc"],"text":{"maxCharacters":0},"highlights":{"maxCharacters":1000001},"extras":{"richImageLinks":-1}}),
            "text.maxCharacters accepts integers from 1 to 1000000. extras.richImageLinks accepts integers from 0 to 1000. highlights.maxCharacters accepts integers from 1 to 1000000.",
        ),
        (
            ids::SEARCH,
            json!({"query":"q","contents":{"text":{"typo":"private"}}}),
            "contents.text.typo isn't a field of this request.",
        ),
        (
            ids::SEARCH,
            json!({"query":"q","contents":{"highlights":{"verbosity":"private"}}}),
            "highlights.verbosity accepts low, medium or high.",
        ),
        (
            ids::CONTENTS,
            json!({"ids":["doc"],"text":{"excludeSections":["private"]}}),
            "text.excludeSections[0] accepts header, navigation, banner, body, sidebar, footer or metadata.",
        ),
        (
            ids::CONTENTS,
            json!({"ids":["doc"],"text":{"verbosity":"private"}}),
            "text.verbosity accepts compact, standard or full.",
        ),
    ] {
        let error = invoke_with(id, input, &EXA_API, |_| panic!("unexpected send")).unwrap_err();
        assert_eq!(error.to_string(), expected);
    }
}
#[test]
fn contents_json_preserves_options_and_expands_summary_on_the_wire() {
    let schema = json!({"properties":{"items":{"type":"array"}}});
    let options = json!({"text":true,"highlights":null,"summary":{"schema":schema}});
    let mut encoded = options.clone();
    encoded["summary"]["schema"] = Value::String(schema.to_string());
    let text = options.to_string();
    for (id, args, expected, wire) in [
        (
            ids::SEARCH,
            vec!["search", "q", "--contents-json", &text],
            json!({"query":"q","contents":encoded}),
            json!({"query":"q","contents":options}),
        ),
        (
            ids::CONTENTS,
            vec!["contents", "--id", "doc", "--contents-json", &text],
            json!({"ids":["doc"],"text":true,"highlights":null,"summary":{"schema":schema.to_string()}}),
            json!({"ids":["doc"],"text":true,"highlights":null,"summary":{"schema":schema}}),
        ),
    ] {
        let input = proposal(&args, false, id);
        assert_eq!(input, expected);
        let native = Native::<Exa>::new().http(HttpScript::new(
            "api.exa.ai",
            "POST",
            response(json!({"results":[]})),
        ));
        let result = native.call(id, &input.to_string());
        assert_eq!(result.status, 0, "{}", result.stderr);
        assert_eq!(native.requests().len(), 1);
        assert_eq!(native.requests()[0].body, wire.to_string().as_bytes());
    }
}
#[test]
fn nullable_summary_schema_preserves_exact_exa_request() {
    for (id, input, args) in [
        (
            ids::SEARCH,
            json!({"query":"q","contents":{"summary":{"schema":null}}}),
            vec![
                "search",
                "--input-json",
                r#"{"query":"q","contents":{"summary":{"schema":null}}}"#,
            ],
        ),
        (
            ids::CONTENTS,
            json!({"ids":["doc"],"summary":{"schema":null}}),
            vec![
                "contents",
                "--id",
                "doc",
                "--contents-json",
                r#"{"summary":{"schema":null}}"#,
            ],
        ),
    ] {
        let proposed = proposal(&args, false, id);
        assert_eq!(
            proposed, input,
            "null must not be rewritten by CLI proposal"
        );
        let native = Native::<Exa>::new().http(HttpScript::new(
            "api.exa.ai",
            "POST",
            response(json!({"results":[]})),
        ));
        let result = native.call(id, &proposed.to_string());
        assert_eq!(result.status, 0, "{}", result.stderr);
        assert_eq!(native.requests().len(), 1);
        assert_eq!(
            native.requests()[0].body,
            serde_json::to_vec(&input).unwrap()
        );
        assert!(result.stderr.is_empty());
        assert_eq!(result.stdout, b"{\"results\":[]}\n");
    }
    let manifest = provider::manifest::<Exa>().unwrap();
    for cap in manifest.capabilities.iter().take(2) {
        let summary = if cap.id.as_str() == ids::SEARCH {
            &cap.input_schema["properties"]["contents"]["anyOf"][0]["properties"]["summary"]
        } else {
            &cap.input_schema["properties"]["summary"]
        };
        assert_eq!(
            summary["anyOf"][0]["properties"]["schema"]["anyOf"][0]["type"],
            "string"
        );
        assert_eq!(
            summary["anyOf"][0]["properties"]["schema"]["anyOf"][1]["type"],
            "null"
        );
    }
}
#[test]
fn manifest_is_closed_and_cli_remains_narrow() {
    let manifest = provider::manifest::<Exa>().unwrap();
    assert_eq!(manifest.command_words, ["exa"]);
    assert_eq!(
        manifest
            .capabilities
            .iter()
            .map(|c| c.id.as_str())
            .collect::<Vec<_>>(),
        [ids::SEARCH, ids::CONTENTS, ids::ANSWER]
    );
    assert!(
        manifest
            .capabilities
            .iter()
            .all(|c| c.effect == EffectKind::ReadOnly
                && c.risk == RiskLevel::Medium
                && c.input_schema["additionalProperties"] == false)
    );
    assert_eq!(
        manifest.capabilities[0].input_schema["properties"]["outputSchema"]["type"],
        json!(["string", "null"])
    );
    assert_eq!(
        proposal(
            &["search", "q", "--type", "deep", "--num-results", "2"],
            false,
            ids::SEARCH
        )["numResults"],
        2
    );
    assert_eq!(
        proposal(
            &["contents", "--id", "doc", "--max-age-hours", "-1"],
            false,
            ids::CONTENTS
        )["maxAgeHours"],
        -1
    );
    assert_eq!(
        proposal(&["answer", "q", "--model", "exa-pro"], false, ids::ANSWER)["model"],
        "exa-pro"
    );
    let contents = proposal(
        &[
            "contents",
            "--id",
            "doc",
            "--contents-json",
            r#"{"summary":{"schema":{"properties":{"x":{"type":"object"}}}}}"#,
        ],
        false,
        ids::CONTENTS,
    );
    assert_eq!(
        contents["summary"]["schema"],
        r#"{"properties":{"x":{"type":"object"}}}"#
    );
    assert_eq!(
        proposal(
            &[
                "search",
                "q",
                "--output-schema-json",
                r#"{"type":"object","properties":{"x":{"type":"string"}}}"#
            ],
            false,
            ids::SEARCH
        )["outputSchema"],
        r#"{"type":"object","properties":{"x":{"type":"string"}}}"#
    );
    for words in [
        vec!["search", "q", "--input-json", "-"],
        vec!["contents", "--id", "a", "https://x"],
        vec!["answer", "q", "--input-json", "{}"],
    ] {
        assert!(!matches!(
            provider::command::<Exa>(
                &words.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>(),
                true
            ),
            CommandRunOutcome::Proposed { .. }
        ));
    }
}

#[test]
fn skill_recipes_request_one_bounded_evidence_view() {
    assert_eq!(
        proposal(
            &[
                "search",
                "PostgreSQL 18 release notes about skip scans",
                "--type",
                "auto",
                "--num-results",
                "4",
                "--contents-json",
                r#"{"highlights":{"maxCharacters":750}}"#,
            ],
            false,
            ids::SEARCH,
        ),
        json!({
            "query": "PostgreSQL 18 release notes about skip scans",
            "type": "auto",
            "numResults": 4,
            "contents": {"highlights": {"maxCharacters": 750}},
        }),
    );
    assert_eq!(
        proposal(
            &[
                "contents",
                "https://www.postgresql.org/docs/18/release-18.html",
                "--contents-json",
                r#"{"highlights":{"query":"B-tree skip scan requirements and limitations","maxCharacters":750}}"#,
            ],
            false,
            ids::CONTENTS,
        ),
        json!({
            "urls": ["https://www.postgresql.org/docs/18/release-18.html"],
            "highlights": {"query": "B-tree skip scan requirements and limitations", "maxCharacters": 750},
        }),
    );
    assert_eq!(
        proposal(&["answer", "QUESTION"], false, ids::ANSWER),
        json!({"query": "QUESTION"}),
    );
}

#[test]
fn malformed_owner_settings_fail_before_any_request() {
    for settings in [
        json!({"baseUrl":"https://example.test?query=1"}),
        json!({"baseUrl":"https://user@example.test"}),
        json!({"baseUrl":"https://example.test#fragment"}),
        json!({"baseUrl":"ftp://example.test"}),
        json!({"baseUrl":"example.test"}),
        json!({"baseUrl":17}),
        json!({"baseUrl":null}),
        json!({"baseUrl":true}),
        json!({"baseUrl":{}}),
        json!({"baseURL":"https://example.test"}),
    ] {
        for (id, input) in [
            (ids::SEARCH, json!({"query":"orchards"})),
            (ids::CONTENTS, json!({"urls":["https://example.org"]})),
            (ids::ANSWER, json!({"query":"orchards"})),
        ] {
            let native = Native::<Exa>::new().settings(settings.clone());
            let result = native.call(id, &input.to_string());
            assert_ne!(result.status, 0, "{settings}");
            assert!(
                result
                    .stderr
                    .contains("the provider settings do not match their schema"),
                "{}",
                result.stderr
            );
            assert!(native.requests().is_empty());
        }
    }
}

#[test]
fn schemas_refuse_origin_controls_and_preserve_content_urls() {
    let manifest = provider::manifest::<Exa>().unwrap();
    for cap in &manifest.capabilities {
        assert_eq!(cap.input_schema["additionalProperties"], false);
        for field in ["baseUrl", "base_url", "endpoint", "apiUrl", "origin"] {
            assert!(cap.input_schema["properties"].get(field).is_none());
            let mut input = if cap.id.as_str() == ids::CONTENTS {
                json!({"urls":["https://example.org"]})
            } else {
                json!({"query":"orchards"})
            };
            input[field] = json!("https://example.test");
            let native = Native::<Exa>::new();
            assert_ne!(native.call(cap.id.as_str(), &input.to_string()).status, 0);
            assert!(native.requests().is_empty());
        }
    }
    assert_eq!(
        manifest.capabilities[1].input_schema["properties"]["urls"]["type"],
        "array"
    );
}
