# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.9.2] - 2026-12-01

### Fixed
- Relative date shorthand too large to represent, such as `issue list --due-after 9999999999w` or `cycle create --duration 9999999999w`, now fails with an out-of-range error instead of panicking or, for large `m` counts in release builds, silently resolving to a date in the opposite direction, and shorthand ending in a multi-byte character such as `3é` no longer panics (#51)

## [0.9.1] - 2026-12-01

### Changed
- `--help` now explains that a file attached with `--attachment` on `issue comment` or `comment add`/`reply`/`edit` is a markdown link in the comment body rather than a Linear attachment, so `issue attachments list`/`download` skip it and `lin download <url>` reads it back; the help for `issue create`/`edit` `--attachment` and `issue attachments add` notes that those do create Linear attachments

## [0.9.0] - 2026-09-09

### Added
- `template list` command to list Linear templates via `templateSearch`, with `--team <name|key|uuid>` to scope to the templates available to a team (its own plus workspace-level ones, matching Linear's issue-creation picker), `--global` for workspace-level templates only, and `--type issue|project|document` (default `issue`) or `--all-types` to list every type
- `template view <name|uuid>` command showing a template's type, owning team, description, and markdown content; `--json` includes the raw `templateData`
- `issue create --template <name|uuid>` flag to create an issue from a template via Linear's `IssueCreateInput.templateId`. Other flags passed alongside it override the template's values for those fields, since Linear applies the template first and the explicit input second
- `--template` resolves a template name case-insensitively, and errors with the list of owning teams when the same name is used across teams; pass `--team` or the template's UUID to disambiguate

## [0.8.0] - 2026-08-10

### Added
- `issue relate <id> --to <id>` command to link two issues via Linear's `issueRelationCreate` mutation, with `--type blocks|blocked-by|related|duplicate` (default `related`); `blocked-by` is sugar for a `blocks` relation with the issues swapped
- `issue relations <id>` command to list an issue's outgoing and incoming relations (including the relation IDs needed to remove them)
- `issue unrelate <relation-id>` command to remove a relation via Linear's `issueRelationDelete` mutation
- `lin gql <query>` command to run a raw GraphQL query or mutation against the Linear API; the document and `--variables` each accept a literal string, `@file`, or `-` for stdin
- `label edit <name|uuid>` command with `--name`, `--color`, `--description`, and `--parent-id` flags for updating a label via Linear's `issueLabelUpdate` mutation
- `label delete <name|uuid>` command for removing a label via Linear's `issueLabelDelete` mutation
- `label edit`/`label delete` resolve an ambiguous label name (the same name used across multiple teams) by erroring with the list of teams instead of mutating an arbitrary match; pass `--team <name|key|uuid>` to scope the lookup to one team
- `cycle edit` command with `--name`, `--description`, `--starts`, and `--ends` flags for updating cycle properties
- `lin download <URL>` command to download files directly from `uploads.linear.app` URLs without needing the parent issue
- `comment add --parent <comment-id>` and `issue comment --parent <comment-id>` flags to nest a reply under an existing comment via Linear's `commentCreate` `parentId` input
- `comment reply <comment-id> <body>` subcommand that looks up the parent comment's issue automatically, so replies only need the parent comment UUID
- `project create` and `project edit` `--start` and `--target` (alias `--end`) flags for setting project start and target dates (accepts `YYYY-MM-DD` or relative shorthand like `3d`, `1w`)
- `issue list` JSON output now includes the `cycle` field (id, number, name) for each issue
- `issue create` and `issue edit` `--due-date` (alias `--due`) flag for setting an issue's due date via Linear's `dueDate` input; accepts `YYYY-MM-DD` or relative shorthand like `0d` (today), `3d`, `1w`, which counts **forward** from the local day (unlike the `--due-after`/`--due-before` list filters, where `3d` means three days ago). Note `1m` is 30 days, not a calendar month
- `issue edit --clear-due-date` to remove an issue's due date; rejected if combined with `--due-date`

### Fixed
- `--label` flag now finds all workspace labels by paginating through the Linear API instead of only checking the first page
- `cycle show`, `issue list`, `initiative list`, and `changelog` no longer panic when a title contains a multi-byte UTF-8 character (e.g. em dash) at the truncation boundary
- Release workflow built the Linux artifact for a target named after the Blacksmith runner label instead of `x86_64-unknown-linux-gnu`, which failed the build and skipped the release, crates.io publish, and Homebrew steps (#44 regression, fixed in #53)

### Changed
- CI: migrate GitHub Actions workflows to Blacksmith runners for faster builds and shared caching (#44)
- CI now also runs on changes to `.github/workflows/release.yml`, so a release-workflow-only PR can satisfy the required status checks

## [0.7.0] - 2026-04-01

### Added
- `issue attachments download` subcommand to download files from issues, including inline uploads from descriptions (#26)
- `-v`/`--verbose` flag to show response body in error messages for debugging API/schema issues

### Changed
- Token storage now defaults to file-based (`~/.linear-cli/tokens.json`) instead of OS keychain, eliminating repeated password prompts on macOS. Use `lin login --keyring` to opt into keychain storage. Existing keychain tokens are read as a fallback.
- Updated README with v0.6.0 features: cycle create/show, --cycle flag, --json, -v/--verbose, LINEAR_API_TOKEN env var, --keyring, project --content

## [0.6.0] - 2026-04-01

### Added
- `cycle create` command with `--starts`, `--ends`/`--duration`, `--name`, `--description` flags
- `cycle show` command with progress bar, status badge, and issues table
- `--cycle` flag on `issue create` and `issue edit` for assigning issues to cycles
- Cycle info displayed in `issue view` output
- Global `--json` flag for raw JSON output on all read commands (e.g., `lin --json project list`, `lin issue view ENG-1 --json`)
- `project view --content` flag to display the full project description/overview
- `project edit --content` flag to set the long-form project description/overview
- Pre-push git hook for running tests and changelog verification

### Fixed
- `login` command now respects the global `-w` workspace flag instead of always storing tokens under the `--name` default ("default")

## [0.5.0] - 2026-03-24

### Added
- Date filters for `issue list`: `--updated-since`, `--updated-before`, `--created-since`, `--created-before`, `--completed-since`, `--completed-before`, `--due-after`, `--due-before` with ISO 8601 and relative date support (e.g., `3d`, `1w`) (#15)
- Label filter for `issue list`: `--label` (repeatable for AND logic) (#16)
- Cycle filter for `issue list`: `--cycle` with name, number, or `current` shorthand (#16)
- Creator filter for `issue list`: `--creator` accepts name, email, `me`, or UUID (#16)
- Convenience filters for `issue list`: `--cancelled-since`, `--estimate`, `--estimate-gte`, `--estimate-lte`, `--parent`, `--no-parent`, `--has-children`, `--subscriber`, `--title` (#17)
- `issue attachments add` subcommand for attaching files to issues (#14)
- CHANGELOG.md with backfilled history, PR template, CI changelog check, and GitHub Release automation

### Fixed
- `issue edit --state` now correctly resolves state name to UUID instead of passing the name string (#12)

### Breaking Changes
- `issue attachments <id>` is now `issue attachments list <id>` — the `attachments` command is a subcommand group with `list` and `add` (#14)

## [0.4.0] - 2026-03-20

### Added
- `project update show` subcommand

## [0.3.0] - 2026-03-11

### Added
- `issue comment` subcommand as alias for `comment add` for agent discoverability (#10)

## [0.2.1] - 2026-03-10

### Fixed
- Missing user `id` fields in GraphQL queries (#4)
- File upload signed headers not being included from presigned URL (#7)

## [0.2.0] - 2026-03-04

### Added
- `cycle list`, `cycle show` commands
- `initiative list`, `initiative show` commands
- `issue list`, `issue me` commands
- Updated to current Linear API

## [0.1.0] - 2026-03-04

### Added
- Initial release
- Authentication with Linear API tokens
- Issue view, create, edit, search
- Project list, show, update
- Team list
- Comment view, add, edit
- Label list
