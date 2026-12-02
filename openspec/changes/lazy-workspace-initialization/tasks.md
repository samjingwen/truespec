# Tasks

## 1. Reuse Safe Workspace Preparation

- [x] 1.1 Add focused initialization tests for standalone workspace preflight, exact concurrent local-exclude completion, conflicting concurrent changes, linked-worktree common metadata, and unsafe Git paths; preserve failures before refactoring.
- [x] 1.2 Extract the reusable workspace preparation plan, compose it into ordinary `init`, and verify focused initialization tests pass without changing global, repository, or integration artifact behavior.

## 2. Initialize Only During Explicit Attachment

- [x] 2.1 Add CLI end-to-end coverage proving explicit attach lazily prepares an uninitialized repository and linked worktree while protocol mismatch, unsafe configuration, service startup failure, unsupported state, and non-attachment operations create nothing; preserve the current 422 failure.
- [x] 2.2 Update connector attachment to preflight, start the service, apply local exclusion, register workspace state, and then use the existing create-free attachment endpoint; verify retries remain idempotent and focused CLI and service tests pass.
- [x] 2.3 Update README setup, initialization, worktree, repair, storage, and security guidance for one-time integration setup plus explicit lazy workspace initialization; verify every documented command matches public help and hidden attachment behavior.

## 3. Verify Coding-Harness Behavior

- [x] 3.1 Extend OpenCode integration coverage so passive plugin startup in an unprepared repository creates nothing, the explicit review command initializes and opens it, repeated startup reuses identity, and concurrent repositories remain isolated; verify `node tests/opencode.mjs` passes.

## 4. Integration Verification and Delivery

- [x] 4.1 Run formatting, Clippy, all Rust tests, locked build, browser and OpenCode integration, strict OpenSpec validation, and `git diff --check`; review the complete diff with Hardlook, audit public-data boundaries, and rerun every invalidated check after accepted fixes.
- [ ] 4.2 Push the exact verified head, open the implementation pull request with initialization-boundary decisions and failure evidence, and merge only after `Quality`, `Browser and OpenCode`, `Release / Plan`, and every review conversation pass.

## Workflow follow-up

- Archive or sync `add-global-configuration` before archiving this change.
- Archive this change after implementation and delivery are verified.
