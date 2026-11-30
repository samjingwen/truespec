# Design

## Context

See `proposal.md` for motivation.
TrueSpec currently models source configuration as one required repository file, includes that file in every initialization plan, reloads it directly in connector and service paths, and fingerprints its serialized contents for context invalidation.
Integration artifacts are already user-global, while integration selection is transient.
Review state remains repository-owned and currently relies on each repository to ignore `truespec/.state/`.

## Goals / Non-Goals

**Goals:**

- Make user-global configuration the default without adding a new public command.
- Keep repository source configuration as an explicit `--repo` override.
- Preserve all existing repository configurations and review databases.
- Keep default initialization free of tracked and untracked Git-status entries.
- Revalidate and fingerprint the same effective source in the CLI and service.
- Keep integration selection user-local and reusable across repositories.

**Non-Goals:**

- Move review state or workspace identity out of the repository.
- Store repository roots or review state in global configuration.
- Add hosted configuration, synchronization, or team-level integration policy.
- Publish binaries in this change.

## Decisions

### Add one strict user-default schema

Add `$XDG_CONFIG_HOME/truespec/config.json`, falling back to `~/.config/truespec/config.json`.
Version 1 contains optional `source` defaults and a deduplicated ordered list of integration IDs.
The source entry uses the same adapter and relative path representation as repository configuration but is validated against each repository only when resolved.
Missing global configuration behaves as empty defaults.
Malformed, oversized, unsupported, unknown-field, or symlinked configuration fails closed.
Writes use staged atomic replacement and a trailing newline.

### Resolve one effective source everywhere

Centralize source resolution in `project.rs` and use it from initialization, connector attachment, and service-registry loading.
The precedence is an optional repository configuration, global source defaults, then adapter detection and its default path.
The resolved result remains the existing validated `ProjectConfig` value so source adapters and configuration fingerprints do not gain parallel representations.
The service registry fingerprints only the resolved source, so global integration changes do not invalidate document contexts while global source changes do.

### Make global writes the default and repository writes explicit

`truespec init` reads global defaults and creates or updates the global integration list.
Explicit source flags without `--repo` update global source defaults, while `--repo` directs them to the repository override.
`truespec init --repo` materializes the resolved source under `truespec/config/project.json`; explicit source flags replace that override.
An existing repository configuration remains authoritative and is preserved unless `--repo` is supplied.
If global source defaults are changed while an existing repository override is active, output identifies that the repository override still wins.
`--repo` conflicts with no state-reset or integration flags because it selects only source-config persistence.

### Keep integration defaults global

Integration flags replace the stored global list after validation and deduplication.
Without flags, initialization reuses a nonempty global list.
Only when neither exists does an interactive terminal prompt; a noninteractive invocation retains the current actionable error.
The selected integration artifacts remain protected global files and continue through the same complete preflight.

### Make repository-local state locally ignored

Before service startup or state creation, initialization resolves the repository's effective Git common directory without invoking the Git executable.
It handles both a `.git` directory and a bounded `gitdir:` file with an optional bounded `commondir`.
It appends `/truespec/.state/` to `info/exclude` only when absent, preserves every existing byte, rejects symlinked or malformed metadata, and performs no tracked write.
This local exclusion is idempotent and applies to linked worktrees through their common Git directory.

### Preserve complete initialization preflight

The initialization plan includes the next global configuration, optional repository configuration, selected integration artifacts, and local-exclude operation before starting the service.
Unsafe source resolution, integration conflicts, global-config conflicts, or Git-metadata failures stop before any planned write.
Managed configuration writes remember their preflight bytes and refuse concurrent changes instead of replacing newer user edits.
Existing generated-file overwrite protection and `--force` semantics remain limited to protected integration artifacts.

### Preserve the initialization boundary

Global defaults make source resolution possible without a repository configuration, but they do not make every repository initialized.
The initialization registration path may create repository review state.
Connector attachment requires existing review state and returns an actionable `truespec init` error instead of creating a workspace implicitly.

## Risks / Trade-offs

- [A global source default is valid in one repository but invalid in another] -> Validate it against every root and let an explicit repository override select a different source.
- [A repository override masks newly written global defaults] -> Preserve the override and report its precedence in initialization output.
- [Git metadata points outside the checkout] -> Accept only bounded canonical Git metadata files and reject symlinked write targets before changing the local exclude.
- [Global configuration changes while contexts are cached] -> Compute the current effective fingerprint on cache access and reload only affected repositories.
- [A new configless repository changes shape after initialization] -> Automatic detection remains dynamic by design; users needing a stable source materialize it with `--repo`.
- [Global integration defaults refer to a removed adapter] -> Validate every ID before any initialization write.
- [Two initializations update global defaults concurrently] -> Compare managed files with their preflight bytes and make one invocation retry instead of losing an update.

## Migration Plan

1. Existing repositories with `truespec/config/project.json` continue unchanged and override global source defaults.
2. Advance the private service protocol and require one `truespec down` after upgrading so an older daemon cannot be reused.
3. The first successful initialization creates global configuration containing the selected integration defaults and any explicitly global source values.
4. Repositories may remove a committed project configuration only after confirming global defaults or automatic detection resolve the same source.
5. Rollback continues to work for repositories retaining project configuration; configless repositories must materialize a project configuration before using an older binary.
