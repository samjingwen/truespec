# Design

## Context

See `proposal.md` for motivation and `specs/document-annotations/spec.md` for behavior.
The current disclosure state belongs to the general-feedback form, hides only its body, and persists in local storage.
The global send actions and message footer are sibling elements below that form.
Accepted behavior currently keeps send controls available while the composer is collapsed, so both the specification and browser coverage must change together.

## Goals / Non-Goals

**Goals:**

- Recover the full composer-and-actions height for reading the chronological feed.
- Preserve every draft, typed value, enabled-state calculation, and retry guarantee.
- Keep active status and error feedback visible even when actions are hidden.
- Make the broader disclosure scope clear to assistive technology.
- Preserve the existing local preference across upgrade and reload.

**Non-Goals:**

- Change submission batching, review history, agent progress, or ending semantics.
- Auto-submit, discard, or mark hidden feedback complete.
- Collapse the Review panel itself or change its desktop and mobile drawer behavior.
- Add new motion beyond the existing chevron transition.

## Decisions

### Share one disclosure state across composer and handoff

Keep the existing form and footer structure, but make the current disclosure state control both the general-composer body and the global handoff element.
The compact form strip remains the visual anchor for the chevron.
The button's `aria-controls` value references both controlled regions, and its copy becomes **Hide feedback controls** or **Show feedback controls**.

This avoids a larger HTML restructuring and preserves form behavior, IDs, and event ownership.
Keeping the send actions visible was rejected because it does not provide the requested reading space.

### Remove an empty collapsed footer

Hide the handoff whenever the review is read-only or feedback controls are collapsed.
Hide the footer itself while collapsed only when both status and error messages are absent.
If an active message exists, reveal the footer for that message without restoring the send buttons.

Centralize footer visibility synchronization and call it whenever status text, error text, review state, or disclosure state changes.
This prevents a blank bordered footer from consuming the space the collapse action is meant to recover.

### Indicate every kind of hidden pending work

Treat pending general text or any unsent feed draft as hidden pending feedback.
The chevron retains the existing visual dot and adds **pending feedback** to its accessible label when either kind exists.
Draft and button enabled states remain calculated while hidden so expansion immediately restores accurate controls.

Only tracking general text was rejected because hidden send actions also affect line, paragraph, list, section, and selection drafts.

### Preserve preference compatibility

Retain the existing local-storage key even though the concept expands from composer disclosure to feedback-control disclosure.
Existing users therefore keep their preference without migration or a one-time visual jump.

## Risks / Trade-offs

- [Reviewers may overlook queued drafts while controls are hidden] -> Include all unsent drafts in the pending dot and accessible label.
- [A hidden footer may also hide important failure feedback] -> Reveal the message-only footer whenever status or error text is active.
- [Two controlled regions can drift out of sync] -> Update composer body, handoff, footer, labels, and pending state through one disclosure synchronization path.
- [Saved collapsed state changes meaning after upgrade] -> Preserve it intentionally because the user asked for the stronger space-saving behavior.

## Migration Plan

No data or configuration migration is required.
The existing local preference key remains valid, and rollback restores the previous narrower collapse behavior.
