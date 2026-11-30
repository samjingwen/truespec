# Multi-project Runtime Delta

## MODIFIED Requirements

### Requirement: Validate project roots before every binding

The service SHALL accept repository registration only from a trusted local client and SHALL canonicalize the root, verify the Git repository marker, resolve valid effective TrueSpec configuration, and reject symlink or source-boundary escapes.
It SHALL fingerprint the effective source configuration so global-default or repository-override changes invalidate cached contexts.
Browser requests SHALL never choose or submit filesystem paths.

#### Scenario: Attach an initialized repository

- **WHEN** a trusted local client registers a canonical initialized repository
- **THEN** the service validates its effective configuration and source before publishing a workspace handle

#### Scenario: Change global source defaults

- **WHEN** a registered repository without a source override resolves different global source defaults
- **THEN** the service invalidates its cached context and validates the new effective source before serving it

#### Scenario: Keep a repository override stable

- **WHEN** global source defaults change while a registered repository has a valid repository override
- **THEN** its effective source fingerprint and loaded context remain based on that override

#### Scenario: Submit a path from the browser

- **WHEN** a browser request includes an arbitrary repository or document filesystem path as a routing instruction
- **THEN** the service rejects it and resolves resources only from the registered workspace and discovered document identities
