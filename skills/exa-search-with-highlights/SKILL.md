---
name: exa-search-with-highlights
description: Use Exa for public web research. Choose Search, Contents, or Answer and retrieve only the evidence the task needs.
---

# Search with highlights

## Search to find sources

If you need facts and do not know the URLs, start with one search that also
returns relevant passages. Use a specific query and a few results as a starting
point, not a coverage limit.

```sh
exa search 'PostgreSQL 18 release notes about skip scans' --type auto --num-results 4 \
  --contents-json '{"highlights":{"maxCharacters":750}}'
```

If the task only needs links, omit extraction. If the passages support the
answer, cite the original pages and stop. If they miss a needed fact or disagree,
refine the query or read the specific sources that can settle it.

## Contents to read selected pages

Use Contents for known URLs or when search highlights leave a specific gap.
Request one view per page. Batch selected URLs that need the same extraction.

```sh
exa contents 'https://www.postgresql.org/docs/18/release-18.html' \
  --contents-json '{"highlights":{"query":"B-tree skip scan requirements and limitations","maxCharacters":750}}'
```

Use text instead of highlights when an exact quote, table, or surrounding
sections matter. Set `text.maxCharacters` when a partial read is sufficient.
Check each URL's status and whether the evidence is current enough. A publication
date filter does not refresh cached page contents. Do not repeat a fetch just to
get text already visible in the conversation.

## Answer for a narrow cited fact

Use `exa answer 'QUESTION'` without `--text` for a straightforward public question
when a short synthesized answer and its citations suffice. Verify that the
citations support the claim. Prefer Search and selective Contents for exact
quotations, conflicting sources, or comparisons that need broad coverage.

Send public queries and URLs only, never private chat or credentials. The skill
does not grant access to any Exa operation.

## When an Exa command fails

- Exit 75 means Exa is busy or a rate limit was reached. Nothing ran. Check stderr for a wait time if Exa gave one.
- Exit 124 means time ran out. The request may have been billed.
- Ask the operator to resolve key, credit or budget problems.
