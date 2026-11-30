# Design

## Context

See `proposal.md` for motivation and `specs/release-distribution/spec.md` for the release contract.
TrueSpec is one Rust binary at package version `0.1.0`, has no existing tags or GitHub Releases, and currently documents only `cargo install`.
The repository already pins GitHub Actions by commit and validates on Ubuntu with Rust 1.95.0.
The first release needs four native targets, but does not need a general package-publishing framework.

## Goals / Non-Goals

**Goals:**

- Keep the complete release definition reviewable in this repository.
- Produce native artifacts for the four selected macOS and GNU/Linux targets.
- Verify artifact integrity in the installer and expose independent checksum and provenance verification.
- Keep release publication behind an explicit matching version tag.
- Give repository write and attestation permissions only to the publishing job.
- Improve production optimization without sacrificing portable CPU support or crash diagnostics.

**Non-Goals:**

- Publish the crate to crates.io or add Homebrew, npm, MSI, or PowerShell installers.
- Support Windows, Alpine Linux, musl Linux, or glibc older than 2.35 in the first release.
- Add automatic version bumps, changelog generation, or release-on-merge behavior.
- Add an in-product updater or change TrueSpec runtime behavior.
- Depend on a third-party Rust release orchestrator.

## Decisions

### Own a four-target GitHub Actions workflow

Maintain `.github/workflows/release.yml` directly.
The plan job reads the Cargo package version and emits one matrix entry for each supported native runner:

- `aarch64-apple-darwin` on `macos-15`
- `x86_64-apple-darwin` on `macos-15-intel`
- `aarch64-unknown-linux-gnu` on `ubuntu-22.04-arm`
- `x86_64-unknown-linux-gnu` on `ubuntu-22.04`

Each build job installs official Rust 1.95.0 through the runner's existing rustup, builds with `--locked --profile dist`, runs the target binary, and invokes a checked-in packaging script.
This removes cargo-dist's mutable bootstrap and generated permission model while keeping the release graph small enough to audit directly.

### Restrict permissions by job

Set workflow permissions to `contents: read`.
Build and planning jobs receive no write token.
Only the final host job receives `contents: write`, `id-token: write`, and `attestations: write`.
Every external action remains pinned to a full commit SHA and every checkout disables persisted credentials.

### Ship four explicit target triples

Use gzip-compressed Unix archives named `truespec-<target>.tar.gz`.
Each archive contains `truespec`, `README.md`, and `LICENSE`.
Native Ubuntu 22.04 runners establish glibc 2.35 as the first Linux baseline.
Musl, older glibc, and Windows remain separate compatibility projects because each needs its own runtime and end-to-end validation.

### Optimize portable production binaries

Set `codegen-units = 1` and `lto = "thin"` in the Cargo release profile, then make the `dist` profile inherit it.
Retain Cargo's release defaults for panic unwinding, symbols, debug information, and optimization level.

Do not use `target-cpu=native` because each archive must run across its target architecture.
Do not adopt panic aborts, symbol stripping, alternative allocators, or profile-guided optimization without separate reliability evidence and representative benchmarks.

### Publish one strict shell installation path

Maintain a portable `install.sh` in the repository.
The installer selects the host target, downloads the matching archive and checksum, verifies with `sha256sum`, macOS `shasum`, or OpenSSL, and only then atomically replaces the executable in `~/.local/bin`.
It streams only the exact expected executable from the verified archive instead of extracting arbitrary entries.
README guidance identifies the installation directory and PATH requirement, shows the `releases/latest/download/install.sh` command, and retains locked source installation as a fallback.

### Generate release metadata in the repository

A checked-in plan script owns the target matrix and rejects a tag that does not exactly match the Cargo package version.
A packaging script creates deterministic archive names and SHA-256 sidecars.
A manifest script verifies every expected archive and sidecar, writes `dist-manifest.json`, creates `sha256.sum`, and renders release notes.
Tests exercise these scripts without network or release side effects.

### Attest before publishing

The host job downloads all four build artifacts, adds `install.sh`, and generates final metadata.
It attests archives, sidecars, the installer, manifest, and aggregate checksum with GitHub's commit-pinned first-party action before creating the GitHub Release.
The workflow fails rather than replacing an existing release.
README verification uses ordinary SHA-256 tools and `gh attestation verify --repo samjingwen/truespec`.

### Separate validation from publication

Pull requests run only the plan and release-script tests.
A `v*.*.*` tag starts builds, but the plan job rejects it unless it exactly matches the Cargo package version.
The first release tag is `v0.1.0`.
Creating or pushing that tag remains a separate operation after the implementation pull request is merged, hosted checks pass, and the exact release commit is confirmed.

## Risks / Trade-offs

- [Owned workflow logic can drift] -> Keep target and artifact definitions in checked-in scripts and cover them with release tests.
- [A Linux binary requires a newer glibc than a user's host] -> Build natively on Ubuntu 22.04, document glibc 2.35, and run the downloaded binary before replacing an existing installation.
- [The installer is fetched through a pipe] -> Use strict HTTPS and redirect protocols, publish checksums and attestations, and document direct installer verification.
- [A tag starts an incorrect release] -> Require exact Cargo-version matching and exact commit confirmation before pushing the immutable tag.
- [A workflow failure leaves partial release state] -> Create the release only after all builds, metadata generation, and attestations succeed.
- [Intel macOS or ARM Linux runner availability changes] -> Keep runners explicit and fail rather than silently omit an architecture.

## Migration Plan

1. Merge the owned release workflow, scripts, OpenSpec change, and README updates without creating a tag or release.
2. Confirm `master` equals the reviewed merge commit, package version remains `0.1.0`, no `v0.1.0` tag or release exists, and all required hosted checks pass.
3. Obtain explicit release authorization for that exact commit, create the annotated `v0.1.0` tag, and push only that tag.
4. Wait for the release workflow, then perform the post-publication artifact, checksum, attestation, installer, and version checks.
5. If publication fails before a public release is usable, preserve the failure and repair through a reviewed change.
6. If a public release is already consumed, leave its tag and assets immutable and roll forward with a new patch version.
