# Agent Instructions

## Required approval, versioning, and commit workflow

Apply this workflow to every coherent change, including fixes, styling, documentation, configuration, and agent instructions:

1. Inspect the affected code and current Git status. Preserve unrelated user changes; never revert or include them without authorization.
2. Implement the requested change completely and run the relevant checks. Update affected documentation and generated assets.
3. Present the concrete changes, validation results, remaining risks, and proposed semantic version bump. Ask the user to approve the version bump and commit, then stop. Do not bump versions or commit before explicit approval.
4. After approval, bump the theme version, verify version consistency and the staged diff, then commit only the approved changes with a clear message describing their purpose.
5. Report the commit hash, new version, checks performed, and any remaining uncommitted changes.

Approval applies only to the change presented. If its scope or proposed version changes materially, request approval again. Silence is not approval. Do not combine unrelated changes into one approval or commit. A commit must include its corresponding version bump; never create a version-only follow-up to compensate for an unapproved commit.

## Semantic versioning

Use MAJOR.MINOR.PATCH, based on the effect of the final change:

- PATCH: backward-compatible bug fixes, visual adjustments, translations, documentation, tooling, or instruction changes without new functionality.
- MINOR: new backward-compatible functionality or a substantial additive feature.
- MAJOR: breaking changes to supported behavior, URLs, stored data, integrations, or compatibility contracts; explain migration implications before approval.

Do not bump based on line count, time spent, or the number of files. Use one meaningful bump per approved coherent change, not one per file or edit. Reset lower components when increasing a higher component. Explain the proposed bump in the approval request.

Before committing, inspect `git diff --cached` and run `git diff --cached --check`. Stage explicit approved paths or hunks rather than unrelated workspace changes. Do not push or publish unless requested.
