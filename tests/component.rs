//! Real production component under the SDK broker host; no paid network calls.
use dekopon_exa_search_provider::Exa;
use dekopon_provider_sdk::provider::{Header, Response};
use dekopon_provider_sdk::{CommandRunOutcome, provider};
use dekopon_provider_sdk_testkit::{Harness, HttpScript, Run, conformance};
use serde_json::{Value, json};
use std::path::PathBuf;

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

fn component() -> TestResult<PathBuf> {
    std::env::var_os("DEKOPON_PROVIDER_COMPONENT")
        .map(PathBuf::from)
        .ok_or_else(|| "build component and set DEKOPON_PROVIDER_COMPONENT".into())
}

#[test]
fn real_component_conforms_and_denies_ungranted_http() -> Result<(), Box<dyn std::error::Error>> {
    let path = component()?;
    conformance::<Exa>(&path)?;
    let manifest = provider::manifest::<Exa>()?;
    assert_eq!(
        manifest
            .capabilities
            .iter()
            .map(|c| c.id.as_str())
            .collect::<Vec<_>>(),
        ["exa.search", "exa.contents", "exa.answer"]
    );
    for (capability, input) in [
        ("exa.search", json!({"query":"unpaid test"})),
        ("exa.contents", json!({"urls":["https://example.org"]})),
        ("exa.answer", json!({"query":"unpaid test"})),
    ] {
        assert!(
            Harness::<Exa>::get(&path).call(capability, input).is_err(),
            "no HTTP grant"
        );
    }
    for input in [
        json!({"query":"q","stream":true}),
        json!({"stdin_json":true,"query":"q"}),
        json!({"query":"q","outputSchema":"[]"}),
    ] {
        let run = Harness::<Exa>::get(&path).call("exa.search", input)?;
        assert_ne!(run.status, 0);
        assert!(run.stdout.is_empty());
        assert!(run.http_calls.is_empty());
    }
    for bytes in [
        Vec::new(),
        b"{".to_vec(),
        b"[]".to_vec(),
        vec![b'x'; 65_537],
    ] {
        let run = Harness::<Exa>::get(&path)
            .stdin(bytes)
            .call("exa.search", json!({"stdin_json":true}))?;
        assert_ne!(run.status, 0);
        assert!(run.stdout.is_empty());
        assert!(run.http_calls.is_empty());
    }
    assert_eq!(Harness::<Exa>::compiled_identities(), 1);
    Ok(())
}

fn loopback(response: Response) -> TestResult<Run<Exa>> {
    let owner =
        Harness::<Exa>::get(component()?).http(HttpScript::new("localhost", "POST", response));
    let origin = owner.origin().ok_or("missing script origin")?;
    let settings = json!({"baseUrl":format!("{origin}/proxy/exa")});
    Ok(owner.settings(settings))
}

#[test]
fn real_component_uses_owner_base_and_rejects_invalid_settings()
-> Result<(), Box<dyn std::error::Error>> {
    for settings in [
        json!({"baseUrl":"https://example.test?query=1"}),
        json!({"baseUrl":"https://user@example.test"}),
        json!({"baseUrl":"https://example.test#fragment"}),
        json!({"baseUrl":"ftp://example.test"}),
        json!({"baseUrl":"example.test"}),
        json!({"baseUrl":17}),
        json!({"baseUrl":null}),
        json!({"unknown":true}),
    ] {
        let run = Harness::<Exa>::get(component()?)
            .settings(settings)
            .call("exa.search", json!({"query":"orchards"}))?;
        assert_ne!(run.status, 0);
        assert!(
            run.stderr
                .contains("the provider settings do not match their schema"),
            "{}",
            run.stderr
        );
        assert!(run.stdout.is_empty());
        assert!(run.http_calls.is_empty());
    }
    for (id, input, body) in [
        (
            "exa.search",
            json!({"query":"orchards"}),
            json!({"results":[]}),
        ),
        (
            "exa.contents",
            json!({"urls":["https://example.org"]}),
            json!({"results":[]}),
        ),
        (
            "exa.answer",
            json!({"query":"orchards"}),
            json!({"answer":"synthetic"}),
        ),
    ] {
        let run = loopback(Response {
            status: 200,
            headers: vec![],
            body: serde_json::to_vec(&body)?,
        })?
        .call(id, input)?;
        assert_eq!(run.status, 0, "{}", run.stderr);
        assert_eq!(run.http_calls.len(), 1);
        assert_eq!(
            serde_json::from_slice::<serde_json::Value>(&run.stdout)?,
            body
        );
    }
    Ok(())
}

#[test]
fn root_help_describes_each_verb_and_shows_usage() {
    let CommandRunOutcome::Rendered {
        stdout,
        stderr,
        status,
    } = provider::command::<Exa>(&["--help".to_owned()], false)
    else {
        panic!("--help renders");
    };
    assert_eq!(status, 0);
    assert!(stderr.is_empty(), "{stderr}");
    for description in [
        "Find pages for one quoted query",
        "Read public pages by URL",
        "Get a cited answer to one quoted question",
    ] {
        assert!(stdout.contains(description), "{stdout}");
    }
    assert!(stdout.contains("exa search 'QUERY'"), "{stdout}");
}

fn command(args: &[&str]) -> CommandRunOutcome {
    provider::command::<Exa>(
        &args.iter().map(|s| s.to_string()).collect::<Vec<_>>(),
        false,
    )
}

fn refused(args: &[&str], reason: &str) -> TestResult {
    let CommandRunOutcome::Failed { error } = command(args) else {
        return Err(format!("expected usage failure for {args:?}").into());
    };
    assert_eq!(error.code, "usage");
    assert_eq!(error.message, reason);
    assert!(error.message.len() <= 256);
    Ok(())
}

// The SDK command has no HTTP handle. Exercise the same body at invocation too.
fn rejected(args: &[&str], body: Value, reason: &str) -> TestResult {
    refused(args, reason)?;
    let verb = args.first().ok_or("missing test verb")?;
    refused(&[verb, "--input-json", &body.to_string()], reason)?;
    let id = format!("exa.{verb}");
    let stdin = serde_json::to_vec(&body)?;
    for run in [
        Harness::<Exa>::get(component()?).call(&id, body)?,
        Harness::<Exa>::get(component()?)
            .stdin(stdin)
            .call(&id, json!({"stdin_json":true}))?,
    ] {
        assert_eq!(run.status, 1);
        assert_eq!(run.stderr, format!("{reason}\n"));
        assert!(run.stdout.is_empty());
        assert!(run.http_calls.is_empty());
    }
    Ok(())
}

fn proposed(args: &[&str], expected: &str, body: Value) -> TestResult {
    let CommandRunOutcome::Proposed {
        capability,
        input,
        secret_use,
    } = command(args)
    else {
        return Err(format!("expected proposal for {args:?}").into());
    };
    assert_eq!(capability.as_str(), expected);
    assert_eq!(input, body);
    assert!(secret_use.is_none());
    Ok(())
}

#[test]
fn missing_input_explains_positional_and_json_forms() -> TestResult {
    for (verb, reason, body) in [
        (
            "search",
            "Supply a search query or use --input-json.",
            json!({"query":"red apple","type":null}),
        ),
        (
            "contents",
            "Supply URLs or --id values separately, or use --input-json.",
            json!({"ids":["doc"]}),
        ),
        (
            "answer",
            "Supply a question or use --input-json.",
            json!({"query":"why?","model":"exa-fast"}),
        ),
    ] {
        rejected(&[verb], json!({}), reason)?;
        proposed(
            &[verb, "--input-json", &body.to_string()],
            &format!("exa.{verb}"),
            body,
        )?;
    }
    Ok(())
}

#[test]
fn contents_accepts_urls_and_ids_separately() -> TestResult {
    let url = "https://example.org/private";
    let reason = "Use URLs or --id values, not both.";
    let mixed = json!({"urls":[url],"ids":["doc"]});
    rejected(&["contents", url, "--id", "doc"], mixed, reason)?;
    proposed(&["contents", url], "exa.contents", json!({"urls":[url]}))?;
    proposed(
        &["contents", "--id", "doc"],
        "exa.contents",
        json!({"ids":["doc"]}),
    )?;
    Ok(())
}

#[test]
fn search_explains_result_limits_and_preserves_endpoints() -> TestResult {
    let reason = "--num-results accepts integers from 1 to 100.";
    for count in [0, 101, -1] {
        rejected(
            &["search", "red apple", "--num-results", &count.to_string()],
            json!({"query":"red apple","numResults":count}),
            reason,
        )?;
    }
    refused(
        &["search", "red apple", "--num-results", &"x".repeat(4096)],
        reason,
    )?;
    for count in [1, 100] {
        proposed(
            &["search", "red apple", "--num-results", &count.to_string()],
            "exa.search",
            json!({"query":"red apple","numResults":count}),
        )?;
    }
    Ok(())
}

#[test]
fn mode_refusals_and_help_list_the_choices_that_propose() -> TestResult {
    for (verb, flag, query, bad, modes) in [
        (
            "search",
            "--type",
            "red apple",
            "neural",
            "instant, fast, auto, deep-lite, deep, deep-reasoning",
        ),
        (
            "answer",
            "--model",
            "why?",
            "fast",
            "exa, exa-pro, exa-research, exa-fast",
        ),
    ] {
        let reason = format!("{flag} accepts {modes}.");
        let field = &flag[2..];
        rejected(
            &[verb, query, flag, bad],
            json!({"query":query,field:bad}),
            &reason,
        )?;
        let body =
            json!({"query":query,field:"private".repeat(1024),"systemPrompt":"private body"});
        refused(&[verb, "--input-json", &body.to_string()], &reason)?;

        let CommandRunOutcome::Rendered {
            stdout,
            stderr,
            status,
        } = command(&[verb, "--help"])
        else {
            panic!("expected verb help");
        };
        assert_eq!(status, 0);
        assert!(stderr.is_empty());
        assert!(stdout.contains(flag) && stdout.contains(modes), "{stdout}");
        for mode in modes.split(", ") {
            proposed(
                &[verb, query, flag, mode],
                &format!("exa.{verb}"),
                json!({"query":query,field:mode}),
            )?;
        }
    }
    Ok(())
}

#[test]
fn search_reports_all_argument_errors_together() -> TestResult {
    refused(
        &["search", "--type", "neural", "--num-results", "0"],
        "Supply a search query or use --input-json. --type accepts instant, fast, auto, deep-lite, deep, deep-reasoning. --num-results accepts integers from 1 to 100.",
    )?;
    Ok(())
}

#[test]
fn contents_json_requires_an_options_object() -> TestResult {
    for (verb, input) in [("search", "q"), ("contents", "https://example.org")] {
        for value in ["null", "true", "1", r#""text""#, "[]"] {
            refused(
                &[verb, input, "--contents-json", value],
                "--contents-json accepts contents options only",
            )?;
        }
        for (options, reason) in [
            (r#"{"ids":["doc"]}"#, "ids isn't a field of this request."),
            (
                r#"{"summary":{"schema":[]}}"#,
                "summary.schema needs a JSON object.",
            ),
            (
                r#"{"highlights":{"numSentences":"private"}}"#,
                "highlights.numSentences isn't a field of this request.",
            ),
        ] {
            refused(&[verb, input, "--contents-json", options], reason)?;
        }
        refused(
            &[verb, input, "--contents-json", "{"],
            "expected valid contents JSON",
        )?;
    }
    Ok(())
}

#[test]
fn real_component_reports_exa_status_reason_wait_and_exit() -> TestResult {
    for (status, wait, exit, expected) in [
        (
            429,
            true,
            75,
            "Exa answered 429: Busy. Try again after 30 seconds",
        ),
        (429, false, 75, "Exa answered 429: Busy. Try again later"),
        (
            503,
            true,
            75,
            "Exa answered 503: Busy. Try again after 30 seconds",
        ),
        (
            503,
            false,
            1,
            "Exa answered 503: Busy. Trying again later may help",
        ),
        (
            401,
            false,
            1,
            "Exa answered 401: Busy. The key was refused: ask the operator",
        ),
        (
            402,
            false,
            1,
            "Exa answered 402: Busy. Ask the operator to check the key, credits or budget",
        ),
        (403, false, 1, "Exa answered 403: Busy"),
        (422, false, 1, "Exa answered 422: Busy"),
        (
            500,
            true,
            1,
            "Exa answered 500: Busy. Trying again later may help",
        ),
    ] {
        let mut headers = Vec::new();
        if wait {
            headers.push(Header::text("Retry-After", "30")?);
        }
        let run = loopback(Response {
            status,
            headers,
            body: br#"{"error":"Busy","detail":"private"}"#.to_vec(),
        })?
        .call("exa.search", json!({"query":"q"}))?;
        assert_eq!(run.status, exit, "{}", run.stderr);
        assert_eq!(run.stderr, format!("{expected}\n"));
        assert!(run.stdout.is_empty());
        assert_eq!(run.http_calls.len(), 1);
    }
    Ok(())
}

#[test]
fn output_schema_type_guidance_depends_on_the_operation() -> TestResult {
    let array = r#"{"type":"array"}"#;
    let body = json!({"query":"q","outputSchema":array});
    proposed(
        &["answer", "q", "--output-schema-json", array],
        "exa.answer",
        body.clone(),
    )?;
    rejected(
        &["search", "q", "--output-schema-json", array],
        body,
        "outputSchema.type accepts text or object.",
    )?;
    let boolean = r#"{"type":false}"#;
    rejected(
        &["answer", "q", "--output-schema-json", boolean],
        json!({"query":"q","outputSchema":boolean}),
        "outputSchema.type needs a string.",
    )
}

#[test]
fn stdin_and_flags_explain_the_same_argument_errors_before_http() -> TestResult {
    refused(
        &["search", "x", "--max-age-hours", "private"],
        "maxAgeHours accepts integers.",
    )?;
    refused(
        &["contents", "--id", "doc", "--subpages", "private"],
        "subpages accepts integers.",
    )?;
    refused(
        &["search", "x", "--output-schema-json", "private"],
        "outputSchema needs a JSON object encoded as a string of at most 65536 bytes.",
    )?;
    for (args, body, reason) in [
        (
            vec!["search"],
            json!({}),
            "Supply a search query or use --input-json.",
        ),
        (
            vec!["search", "x", "--type", "private"],
            json!({"query":"x","type":"private"}),
            "--type accepts instant, fast, auto, deep-lite, deep, deep-reasoning.",
        ),
        (
            vec!["search", "x", "--max-age-hours", "1000"],
            json!({"query":"x","contents":{"maxAgeHours":1000}}),
            "maxAgeHours accepts integers from -1 to 720.",
        ),
        (
            vec!["search", "x", "--subpages", "18446744073709551615"],
            json!({"query":"x","contents":{"subpages":u64::MAX}}),
            "subpages accepts integers from 0 to 100.",
        ),
    ] {
        rejected(&args, body, reason)?;
    }
    Ok(())
}
