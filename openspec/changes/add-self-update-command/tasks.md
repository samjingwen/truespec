# Tasks

## 1. Reusable Integration Activation

- [x] 1.1 Extract generated-artifact snapshot, preflight, and atomic apply behavior from `InitPlan` into a reusable plan, and verify unit tests cover matching files, missing files, forced replacement, concurrent edits, and partial-install repair.
- [x] 1.2 Add an integration-only plan that loads the existing global selection and renders artifacts for an explicit final binary path, and verify unit tests cover selected, empty, duplicate, unknown, and invalid global configurations without repository writes.

## 2. Secure Release Preparation

- [x] 2.1 Add `semver`, `flate2`, and `tar` through Cargo and implement stable-release parsing plus the four-target host map, and verify focused tests cover equal, newer, older, prerelease, malformed, unsupported, and musl cases.
- [x] 2.2 Implement the bounded official HTTPS release client, strict sidecar parser, checksum streaming, HTTPS-only redirects, and debug-only loopback fixture gate, and verify focused tests reject malformed metadata, drafts, prereleases, insecure redirects, oversized bodies, and digest mismatches.
- [x] 2.3 Implement strict single-entry archive inspection and sibling executable staging, and verify focused tests reject traversal, absolute paths, links, special files, duplicates, missing entries, oversized executables, incompatible execution, and version mismatches.
- [x] 2.4 Implement the private update lock, canonical installed-path checks, same-filesystem staging, atomic replacement, cleanup, and directory synchronization, and verify focused tests cover concurrent contenders, path races, symlinks, permissions, interrupted staging, and exact-path replacement.

## 3. Public Command and New-binary Handoff

- [x] 3.1 Add public zero-argument `truespec update` plus hidden versioned preflight and activation handoff commands, and verify CLI tests expose exactly `init`, `update`, `up`, `status`, and `down` while hiding all handoff arguments.
- [x] 3.2 Implement staged-new-binary preflight and installed-new-binary integration activation against the final executable path, and verify isolated CLI tests cover successful refresh, no selected integrations, already-current repair, newer-local no-downgrade behavior, and concurrent integration edits.
- [x] 3.3 Add copied-binary and loopback-release end-to-end fixtures, and verify a newer packaged fixture replaces only the copied executable, reports its exact version, works outside a repository, and never contacts GitHub during tests.
- [x] 3.4 Add pre-replacement failure end-to-end cases for malformed releases, checksum and archive failures, version mismatch, unwritable installation, unsupported host, and debug-build refusal, and verify executable, integration, service, project, and review-state bytes remain unchanged.

## 4. Service-preserving Update Transaction

- [x] 4.1 Coordinate update preparation with maintenance pause, atomic replacement, integration activation, and conditional restart, and verify end-to-end tests keep a stopped service stopped, restore a healthy local-only service, and resume the same ongoing review with its queued drafts, history, and connector binding.
- [x] 4.2 Preserve verified tailnet configuration and listener ownership across maintenance, and verify the fake-Tailscale service harness restores readiness on the same HTTPS port without mutating unrelated Serve configuration.
- [x] 4.3 Reject incompatible, colliding, unresponsive, or unverifiable service owners before replacement, and verify service tests prove no signal, executable change, integration write, or listener mutation occurs.
- [x] 4.4 Implement roll-forward diagnostics after replacement, and verify tests cover integration activation races, service restart failures, exact local and tailnet recovery commands, idempotent reruns, and concurrent update serialization.

## 5. Documentation and Integrated Verification

- [x] 5.1 Update `README.md` with the first-upgrade boundary, `truespec update` behavior, ongoing-review maintenance pause and browser-local composer caveat, integrity model, supported installations, recovery commands, and source/package-manager limitations, and verify every documented command matches CLI help.
- [x] 5.2 Update `AGENTS.md` and release tests for the five-command public surface and shared target mapping, and verify public-data scans find no private paths, hostnames, credentials, logs, databases, screenshots, or runtime state.
- [x] 5.3 Run `cargo fmt --check`, `cargo clippy --locked --all-targets -- -D warnings`, `cargo test --locked`, `node tests/installer.mjs`, `node tests/release.mjs`, `node tests/opencode.mjs`, `openspec validate --all --strict`, and `git diff --check`, and record exact-head results.
- [x] 5.4 Review the complete base-to-head diff with the installed Hardlook workflow, address accepted findings, rerun invalidated checks, and record review coverage and limitations for delivery.

## Workflow follow-up

- Archive the completed OpenSpec change only after implementation, hosted checks, review, merge, and the project's archive requirements are satisfied.
- Ship `truespec update` only through a separately authorized future release.
