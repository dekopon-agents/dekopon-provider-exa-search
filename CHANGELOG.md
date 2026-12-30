# Changelog

## [0.10.0] - 2026-12-30

- docs: Put Exa setup and the first search in one README (#27)

## [0.9.0] - 2026-12-29

- Document and verify a search-only Exa grant with a broker-owned key (#26)

## [0.8.0] - 2026-12-29

- Report Exa refusals, retry delays and operation-specific argument errors (#25)

## [0.7.0] - 2026-12-28

- Build Exa proposals and schemas without assuming JSON shapes (#24)

## [0.6.0] - 2026-12-26

- ci: run for the merge queue (#20)
- ci: report component size; update wasmtime to 50.0.5 (#21)
- Explain rejected Exa arguments and list valid modes in verb help (#23)
- Release from main, without a pull request (#22)

## [0.5.0] - 2026-12-09

- Embed the `exa-search-with-highlights` skill for bounded search excerpts, selective page reads, and narrow cited answers. Command defaults and grants are unchanged.

## [0.4.3] - 2026-12-08

- exa search accepts date-only --start-published-date and --end-published-date values such as 2024-01-01, as Exa's own SDKs send them.

## [0.4.2] - 2026-12-07

- `exa --help` describes each verb and shows usage.
- Update `serde_json` to 1.0.157 to clear RUSTSEC-2026-0649 and RUSTSEC-2026-0650.

## [0.4.1] - 2026-12-06

- Update the SDK and test harness to Dekopon 0.106.0 and patched dependencies.

## [0.3.0] - 2026-10-04

- Rebuild against the exact Dekopon 0.33.0 SDK and testkit with the restored HTTP client 1.1.0 import; Exa request and grant behavior is unchanged.

## [0.2.0] - 2026-10-03

- Migrate to the Dekopon 0.31.0 typed stdio provider SDK and testkit with exact crates.io dependencies.
- Preserve Exa search, contents, and answer request semantics with bounded JSON input and closed schemas for nested user-provided JSON Schema objects.
