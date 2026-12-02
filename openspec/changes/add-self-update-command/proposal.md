# Proposal

## Why

TrueSpec users currently have to leave the product, rerun a shell installer with the correct installation directory, and manually refresh integrations after every release.
A first-party update command can make upgrades verifiable and preserve the running service configuration without requiring users to reconstruct that sequence.

## What Changes

- Add `truespec update` as a repository-independent public command that updates to the latest stable GitHub Release when it is newer than the running binary.
- Select only the supported native release target, verify the published SHA-256 checksum, validate the downloaded executable and reported version, and replace the current executable atomically.
- Treat an already-current or newer local version as a successful no-op while still repairing configured integration artifacts when needed.
- Preserve whether the matching TrueSpec service was stopped, local-only, or tailnet-enabled, including its selected tailnet HTTPS port.
- Refresh globally selected coding-harness integrations from the newly installed binary without resetting project configuration or review state.
- Fail before replacing the executable when release discovery, platform selection, download, integrity verification, executable validation, service ownership, or update preflight cannot be completed safely.
- Document the update workflow, supported release source, integrity boundary, recovery behavior, and source-build limitation.

## Capabilities

### New Capabilities

- `self-update`: Discover, verify, install, and activate a newer stable TrueSpec binary while preserving service mode and configured integrations.

### Modified Capabilities

- `project-initialization`: Add `update` to the complete focused public command surface while keeping internal update handoff operations hidden.

## Impact

- Adds a self-update module and one public CLI command plus hidden versioned handoff behavior.
- Reuses the existing GitHub Release archives, SHA-256 sidecars, blocking HTTPS client, service lifecycle, global configuration, and integration registry.
- Adds focused archive and semantic-version support to the Rust dependency graph.
- Extends CLI and end-to-end tests with local release fixtures, integrity failures, atomic replacement, integration refresh, and service-mode restoration.
- Updates `README.md`, `AGENTS.md`, and the relevant OpenSpec contracts.
- Does not publish a release, alter review schemas, reset review state, add Windows or musl support, or make OpenSpec, OpenCode, Node.js, GitHub CLI, `curl`, or `tar` runtime requirements.
