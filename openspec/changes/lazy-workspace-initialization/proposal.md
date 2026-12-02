# Proposal

## Why

A globally installed TrueSpec integration still requires `truespec init` in every repository and linked worktree before `/truespec-review` can start.
The review command is already an explicit user action, so it can safely prepare isolated local workspace state after complete validation instead of returning a 422 initialization error.

## What Changes

- Let explicit connector attachment preflight and initialize the current repository or worktree when local review state is absent.
- Reuse global source defaults, repository overrides, and automatic source detection without writing repository configuration.
- Add the local Git exclude before creating repository-owned review state so ordinary review startup leaves Git status unchanged.
- Register the new workspace with the healthy shared service before binding the coding conversation.
- Keep passive plugin startup, service recovery, browser requests, and connector polling from creating workspace state.
- Preserve a separate review database and workspace identity for every physical checkout and linked worktree.
- Keep `truespec init` for first-time integration installation, global defaults, explicit source configuration, repair, force updates, and state reset.
- Update CLI, service, OpenCode, README, and linked-worktree coverage for the one-time-global-setup workflow.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `project-initialization`: Allow explicit review startup to lazily prepare repository-local state after safe preflight.
- `connector-protocol`: Require explicit attachment to ensure workspace initialization while passive connector behavior remains side-effect free.

## Impact

- Affects initialization planning, hidden connector attachment, service registration sequencing, CLI tests, OpenCode integration tests, and `README.md`.
- Preserves the public `init`, `up`, `status`, and `down` command surface and connector protocol version.
- Requires no review-database or global-registry schema migration.
- Does not share review history between worktrees or install coding integrations from repository attachment.
