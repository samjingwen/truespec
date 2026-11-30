# Project Initialization Delta

## ADDED Requirements

### Requirement: Store user defaults in global configuration

TrueSpec SHALL store versioned user defaults at `$XDG_CONFIG_HOME/truespec/config.json`, with the documented home-directory fallback.
The global configuration SHALL contain only source defaults and user-local integration selections, reject unknown or unsupported data, and be written atomically.

#### Scenario: Create global defaults

- **WHEN** initialization selects integrations or receives explicit source options without `--repo`
- **THEN** TrueSpec creates or updates the global configuration
- **AND** it does not write a repository configuration

#### Scenario: Use automatic source detection

- **WHEN** global configuration omits source defaults and no repository override or source flags exist
- **THEN** initialization detects the source independently for that repository

#### Scenario: Reject invalid global configuration

- **WHEN** the global configuration is oversized, malformed, symlinked, has an unsupported version, or contains unknown fields
- **THEN** initialization and attachment fail without replacing it or registering an unvalidated source

### Requirement: Keep repository-local state out of Git status

Initialization SHALL add `/truespec/.state/` to the repository's local Git exclude without changing tracked files.
It SHALL preserve existing exclude entries and support ordinary repositories and linked worktrees.

#### Scenario: Initialize without repository diffs

- **WHEN** a repository uses global defaults or automatic source detection
- **THEN** initialization creates no repository configuration
- **AND** repository-local review state is ignored through local Git metadata

#### Scenario: Preserve an existing local exclude

- **WHEN** the local Git exclude already contains user-authored patterns
- **THEN** initialization preserves those patterns and adds the TrueSpec state pattern at most once

#### Scenario: Local exclusion cannot be updated

- **WHEN** repository Git metadata is malformed, unsafe, or not writable
- **THEN** initialization fails before creating review state or registering the workspace

## MODIFIED Requirements

### Requirement: Initialize at the repository root

`truespec init` SHALL initialize only the current repository root using global configuration by default.
It SHALL preserve any existing repository override and write one only when `--repo` is explicit.
It SHALL preflight configuration and integrations, ensure a compatible service is healthy, apply the plan, and register the workspace without changing source Markdown or review state.

#### Scenario: Initialize a repository

- **WHEN** a user runs `truespec init` from a directory containing a Git repository marker without `--repo`
- **THEN** TrueSpec writes or confirms global defaults and creates no repository configuration
- **AND** it leaves existing reviewed documents and review history unchanged
- **AND** it registers the repository-owned workspace ID with the healthy shared service

#### Scenario: Initialize while the service is stopped

- **WHEN** initialization preflight succeeds and no compatible service is running
- **THEN** TrueSpec starts the user-scoped service and waits for authenticated readiness before applying configuration or integration files

#### Scenario: Service startup fails

- **WHEN** initialization preflight succeeds but the shared service cannot become healthy
- **THEN** initialization reports the service failure and recovery action
- **AND** it does not apply global defaults, repository configuration, or integration artifacts

#### Scenario: Workspace registration fails after file installation

- **WHEN** configuration and integration files are applied but workspace registration cannot complete
- **THEN** initialization reports that the repository is initialized but not registered
- **AND** repeating `truespec init` can repair registration without duplicating or rewriting matching files

#### Scenario: Run init outside the root

- **WHEN** a user runs `truespec init` from a nested directory or a directory without a Git repository marker
- **THEN** TrueSpec makes no changes, does not start the service, and tells the user to run the command from the repository root

#### Scenario: Repeat initialization

- **WHEN** the repository is already initialized and registered with the effective source and requested integrations
- **THEN** `truespec init` reuses the healthy service and succeeds without duplicating configuration, installation files, local exclude entries, or workspace records

### Requirement: Configure a registered document source

Initialization SHALL resolve a source adapter and workspace-relative path from an optional repository override, global defaults, then built-in detection.
OpenSpec and plain Markdown SHALL remain supported through the same review core.
Explicit source options SHALL update global defaults unless `--repo` selects repository configuration.

#### Scenario: Detect OpenSpec

- **WHEN** the repository contains an `openspec/` directory and no CLI, repository, or global source setting applies
- **THEN** initialization selects the OpenSpec adapter with `openspec/` as its source path

#### Scenario: Default to repository Markdown

- **WHEN** the repository has no `openspec/` directory and no CLI, repository, or global source setting applies
- **THEN** initialization selects the Markdown adapter with `.` as its source path

#### Scenario: Override source detection

- **WHEN** the user passes `--source <adapter> --source-path <path>` without `--repo`
- **THEN** initialization validates that registered adapter and directory and stores them as global defaults

#### Scenario: Create a repository override

- **WHEN** the user passes `--repo` with explicit source settings
- **THEN** initialization writes the validated source to `truespec/config/project.json`
- **AND** that repository source takes precedence over global defaults on later runs

#### Scenario: Preserve an existing repository override

- **WHEN** a valid repository configuration already exists and the user does not replace it with `--repo`
- **THEN** initialization uses it without rewriting it

#### Scenario: Reject an unsafe source path

- **WHEN** the effective source path is missing, leaves the repository, resolves through a symlink outside it, or points into excluded TrueSpec state
- **THEN** initialization fails without writing global defaults, repository configuration, or integration artifacts

### Requirement: Select multiple coding integrations

Initialization SHALL select integrations from a built-in integration registry and persist the selection in user-global configuration.
CLI `--integration` and `--all` choices SHALL replace global integration defaults.
Interactive initialization SHALL prompt only when neither CLI choices nor global integration defaults exist.

#### Scenario: Choose integrations interactively

- **WHEN** `truespec init` runs in an interactive terminal without integration flags or global integration defaults
- **THEN** it presents every registered integration in one multi-select
- **AND** it installs and stores the confirmed selections globally

#### Scenario: Choose integrations non-interactively

- **WHEN** the user repeats `--integration` with registered IDs
- **THEN** initialization installs every distinct selected integration and stores that list globally

#### Scenario: Select every integration

- **WHEN** the user passes `--all`
- **THEN** initialization selects every registered integration exactly once and stores that list globally

#### Scenario: Reuse global integration defaults

- **WHEN** initialization runs without integration flags and global integration defaults exist
- **THEN** it installs or confirms those integrations without another prompt

#### Scenario: Omit a required non-interactive selection

- **WHEN** initialization runs without an interactive terminal, integration flags, or global integration defaults
- **THEN** it lists available integrations, prints an exact non-interactive command, and makes no changes
