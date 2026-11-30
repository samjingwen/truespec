# Proposal

## Why

TrueSpec currently requires every initialized repository to commit `truespec/config/project.json` even when the user wants the same defaults everywhere.
A user-scoped default with an explicit repository override lets ordinary initialization keep Git status clean without weakening source validation or workspace isolation.

## What Changes

- Add a versioned user configuration at `$XDG_CONFIG_HOME/truespec/config.json`, with home-directory fallback.
- Make global configuration the default target for integration and explicit source settings.
- Resolve document source settings from an optional repository override, global defaults, then automatic detection.
- Add `truespec init --repo` to intentionally create or update `truespec/config/project.json`.
- Keep existing repository configuration compatible and authoritative when present.
- Persist integration defaults globally while keeping integration selection user-local.
- Add `truespec/.state/` to the repository's local Git exclude so initialization creates no tracked or untracked source-tree changes by default.
- Revalidate effective configuration and invalidate cached project contexts when global source defaults change.
- Update initialization, connector, service-registry, CLI, README, and integration coverage.
- **BREAKING**: Advance the private service protocol so an older running daemon cannot accept configless initialization or attachment.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `project-initialization`: Make global user configuration the default, make repository configuration optional and explicit, and keep review state locally excluded from Git status.
- `document-reading`: Let initialized integrations resolve documents from effective global or repository source configuration.
- `multi-project-runtime`: Validate and fingerprint effective configuration rather than requiring a repository configuration file.

## Impact

- Affects `src/project.rs`, `src/initialize.rs`, `src/main.rs`, `src/service.rs`, `src/service_registry.rs`, CLI and integration tests, and `README.md`.
- Preserves the public `init`, `up`, `status`, and `down` command surface while adding an `init --repo` scope flag.
- Requires no review-database migration and does not move repository-owned review state.
- Existing `truespec/config/project.json` files remain valid and continue to override global source defaults.
- Existing running services must be stopped once after upgrading before initialization starts the new protocol.
