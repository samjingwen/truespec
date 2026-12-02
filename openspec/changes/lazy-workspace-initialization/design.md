# Design

## Context

See `proposal.md` for motivation and the two delta specs for behavior.
Global configuration and integration installation are user-scoped, but review state and workspace identity remain checkout-scoped.
The hidden connector command already validates effective source configuration before service attachment, while the service deliberately refuses attachment when `truespec/.state/review.sqlite3` is absent.
`truespec init` owns the safe local Git-exclude preflight and registration sequence, so lazy setup must reuse that boundary rather than create a weaker parallel path.

## Goals / Non-Goals

**Goals:**

- Make an explicit installed review command work in a new repository or linked worktree without repository-specific setup.
- Preserve complete source, Git metadata, service, and state validation before irreversible writes.
- Keep passive plugin loading and background connector activity side-effect free.
- Keep each physical checkout isolated by its own review database and workspace identity.
- Leave `truespec init` as the first-time integration setup and explicit repair/configuration command.

**Non-Goals:**

- Install OpenCode or another coding integration from connector attachment.
- Initialize repositories merely because the coding harness or TrueSpec service starts.
- Share state or history between clones, branches, or linked worktrees.
- Add a public setup command, browser-only initialization, or a manual inbox flow.
- Reset unsupported state automatically.

## Decisions

### Treat explicit attachment as initialization authority

The hidden connector `attach` operation is reached from the user-invoked review command and may prepare its current canonical repository root.
Protocol validation remains before any root or state work.
Poll, delivery, defer, response, browser, service startup, and plugin setup paths continue to require existing registration and never invoke preparation.

Using passive plugin setup was rejected because installing a global integration must not write into every repository the coding harness opens.

### Reuse a repository-state preparation plan

Extract the local Git-exclude preflight and application into a reusable workspace preparation plan.
`truespec init` composes this plan with global, repository, and integration artifacts.
Explicit attachment builds only the workspace plan, so it neither writes global defaults nor installs or overwrites integration files.

The plan validates Git common-directory metadata, preserves arbitrary existing exclude bytes, rejects symlinks and malformed markers, and records expected preflight bytes before service startup.

### Preserve the service attachment trust boundary

Keep the service's connector-attachment endpoint create-free.
The connector client performs this ordered sequence:

1. Canonicalize the exact Git root.
2. Strictly load global defaults and resolve and open the effective source.
3. Build the workspace preparation plan.
4. Ensure the authenticated shared service is healthy.
5. Apply the local exclusion.
6. Call trusted workspace registration, which creates or reuses repository review state.
7. Call ordinary versioned connector attachment.

This keeps raw service attachment unable to create state while letting the trusted local CLI explicitly register first.

### Make concurrent exclusion application idempotent

If another safe initialization writes exactly the planned local-exclude bytes after preflight, treat the result as success.
Any other concurrent change still fails rather than overwriting newer user data.
Service registration remains serialized and idempotent through the existing routing lock and workspace identity checks.

### Preserve explicit failure recovery

If service startup fails, no local exclusion or review state is written.
If registration fails after exclusion, repeating explicit attachment or `truespec init` repairs registration without duplicating state.
Unsupported database versions remain untouched and continue to require explicit `--reset-state`.
Attachment or destination conflicts never reset or replace existing review state.

### Keep protocol and public commands stable

The connector request and response schemas do not change, so protocol version 3 remains valid.
The public command surface remains `init`, `up`, `status`, and `down`.
README guidance changes from per-repository initialization to one-time integration setup followed by explicit review commands in each repository or worktree.

## Risks / Trade-offs

- [A hidden connector command can now write repository-local state] -> Restrict creation to explicit attachment after canonical-root, source, Git metadata, and service preflight.
- [Concurrent worktree starts race on the shared Git exclude] -> Accept only the exact already-planned result and reject every other concurrent mutation.
- [Registration fails after the local exclusion is written] -> Keep the exclusion harmless and idempotent, report the partial state, and make retry repair registration.
- [Users assume histories are shared across worktrees] -> Document that lazy setup removes the command step but preserves independent workspace IDs and databases.
- [A stale installed integration calls an incompatible binary] -> Preserve protocol validation before preparation and retain the existing force-refresh recovery message.

## Migration Plan

1. Existing initialized repositories and worktrees continue unchanged.
2. Existing global OpenCode installations gain lazy setup after the binary and generated integration are refreshed.
3. New repositories and worktrees create ignored local state on their first explicit review command.
4. Rollback requires running `truespec init` in any workspace first created only through the new lazy path.
5. Archive or sync `add-global-configuration` before archiving this change so accepted specifications preserve the global-default baseline.
