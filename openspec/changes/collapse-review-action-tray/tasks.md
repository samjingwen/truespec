# Tasks

## 1. Collapse the Complete Feedback Action Tray

- [x] 1.1 Update browser end-to-end coverage to require the disclosure to hide the textarea, hint, **Send**, **Send and End**, and empty footer space while preserving typed text, queued drafts, active messages, pending indication, preference persistence, accessibility, and restored focus; preserve the pre-fix failure at desktop and phone widths.
- [x] 1.2 Implement one synchronized feedback-controls disclosure across the general composer, handoff, and message footer, then rebuild the embedded assets and verify the focused browser scenarios pass with visual inspection at desktop and phone widths.

## 2. Integration Verification and Delivery

- [x] 2.1 Run formatting, Clippy, all Rust tests, a locked build, browser integration, strict OpenSpec validation, the Impeccable detector, and `git diff --check`; review the complete diff with Hardlook, audit public-data boundaries, and rerun every invalidated check after accepted fixes.
- [x] 2.2 Push the exact verified head, open the implementation pull request with behavior decisions and visual evidence, and merge only after `Quality`, `Browser and OpenCode`, `Release / Plan`, and every review conversation pass.
