# Project Initialization Delta

## ADDED Requirements

### Requirement: Lazily initialize an explicit review workspace

An explicitly invoked installed integration SHALL be able to prepare the current repository root before attaching a review.
It SHALL validate effective source and Git metadata, ensure the shared service is healthy, add the local state exclusion, create or reuse repository-owned review state, and register the workspace without installing integration artifacts or writing repository configuration.

#### Scenario: Start a review in an unprepared repository

- **WHEN** a reviewer explicitly starts an installed integration from a canonical Git repository root without local TrueSpec state
- **THEN** TrueSpec resolves and validates the effective source from repository override, global defaults, or detection
- **AND** it creates ignored repository-local review state and registers its workspace
- **AND** attachment continues without requiring a repository-specific `truespec init`

#### Scenario: Start a review in a linked worktree

- **WHEN** a reviewer explicitly starts a review in a linked worktree that has no local TrueSpec state
- **THEN** TrueSpec adds the shared local-exclude entry idempotently
- **AND** it creates a workspace identity and review database distinct from every other checkout

#### Scenario: Repeat lazy initialization

- **WHEN** explicit attachment repeats for an already prepared workspace
- **THEN** TrueSpec reuses its effective source, local exclusion, state database, workspace identity, and registry record without duplicate writes

#### Scenario: Reject unsafe lazy initialization

- **WHEN** effective configuration, source boundaries, repository metadata, or local Git exclusion is malformed or unsafe
- **THEN** TrueSpec rejects attachment before creating review state, changing Git metadata, or registering the workspace

#### Scenario: Service startup fails before lazy initialization

- **WHEN** workspace preflight succeeds but the shared service cannot become healthy
- **THEN** TrueSpec reports the lifecycle failure
- **AND** it does not apply the local exclusion or create review state

#### Scenario: Encounter unsupported state during attachment

- **WHEN** explicit attachment finds an unsupported review-database version
- **THEN** TrueSpec refuses attachment without modifying or deleting that state
- **AND** it directs the user to the explicit `truespec init --reset-state` recovery path
