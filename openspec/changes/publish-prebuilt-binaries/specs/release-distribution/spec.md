# Release Distribution Delta

## Purpose

Defines how TrueSpec publishes verifiable native releases and lets users install them without a Rust toolchain.

## ADDED Requirements

### Requirement: Publish supported native archives

Each stable TrueSpec release SHALL publish a versioned archive containing the `truespec` executable for Apple Silicon macOS, Intel macOS, ARM64 GNU/Linux, and x64 GNU/Linux.
Windows artifacts SHALL remain absent until Windows support is explicitly added.

#### Scenario: Publish a stable release

- **WHEN** an authorized maintainer publishes a stable TrueSpec version
- **THEN** the GitHub Release contains one native archive for each supported target
- **AND** each archive identifies the package version and target architecture

#### Scenario: Inspect unsupported platforms

- **WHEN** a user inspects release assets for the current distribution scope
- **THEN** no Windows archive or installer is advertised
- **AND** Linux support is identified as glibc 2.35 or newer

### Requirement: Publish integrity and provenance evidence

Every native archive SHALL have a SHA-256 checksum.
Release assets SHALL include a machine-readable manifest and GitHub artifact attestations that can be verified against the public repository.

#### Scenario: Verify a downloaded archive

- **WHEN** a user downloads a native archive and its checksum
- **THEN** standard SHA-256 tooling can confirm whether the archive bytes match the published digest

#### Scenario: Verify release provenance

- **WHEN** a user verifies an attested release artifact against `samjingwen/truespec`
- **THEN** GitHub reports whether that artifact was produced by the repository's release workflow

### Requirement: Install without build dependencies

The release SHALL provide a Unix shell installer named `install.sh` that selects the matching supported target, verifies the downloaded archive, installs `truespec` in the documented user-local binary directory, and fails without installing on unsupported platforms or failed verification.

#### Scenario: Install on a supported host

- **WHEN** a macOS or Linux user on a supported architecture runs the documented shell installer
- **THEN** the installer downloads and verifies the matching release archive
- **AND** `truespec --version` reports the installed release without requiring Rust, a C compiler, Node.js, OpenSpec, or OpenCode

#### Scenario: Reject an unsupported host

- **WHEN** the installer runs on an unsupported operating system or architecture
- **THEN** it exits with an actionable error and does not install a mismatched executable

#### Scenario: Reject failed integrity verification

- **WHEN** the downloaded archive does not match its published checksum
- **THEN** the installer fails before replacing or installing the executable

### Requirement: Gate release publication by version

Release publication SHALL run only for an explicitly selected version tag that matches the Cargo package version.
Pull-request and ordinary branch CI SHALL validate release configuration without creating tags, releases, or release assets.

#### Scenario: Publish a matching tag

- **WHEN** an authorized maintainer pushes `v0.1.0` while the Cargo package version is `0.1.0`
- **THEN** the release workflow may build and publish the `v0.1.0` assets

#### Scenario: Reject a mismatched tag

- **WHEN** a selected release tag does not match the Cargo package version
- **THEN** release validation fails before publishing a GitHub Release

#### Scenario: Validate a pull request

- **WHEN** the release configuration changes in a pull request
- **THEN** hosted checks validate the release plan without creating external release state

### Requirement: Document release installation and fallback

Public installation guidance SHALL lead with the prebuilt shell installer and SHALL retain source installation as an explicit fallback.
It SHALL document supported targets, upgrades, checksums, attestations, and version verification.

#### Scenario: Follow the default installation path

- **WHEN** a user follows the README installation instructions on a supported host
- **THEN** the primary path installs a prebuilt binary
- **AND** the source-build path remains available for unsupported or development environments

#### Scenario: Upgrade an existing installation

- **WHEN** a user reruns the documented installer after a newer stable release
- **THEN** the installed executable is replaced only after the newer archive passes verification
