# Tasks

## 1. Resolve Global and Repository Configuration

- [x] 1.1 Add focused unit tests for strict global-config parsing, missing defaults, source validation, integration deduplication, repository precedence, and effective fingerprints; preserve failing evidence before implementation.
- [x] 1.2 Implement versioned global defaults and centralized effective source resolution in `project.rs`, then verify the focused project and service-registry tests pass.

## 2. Make Global Initialization the Default

- [x] 2.1 Extend CLI end-to-end coverage for global integration reuse, configless initialization, `--repo` materialization, existing override preservation, unsafe config refusal, and idempotent local Git exclusion; preserve the pre-fix failures.
- [x] 2.2 Update CLI flags, integration selection, complete initialization preflight, global-config persistence, and local Git exclude handling, then verify focused CLI tests pass for ordinary repositories and linked worktrees.
- [x] 2.3 Rewrite README installation, initialization, storage, migration, and security guidance for global defaults and explicit repository overrides, then verify every documented command matches `truespec init --help`.

## 3. Revalidate Effective Configuration at Runtime

- [x] 3.1 Extend service-registry and OpenCode integration coverage for configless attachment, project override precedence, global source changes, cache invalidation, and invalid global defaults; preserve failing evidence before runtime changes.
- [x] 3.2 Update connector and service-registry loading to use effective configuration consistently, then verify focused service and OpenCode tests pass without requiring `truespec/config/project.json`.

## 4. Integration Verification

- [x] 4.1 Run all ordinary, browser, and OpenCode gates, validate OpenSpec strictly, review the complete diff with Hardlook, and verify no private config, repository path, credential, state, log, or generated runtime artifact is committed.

## Workflow follow-up

- Implement `publish-prebuilt-binaries` only after this change is merged and verified.
