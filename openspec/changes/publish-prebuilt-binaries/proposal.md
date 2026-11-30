# Proposal

## Why

TrueSpec currently requires users to install Rust and compile the project from source.
The merged global-configuration workflow is ready for its first public release, so users should be able to install verified native binaries on the supported macOS and Linux architectures.

## What Changes

- Add an owned GitHub Actions release workflow using pinned Rust and commit-pinned GitHub actions.
- Build release archives for Apple Silicon macOS, Intel macOS, ARM64 Linux, and x64 Linux while deferring Windows.
- Publish SHA-256 checksums, a strict Unix `install.sh`, a machine-readable release manifest, and GitHub artifact attestations.
- Optimize production binaries with Thin LTO and one code-generation unit while retaining panic unwinding and useful symbols.
- Require release tags to match the Cargo package version and keep release publication separate from pull-request CI.
- Document prebuilt installation, upgrade, checksum verification, attestation verification, supported platforms, and source-build fallback.
- Prepare `v0.1.0` as the first release without changing the four-command TrueSpec product surface or its runtime dependencies.

## Capabilities

### New Capabilities

- `release-distribution`: Build, verify, publish, install, and document versioned prebuilt TrueSpec binaries for supported platforms.

### Modified Capabilities

None.

## Impact

- Adds owned release scripts and a release workflow under `.github/workflows/`.
- Changes public installation guidance in `README.md`.
- Adds release validation for the four target archives, checksums, shell installer, manifest, and attestations.
- Grants the release workflow only the GitHub permissions needed to upload release assets and create attestations.
- Does not change the runtime, review database, connector protocol, public CLI commands, or Cargo dependency graph.
- Does not publish to crates.io, add Homebrew or package-manager distribution, or support Windows in this change.
