# Give one agent Exa search

## Check offline

From the repository root, use Python 3 and put [dekopon-brokerd 0.224.0](https://github.com/dekopon-agents/dekopon/releases/tag/v0.224.0)
on PATH. Download `exa-search-provider.wasm` from [v0.8.0](https://github.com/dekopon-agents/dekopon-provider-exa-search/releases/tag/v0.8.0)
once, or supply its local path. No Exa account, server or deployment is needed.

```sh
python3 examples/search-only/check.py exa-search-provider.wasm
```

[check.py](check.py) verifies the component SHA-256, installs it in a temporary private
store for [providers.json](providers.json), and substitutes a disposable file path in
[secret-map.json](secret-map.json). It runs this command in the temporary directory
with [search.yaml](search.yaml) in `workflows/`.

```sh
dekopon-brokerd check --materialized broker.yaml --provider-set providers.json --store cache --workflows workflows
```

Expect `ok` and `Allowed exa search orchards (1 request)`. Keeping the same grant, the
exercise changes the command to `exa answer orchards` and `exa contents https://example.org`.
Both must fail with `grant: unconstrained-capability`. Declaring two requests for search
must fail with `budget: 2 requests against constraints.http.maxRequests 1`.

The workflow checks command parsing, authorization, login and budget. It stops before
HTTP. To see the component make one POST and return `{"results":[]}` against a scripted
loopback server, then check the exact guest URLs and headers with synthetic responses,
run these tests with the Rust dependencies cached:

```sh
DEKOPON_PROVIDER_COMPONENT="$PWD/exa-search-provider.wasm" cargo test --locked --offline --test component real_component_uses_owner_base_and_rejects_invalid_settings
cargo test --locked --offline --lib exact_request_headers_shape_and_stdout_for_all_operations
```

## How the grant works

[broker.yaml](broker.yaml) maps a sample gateway UID and attested subject to the
`researcher` principal. [policies.cedar](policies.cedar) lets that principal prompt
`reader` through `gateway` and invoke only `exa.search` through that agent. The same permit
covers the broker's second Cedar check on the outbound request.

The guest proposes no login and supplies neither `Authorization` nor `x-api-key`.
`agents.reader.credentials.exa.default` selects `drn:secret:exa/api-key`. The built-in
`dekopon-broker-default-secret-use` permit authorizes `secret.use` for that default.
The broker injects `Authorization: Bearer` only for the binding's capability, HTTPS
host, POST method and exact query-free path. The exercise checks that the sole binding
is exact `/search`, excluding both `/contents` and `/answer`.

## Operator setup

In a fresh private broker directory, copy the broker, policy, provider set and secret
map files above as the broker UID (directory mode 0700, files 0600). Replace the
example gateway UID, namespace and subject with the intended mappings. Select
`reader` in the gateway. This installation fetches the pinned component from the
registry into a dedicated store.

```sh
mkdir -m 700 cache
dekopon-brokerd provider sync --provider-set providers.json --lock-file cache/providers.lock.yaml --store cache/store
```

Have the operator obtain a key from [Exa API Keys](https://dashboard.exa.ai/api-keys).
Mount the raw key read-only at `/run/secrets/exa-key` in the broker alone, owned by
its UID with mode 0600. Keep it out of agent files, settings, prompts and arguments.
Validate with the materialized command above, omitting `--workflows workflows` unless
you also adapt the sample workflow to the new identity.

## Add a billable action

For each additional action, make all three changes in the operator copy.

1. Under `capabilities.exa.capabilities`, add the entry below. It inherits the HTTPS host,
   POST, `maxRequests: 1` and `maxRequestBytes: 65536` from the provider.
2. Copy the `reader-search` permit with a unique ID and change its action to the
   capability in that row. Keep the principal, provider, agent and gateway checks.
3. Append a separate binding to the same login. Copy the search binding, replacing
   `id`, the single `capabilities` entry and the exact `allowedPaths` path as shown.

| Capability | Binding ID | Exact path | timeoutMs | maxResponseBytes |
| --- | --- | --- | ---: | ---: |
| `exa.search` (installed) | `search` | `/search` | 15000 | 1048576 |
| `exa.contents` | `contents` | `/contents` | 30000 | 4194304 |
| `exa.answer` | `answer` | `/answer` | 30000 | 1048576 |

```yaml
exa.contents:
  constraints:
    timeoutMs: 30000
    http: {maxResponseBytes: 4194304}
exa.answer:
  constraints:
    timeoutMs: 30000
```

These are example limits per invocation. Allow more time for deep searches or long
answers and more response bytes for large extractions within broker limits.
The request count limits HTTP calls per invocation. It does not cap total spend.

To use a proxy trusted to receive the key, set the base at the top level of `broker.yaml`.

```yaml
providerSettings: {exa: {baseUrl: https://proxy.example.org/v1/exa}}
```

Replace `api.exa.ai` in HTTP `allowedHosts`, login `destinations`
and each binding's `allowedHosts` with `proxy.example.org`. Use exact paths
`/v1/exa/search`, `/v1/exa/contents` and `/v1/exa/answer` for the enabled actions.
Keep the method and budgets. Recheck after changes.

## Billable live smoke test

Run this as the permitted agent only after a separately authorized rollout.

```sh
exa search 'test' --type instant --num-results 1
```

Expect vendor JSON with a `results` array. A timeout may still have cost money.
