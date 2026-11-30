# Tasks

## 1. Configure Reproducible Release Distribution

- [x] 1.1 Add the Thin-LTO `dist` profile, strict `install.sh`, release-plan script, native packaging script, and manifest generator; verify their focused tests cover the exact four targets, matching version tags, checksums, metadata, successful installation, unsupported hosts, and failed-checksum preservation.
- [x] 1.2 Add the owned release workflow with pinned Rust 1.95.0, commit-pinned actions, read-only default permissions, host-only publishing permissions, four native runners, tag-gated builds, attestations, and immutable GitHub Release creation; verify pull requests only run the plan and no Windows or third-party release tooling exists.
- [x] 1.3 Build and package the host target through the owned scripts, extract the archive into an isolated directory, and verify it includes the expected binary and public files while `truespec --version` reports `0.1.0`.

## 2. Document Secure Prebuilt Installation

- [x] 2.1 Rewrite the README installation and upgrade path to lead with the strict-HTTPS `install.sh`, identify `~/.local/bin` and supported targets, retain locked source installation, and verify every documented install and version command matches owned release artifact names and behavior.
- [x] 2.2 Document direct archive checksum and `gh attestation verify` workflows plus the glibc 2.35 and first-release limitations, and verify the examples against a locally generated `v0.1.0` manifest.

## 3. Integration Verification and Delivery

- [x] 3.1 Run formatting, Clippy, all Rust tests, installer and release tests, strict OpenSpec validation, release-plan checks, a host release build, and `git diff --check`; preserve and resolve any failure before delivery.
- [x] 3.2 Review the complete base-to-head diff with Hardlook, audit owned workflow permissions and public data, confirm no tag or GitHub Release was created, and rerun every invalidated check after accepted fixes.
- [ ] 3.3 Push the exact verified head, open the implementation pull request with release decisions and limitations, and merge only after `Quality`, `Browser and OpenCode`, `Release / Plan`, and every review conversation pass.

## Workflow follow-up

- After the implementation merge is synchronized, confirm `master`, `origin/master`, package version `0.1.0`, and the intended release commit all agree while `v0.1.0` remains absent.
- Obtain explicit authorization for that exact release commit, create and push only the annotated `v0.1.0` tag, and do not move it after publication.
- Require the owned release workflow to pass, then verify the GitHub Release contains all four archives, SHA-256 sidecars, shell installer, manifest, and attestations.
- In an isolated home on a supported host, verify the downloaded checksum and attestation, run the published installer, and confirm the installed `truespec --version` reports `0.1.0`.
- Preserve failed release evidence and use a reviewed corrective change or a new patch version instead of mutating a consumed release.
