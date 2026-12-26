//! Real production component under the SDK broker host; no paid network calls.
use dekopon_exa_search_provider::Exa;
use dekopon_provider_sdk::{CommandRunOutcome, provider};
use dekopon_provider_sdk_testkit::{Harness, conformance};
use serde_json::{Value, json};
use std::path::PathBuf;

fn component() -> PathBuf {
    std::env::var_os("DEKOPON_PROVIDER_COMPONENT")
        .expect("build component and set DEKOPON_PROVIDER_COMPONENT")
        .into()
}

#[test]
fn real_component_conforms_and_denies_ungranted_http() -> Result<(), Box<dyn std::error::Error>> {
    let path = component();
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

#[test]
fn real_component_uses_owner_base_and_rejects_invalid_settings()
-> Result<(), Box<dyn std::error::Error>> {
    use dekopon_provider_sdk::provider::Response;
    use dekopon_provider_sdk_testkit::HttpScript;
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
        let run = Harness::<Exa>::get(component())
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
        let owner = Harness::<Exa>::get(component()).http(HttpScript::new(
            "localhost",
            "POST",
            Response {
                status: 200,
                headers: vec![],
                body: serde_json::to_vec(&body)?,
            },
        ));
        let origin = owner.origin().expect("script origin").to_owned();
        let run = owner
            .settings(json!({"baseUrl":format!("{origin}/proxy/exa")}))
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

fn refused(args: &[&str], reason: &str) {
    let CommandRunOutcome::Failed { error } = command(args) else {
        panic!("expected usage failure for {args:?}");
    };
    assert_eq!(error.code, "usage");
    assert_eq!(error.message, reason);
    assert!(error.message.len() <= 256);
}

// The SDK command has no HTTP handle. Exercise the same body at invocation too.
fn rejected(args: &[&str], body: Value, reason: &str) {
    refused(args, reason);
    let verb = args[0];
    refused(&[verb, "--input-json", &body.to_string()], reason);
    let run = Harness::<Exa>::get(component())
        .call(&format!("exa.{verb}"), body)
        .unwrap();
    assert_ne!(run.status, 0);
    assert!(run.stdout.is_empty());
    assert!(run.http_calls.is_empty());
}

fn proposed(args: &[&str], expected: &str, body: Value) {
    let CommandRunOutcome::Proposed {
        capability,
        input,
        secret_use,
    } = command(args)
    else {
        panic!("expected proposal for {args:?}");
    };
    assert_eq!(capability.as_str(), expected);
    assert_eq!(input, body);
    assert!(secret_use.is_none());
}

#[test]
fn missing_input_explains_positional_and_json_forms() {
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
        rejected(&[verb], json!({}), reason);
        proposed(
            &[verb, "--input-json", &body.to_string()],
            &format!("exa.{verb}"),
            body,
        );
    }
}

#[test]
fn contents_accepts_urls_and_ids_separately() {
    let url = "https://example.org/private";
    let reason = "Use URLs or --id values, not both.";
    let mixed = json!({"urls":[url],"ids":["doc"]});
    rejected(&["contents", url, "--id", "doc"], mixed, reason);
    proposed(&["contents", url], "exa.contents", json!({"urls":[url]}));
    proposed(
        &["contents", "--id", "doc"],
        "exa.contents",
        json!({"ids":["doc"]}),
    );
}

#[test]
fn search_explains_result_limits_and_preserves_endpoints() {
    let reason = "--num-results accepts integers from 1 to 100.";
    for count in [0, 101, -1] {
        rejected(
            &["search", "red apple", "--num-results", &count.to_string()],
            json!({"query":"red apple","numResults":count}),
            reason,
        );
    }
    refused(
        &["search", "red apple", "--num-results", &"x".repeat(4096)],
        reason,
    );
    for count in [1, 100] {
        proposed(
            &["search", "red apple", "--num-results", &count.to_string()],
            "exa.search",
            json!({"query":"red apple","numResults":count}),
        );
    }
}

#[test]
fn mode_refusals_and_help_list_the_choices_that_propose() {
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
        );
        let body =
            json!({"query":query,field:"private".repeat(1024),"systemPrompt":"private body"});
        refused(&[verb, "--input-json", &body.to_string()], &reason);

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
            );
        }
    }
}

#[test]
fn search_reports_all_argument_errors_together() {
    refused(
        &["search", "--type", "neural", "--num-results", "0"],
        "Supply a search query or use --input-json. --type accepts instant, fast, auto, deep-lite, deep, deep-reasoning. --num-results accepts integers from 1 to 100.",
    );
}
