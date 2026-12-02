# Self-update Delta

## Purpose

Let an installed TrueSpec binary upgrade itself from verified stable release artifacts while preserving local review state, integration configuration, and service exposure mode.

## ADDED Requirements

### Requirement: Discover only a newer stable release

`truespec update` SHALL resolve the latest stable release from the official TrueSpec GitHub repository and SHALL install it only when its semantic version is newer than the current binary.
The command SHALL run independently from any repository.

#### Scenario: Update from outside a repository

- **WHEN** a user runs `truespec update` outside a Git repository and the official latest stable version is newer
- **THEN** TrueSpec proceeds with the supported self-update workflow without requiring project configuration

#### Scenario: Already current

- **WHEN** the latest stable release has the same version as the current binary
- **THEN** the command reports that the binary is current
- **AND** it still verifies and repairs globally configured integration artifacts

#### Scenario: Local version is newer

- **WHEN** the current binary version is newer than the latest stable release
- **THEN** the command reports that no update is required
- **AND** it does not downgrade the executable

#### Scenario: Latest release cannot be trusted

- **WHEN** release discovery returns a draft, prerelease, malformed version, unexpected repository, or non-HTTPS asset URL
- **THEN** the command fails without replacing the executable or stopping the service

### Requirement: Select and verify the native release artifact

The updater SHALL select only the published target matching the current supported operating system and architecture.
It SHALL verify the archive against its published SHA-256 sidecar and validate the staged executable and reported version before replacing anything.

#### Scenario: Verify a supported archive

- **WHEN** a newer archive and checksum are downloaded for a supported host
- **THEN** TrueSpec confirms the archive digest, expected archive entry, native executable format, and exact release version before installation

#### Scenario: Reject a checksum mismatch

- **WHEN** the downloaded archive does not match the published SHA-256 checksum
- **THEN** the command fails before stopping the service, changing integration files, or replacing the executable

#### Scenario: Reject an unexpected archive

- **WHEN** the verified archive omits the expected executable, contains an unsafe executable path, or the staged executable reports a different version
- **THEN** the command fails without changing the existing installation

#### Scenario: Reject an unsupported host

- **WHEN** the command runs on an unsupported operating system, architecture, or musl-based Linux host
- **THEN** it exits with an actionable platform error and leaves the installation unchanged

#### Scenario: Reject a development binary

- **WHEN** a debug TrueSpec build runs `truespec update`
- **THEN** the command refuses to replace the development executable and directs the user to the source-build workflow

### Requirement: Replace the executable atomically

The updater SHALL stage the verified executable on the installed executable's filesystem and atomically replace that exact executable path.
It SHALL preserve executable permissions and SHALL NOT modify shell startup files or install another copy elsewhere.

#### Scenario: Install a verified update

- **WHEN** release verification and update preflight succeed
- **THEN** the installed executable path is atomically replaced with the verified newer binary
- **AND** invoking that path reports the new release version

#### Scenario: Installed path is not writable

- **WHEN** the updater cannot safely stage and replace the installed executable
- **THEN** it fails before stopping the service or changing integration files
- **AND** it reports the path and permission recovery action

#### Scenario: Concurrent update attempt

- **WHEN** two update commands target the same user installation concurrently
- **THEN** at most one command performs replacement and integration activation
- **AND** the other command exits or resumes only after re-evaluating the installed version

### Requirement: Preserve service mode and review state

Before replacement, the updater SHALL identify whether the matching service is stopped, local-only, or tailnet-enabled.
After activation, it SHALL restore the prior running state and tailnet HTTPS port without resetting project configuration or review databases.

#### Scenario: Update while service is stopped

- **WHEN** the matching service is stopped before the update
- **THEN** the command leaves the service stopped after successful activation

#### Scenario: Update a local-only service

- **WHEN** the matching service is healthy in local-only mode before the update
- **THEN** the command gracefully stops it before replacement
- **AND** it starts a healthy service from the new binary in local-only mode

#### Scenario: Update a tailnet-enabled service

- **WHEN** the matching service is healthy with verified tailnet exposure before the update
- **THEN** the command pauses the local daemon while retaining only its verified owned listener and configuration
- **AND** it restores verified tailnet readiness on the same HTTPS port from the new binary

#### Scenario: Refuse an incompatible or unverified service owner

- **WHEN** service discovery reports an incompatible version, endpoint collision, unresponsive owner, or unverifiable tailnet listener
- **THEN** the command fails before executable replacement
- **AND** it does not signal, replace, or reconfigure that process or listener

#### Scenario: Preserve repository state

- **WHEN** an update completes or fails at any phase
- **THEN** source Markdown, project configuration, review databases, drafts, comments, batches, replies, and connector bindings remain unchanged

#### Scenario: Update during an open review

- **WHEN** a healthy service has an ongoing review when final update activation begins
- **THEN** the command does not end the review or discard its server-persisted drafts, comments, batches, replies, or connector binding
- **AND** browser and connector requests may pause briefly before resuming the same review through the new service
- **AND** the update does not navigate or reload an open browser tab containing unqueued browser-local composer text

### Requirement: Refresh globally configured integrations

The newly installed binary SHALL regenerate every integration selected in the user-global TrueSpec configuration.
The explicit update command SHALL authorize replacement of those generated artifacts while preserving unrelated files and unselected integrations.

#### Scenario: Refresh selected integrations

- **WHEN** the global configuration selects one or more registered integrations
- **THEN** successful activation installs the new binary's generated artifacts for each selected integration
- **AND** generated binary references resolve to the atomically replaced executable path

#### Scenario: No integration is selected

- **WHEN** the global configuration selects no integrations
- **THEN** update activation succeeds without creating coding-harness integration files

#### Scenario: Global configuration is invalid

- **WHEN** global configuration or a selected integration cannot be validated during preflight
- **THEN** the command fails before stopping the service or replacing the executable

### Requirement: Report recoverable activation failures

If a race or external system failure occurs after executable replacement, the updater SHALL keep the verified new executable, report which activation step remains incomplete, and provide an idempotent recovery command.
It SHALL attempt to restore the prior service mode whenever ownership can still be proven.

#### Scenario: Integration activation races after replacement

- **WHEN** a generated integration path changes after preflight and cannot be safely updated
- **THEN** the command reports that the binary update completed but integration refresh did not
- **AND** rerunning `truespec update` can repair the integration without downgrading or replacing the current binary

#### Scenario: Service restoration fails

- **WHEN** the executable and integrations are updated but the prior service mode cannot be restored
- **THEN** the command reports that the binary update completed and identifies the failed service restoration
- **AND** it provides the exact `truespec up` recovery command for the prior mode and port
