# Exa Search for Dekopon

Gives a [Dekopon](https://github.com/dekopon-agents/dekopon) agent the command `exa`: search the web with
Exa, read pages, and get an answer with its sources. Exa charges for each of the three.

## Try the config

In [`examples/search-only`](examples/search-only), only `reader` can use `exa.search` through the gateway
for `researcher`. Search itself can return page text and synthesize an answer.

With Python 3 and `dekopon-brokerd` on your path, run this check. It needs no account and sends nothing to Exa.

```sh
git clone --depth 1 https://github.com/dekopon-agents/dekopon-provider-exa-search
cd dekopon-provider-exa-search
curl -fsSLO https://github.com/dekopon-agents/dekopon-provider-exa-search/releases/download/v0.8.0/exa-search-provider.wasm
python3 examples/search-only/check.py exa-search-provider.wasm
```

It prints `Allowed exa search orchards (1 request)`. The example pins that release by its digest, so
another one is refused.

## Use your own

1. **Copy** `broker.yaml`, `policies.cedar`, `providers.json` and `secret-map.json` into a new private
   directory (0700, files 0600) that belongs to the broker's user. Put in your gateway's user id, your
   chat's namespace and your people.
2. **Install the plugin** there.

   ```sh
   mkdir -m 700 cache
   dekopon-brokerd provider sync --provider-set providers.json --lock-file cache/providers.lock.yaml --store cache/store
   ```

3. **Get a key** from [Exa](https://dashboard.exa.ai/api-keys). Mount the raw key read-only in the broker
   alone, at the path in `secret-map.json`, owned by the broker's user (0600). The broker adds it to each
   request, so the agent never sees it.
4. **Check it.**

   ```sh
   dekopon-brokerd check --materialized broker.yaml --provider-set providers.json --store cache
   ```

5. **After an authorized rollout**, ask `reader` through the gateway to run the paid search
   `exa search 'orchard irrigation' --type instant --num-results 1`. Expect JSON with a `results` array.

To teach the agent to search well, copy
[`skills/exa-search-with-highlights`](skills/exa-search-with-highlights) beside your `catalog.yaml` and list
it under the agent's `skills:`.

## Let it read pages and answer

Do all three for `exa.contents`, for `exa.answer`, or for both.

1. Add its entry under `capabilities.exa.capabilities` in `broker.yaml`.

   ```yaml
   exa.contents: {constraints: {timeoutMs: 30000, http: {maxResponseBytes: 4194304}}}
   exa.answer: {constraints: {timeoutMs: 30000}}
   ```

2. Copy the `reader-search` permit in `policies.cedar`, with a new id and the new action.
3. Copy the `search` binding in `secret-map.json`, with a new id, the new capability, and the path
   `/contents` or `/answer`.

To go through a proxy you trust with the key, set
`providerSettings: {exa: {baseUrl: https://proxy.example.org/exa}}` in `broker.yaml`. Change the host
there and the hosts and paths in `secret-map.json` to match.

## What it leaves open

- **Nothing here limits what you spend.** The request limit is for one command, and an agent can run many. A
  command that timed out may still have cost money.
- What the agent searches for goes to Exa.
- What comes back is written by strangers and can steer the agent.

## Licence

[MIT](LICENSE-MIT) or [Apache 2.0](LICENSE-APACHE), as you choose.

Report a security hole
[privately, in the main repository](https://github.com/dekopon-agents/dekopon/security/advisories/new),
not in a public issue.
