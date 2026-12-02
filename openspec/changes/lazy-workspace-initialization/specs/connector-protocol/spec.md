# Connector Protocol Delta

## ADDED Requirements

### Requirement: Initialize only from explicit connector attachment

An explicit connector attachment SHALL ensure the current trusted repository root is initialized and registered before binding its destination.
Passive integration setup and non-attachment connector operations SHALL NOT create repository state, change Git metadata, or register a workspace.
Initialization SHALL complete before the versioned service attachment request.

#### Scenario: Explicit review command prepares a workspace

- **WHEN** a reviewer invokes an installed integration's review command from an unprepared repository root
- **THEN** the connector client safely initializes and registers that workspace
- **AND** it performs ordinary versioned attachment only after registration succeeds

#### Scenario: Passive plugin startup sees an unprepared repository

- **WHEN** a coding harness loads the installed integration without an explicit review command or persisted binding
- **THEN** the integration creates no repository review state or workspace registration
- **AND** it changes no repository or Git metadata

#### Scenario: Non-attachment operation targets an unprepared repository

- **WHEN** a connector attempts to poll, record delivery, defer, or respond before workspace registration
- **THEN** TrueSpec rejects the operation without initializing that repository

#### Scenario: Attachment uses an unsupported protocol

- **WHEN** explicit attachment requests an unsupported connector protocol version
- **THEN** TrueSpec refuses before workspace preflight or initialization changes local state
- **AND** it tells the user to refresh the installed integration
