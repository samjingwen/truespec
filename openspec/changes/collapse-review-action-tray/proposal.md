# Proposal

## Why

The general-feedback collapse control currently leaves the global send actions visible, so it recovers little vertical space for reading long comment histories and agent replies.
Treating the whole feedback action tray as one disclosure gives reviewers a focused reading mode without losing drafts or typed feedback.

## What Changes

- Expand the existing disclosure control to hide the general-feedback textarea, hint, **Send**, and **Send and End** together.
- Keep the compact chevron available so the complete action tray can always be restored.
- Remove empty footer space while collapsed, but continue showing active status or error messages.
- Preserve typed general feedback, queued line and scope drafts, enabled-state calculations, and the saved local collapse preference.
- Indicate hidden pending feedback when either the textarea or chronological feed contains unsent work.
- Rename accessible disclosure copy from general-feedback wording to **Hide feedback controls** and **Show feedback controls**.
- Update desktop, phone, keyboard, persistence, pending-feedback, submission, retry, and layout coverage.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `document-annotations`: Make the disclosure control collapse the whole review action tray instead of only the general-feedback body.

## Impact

- Changes the embedded browser structure and behavior in `web/index.html`, `web/app.js`, and `web/app.css`.
- Updates browser integration coverage in `tests/browser.mjs`.
- Changes no review state, connector protocol, source adapter, database schema, or public CLI command.
