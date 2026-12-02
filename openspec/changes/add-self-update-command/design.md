# Design

## Context

See `proposal.md` for motivation and `specs/self-update/spec.md` for the update contract.
TrueSpec already publishes four native `tar.gz` archives with SHA-256 sidecars from the official GitHub repository.
The shell installer selects one target and verifies its archive, but it cannot reliably discover the active executable path, coordinate with the shared service, or refresh integration artifacts embedded in the new binary.

The current process can continue running after its executable path is atomically replaced on supported Unix systems.
That lets the old binary own release verification and replacement while invoking the verified new binary for version-specific integration activation.
Service startup already respects a private maintenance lock, and `pause_for_maintenance` stops the local daemon without disabling persisted tailnet configuration or removing the owned Serve listener.

## Goals / Non-Goals

**Goals:**

- Make every externally mutable step bounded, preflighted, and idempotently recoverable.
- Keep the service available during download and verification, then use one short maintenance window for replacement and activation.
- Generate integration artifacts from the newly installed binary rather than duplicating or predicting future integration formats.
- Test the complete command through copied executables and local release fixtures without contacting GitHub or modifying the developer's installation.

**Non-Goals:**

- Update to an arbitrary version, prerelease, branch build, or alternate repository.
- Verify GitHub artifact attestations at runtime or add GitHub CLI as a dependency.
- Update package-manager metadata, Cargo source installations, Windows binaries, or musl Linux.
- Add background update checks, prompts, telemetry, automatic release installation, or release publication.
- Migrate project configuration, review databases, or connector protocol state as part of download and replacement.

## Decisions

### Add a dedicated updater with a minimal public command

Add `src/update.rs` and a public zero-argument `truespec update` command.
The command always targets the latest stable release from `samjingwen/truespec`, which keeps the trust source and user expectation unambiguous.
It runs without repository discovery and reports human-readable phase and recovery information.

Add one hidden, versioned update handoff subcommand for staged-binary preflight and post-replacement activation.
Normal help and public documentation expose only `update`.
The handoff receives the final canonical executable path so generated plugins point to the installed binary rather than the staging path.

Alternatives considered:

- Calling `install.sh` would retain `curl` and `tar` runtime dependencies, would not know which executable invoked the command, and would still need a second process for new integration content.
- Requiring `truespec init --force` after replacement would fail outside a repository and would leave a protocol-sensitive manual gap.
- Embedding integration refresh logic only in the old process would install old plugin and skill content during an upgrade.

### Discover a canonical GitHub release and construct fixed asset URLs

Use the existing blocking Rustls `reqwest` client with a TrueSpec user agent, bounded connect and request timeouts, and a redirect policy that permits HTTPS redirects only.
Query the official `releases/latest` API endpoint, reject drafts and prereleases, parse the `v<semver>` tag, and compare it with `CARGO_PKG_VERSION` using the `semver` crate.

Map the host to the same four target triples owned by `scripts/release-plan.mjs`.
On Linux, retain the installer's musl rejection.
Construct archive and checksum URLs from the verified tag, fixed repository, target, and filename instead of trusting arbitrary asset URLs from API data.

Production builds use only the official HTTPS endpoints.
Debug tests can inject a loopback fixture source through a test-only environment gate that release builds reject.

Alternatives considered:

- Parsing version components manually would mishandle prerelease and build metadata.
- Following arbitrary API-provided asset URLs would expand the runtime trust and redirect surface.
- Selecting from a mutable manifest before authenticating the release identity would make target choice less constrained.

### Bound and verify every downloaded input

Stream release metadata, checksum text, and archive bytes into explicit size limits.
Parse one strict hexadecimal SHA-256 digest from the sidecar, hash the archive while downloading, and reject mismatches before extraction.

Use `flate2` and `tar` in-process so the installed binary does not require external archive tools.
Inspect archive entries without unpacking them to the filesystem, accept exactly one regular-file executable at `truespec-<target>/truespec`, and reject links, duplicate executable entries, traversal, absolute paths, oversized content, or special files.
Copy only that entry into a uniquely named sibling file created with no-follow and create-new semantics.

Apply executable permissions, sync the staged file, and run it with `--version`.
The output must exactly equal the release version before the updater performs service or integration mutations.
Debug builds refuse public self-replacement so development executables are not silently converted into release installations.

Alternatives considered:

- Extracting the complete archive would unnecessarily expose README and license paths to archive traversal handling.
- Trusting the archive checksum without executing the staged binary would not prove host compatibility or package-version consistency.

### Separate long-running preparation from the maintenance window

Acquire a private user update lock before release discovery and hold it through activation.
A contender waits for the first updater and then re-evaluates the installed version, preventing stale concurrent replacement decisions.

Before stopping anything, the current process:

1. Resolves and validates the canonical executable and writable parent directory.
2. Discovers, downloads, verifies, stages, and executes the candidate when a newer version exists.
3. Loads the user-global integration selection.
4. Runs the staged new binary's hidden preflight against the final executable path.
5. Inspects service status and accepts only a stopped service with no active tailnet configuration or a healthy matching service with verifiable exposure.

Only then does it acquire the existing maintenance lock.
If the service was running, `pause_for_maintenance` gracefully stops the local daemon while retaining tailnet ownership configuration and the exact HTTPS port.
The maintenance lock blocks connectors and other clients from starting an old daemon during the replacement window.
Graceful shutdown drains in-flight HTTP work and interrupts connector long polling without ending any review.
Open browser tabs keep their current DOM and retry their ordinary polling against the restarted service, so queued server-side drafts and review history return automatically.
Text that has been typed into a composer but not queued remains browser-local and survives only while that tab is not reloaded or closed; the updater never navigates or reloads review tabs.

Alternatives considered:

- Running ordinary `down` would intentionally disable tailnet mode and remove the listener, forcing a larger and more failure-prone restoration.
- Holding maintenance during network download would unnecessarily block recovery if the running service exited during a slow request.

### Replace one exact executable and activate from the new binary

Canonicalize `current_exe`, require a regular file, and stage in its parent directory.
After maintenance begins, re-check the executable identity and preflight expectations, then atomically rename the staged executable over that exact path.
Sync the parent directory where supported so successful replacement survives a crash.

Invoke the newly installed executable's hidden activation phase while maintenance remains held.
The new binary reloads global configuration, regenerates all selected integrations with the final executable path, re-checks the preflight snapshots, and atomically replaces only generated integration artifacts.
The explicit `update` invocation supplies the same overwrite consent as `init --force`, while unrelated files and unselected integrations remain untouched.

After integration activation, release maintenance.
If the service was previously running, invoke the new binary to perform ordinary idempotent `up`.
Persisted tailnet configuration makes `up` reconcile the existing listener and same port without recreating ownership.
If the service was previously stopped, do not start it.

When the installed version is already current or newer, skip download and replacement but run integration preflight and repair from the current binary.

Alternatives considered:

- Rolling the executable back after the new process starts could reintroduce a binary that cannot read state touched by a future version.
- Replacing tailnet configuration from captured command-line values would duplicate private lifecycle rules and could overwrite a listener whose ownership changed.

### Keep activation failures explicit and rerunnable

All discovery, integrity, path, configuration, staged-binary, and service-ownership failures occur before maintenance and replacement.
Temporary files are removed on success and ordinary failure.

If integration activation races after replacement, retain the verified new binary, leave review state untouched, and report that `truespec update` should be rerun to repair generated artifacts.
If service restart fails, retain the new binary and refreshed integrations, report whether the prior mode was local or tailnet, and print the exact `truespec up` recovery command with the prior port when needed.
Do not claim the whole update succeeded when activation is partial.

This roll-forward policy avoids restoring an older executable after a potentially incompatible new binary has run.
The hidden activation phase remains idempotent so interruption at any point can be repaired.

### Extract integration-only planning from initialization

Refactor the artifact preflight and atomic file writer in `src/initialize.rs` into a reusable integration-only plan.
`InitPlan` continues to compose global configuration, optional repository configuration, integration artifacts, and workspace exclusion.
The updater composes only artifacts for integrations named in the existing global configuration and never writes repository files or changes the selected defaults.

The plan records existing bytes or absence for every generated path.
Activation revalidates those snapshots before writing, which turns concurrent file edits into an explicit recoverable failure instead of overwriting them after preflight.

### Test through local release fixtures and copied binaries

Add updater unit tests for semantic versions, target mapping, strict checksums, bounded downloads, archive entry validation, sibling staging, and replacement race checks.
Add CLI tests that copy the test binary into an isolated installation, patch an equal-length fixture version for a newer candidate, package it with the production archive layout, and serve release metadata and assets from a loopback HTTP fixture enabled only in debug builds.

Exercise:

- Successful replacement and exact version reporting.
- Already-current integration repair.
- Checksum, archive, version, permissions, unsupported-host, and malformed-release failures before mutation.
- A running local service restored from the copied new binary.
- A stopped service remaining stopped.
- An ongoing review retaining its identity, queued drafts, history, and connector binding across the maintenance pause.
- Tailnet-mode preservation with the existing fake Tailscale harness.
- Concurrent update serialization.
- Integration race and service-restart recovery output.
- Unchanged project files and review database bytes across success and failure.

Keep ordinary release tests aligned with the four target names and ensure public help exposes only the five product commands.

## Risks / Trade-offs

- [The archive checksum is published beside the archive and is not independent provenance] -> Restrict discovery and downloads to the official HTTPS release source, retain public GitHub attestations for out-of-band verification, and do not describe runtime checksum verification as attestation verification.
- [The process can be interrupted after replacement but before restart] -> Install only a fully validated executable, keep activation idempotent, preserve service configuration, and print rerunnable recovery commands.
- [An OpenCode connector can race service shutdown] -> Hold the maintenance lock across pause, replacement, and integration activation so startup refuses the old binary until the new path is installed.
- [Future integrations can add artifacts unknown to the old binary] -> Run both preflight and activation from the staged or installed new binary.
- [A package manager may own the executable path] -> Fail cleanly on unwritable paths and document that package-managed or source-managed installations should use their owning update mechanism.
- [Tests patch a copied binary's version marker] -> Confine the technique to isolated debug fixtures, require equal-length replacement, verify the copied binary before packaging, and never use fixture artifacts in release tests.

## Migration Plan

1. Add the updater, reusable integration plan, hidden handoff, tests, documentation, and OpenSpec deltas without changing package version or publishing a release.
2. Verify source, CLI, service, OpenCode, release, and strict OpenSpec gates on the exact implementation head.
3. Merge through the normal pull-request path.
4. Ship the command only in a separately authorized future release.
5. Existing installations continue using `install.sh` for the first upgrade to a version containing `truespec update`.
6. If updater defects are found before that release, fix them through the same reviewed path.
7. If defects are found after release, preserve published artifacts and roll forward with a newer patch release.
