# Document Annotations Delta

## MODIFIED Requirements

### Requirement: Queue feedback without an annotation

An open review SHALL provide a collapsible feedback action tray containing the general-feedback composer and global send controls.
The disclosure control SHALL expose its state and remain operable with pointer, keyboard, and touch input.
Collapsing SHALL hide the composer and send controls while preserving pending text and queued drafts.
Feedback submitted from the general composer SHALL have no document path, source range, or annotation target.

#### Scenario: Queue general feedback

- **WHEN** the reviewer types general feedback and presses Enter
- **THEN** the text clears and a dashed draft is appended to the chronological feed without a Draft badge
- **AND** the status message reads **Comment queued.**

#### Scenario: Write multiple lines or recover from failure

- **WHEN** the reviewer presses Shift+Enter in the general feedback box
- **THEN** a newline is inserted without queuing the text
- **AND** if queuing or submission fails, the typed text or its resulting draft remains available to retry

#### Scenario: Send typed general feedback directly

- **WHEN** the expanded general feedback box contains non-empty text and the reviewer chooses **Send**
- **THEN** the text is submitted in the same batch as any queued drafts without requiring Enter first
- **AND** the text box clears only after submission succeeds
- **AND** **Send** is enabled while that text is available

#### Scenario: Reveal the composer disclosure control

- **WHEN** a pointer hovers the action-tray separator, keyboard focus reaches its control, or a touch layout displays the tray
- **THEN** a labeled hide or show icon button is visible
- **AND** the control exposes the current expanded state and the content it controls

#### Scenario: Collapse the feedback action tray

- **WHEN** the reviewer hides the feedback controls
- **THEN** the textarea, keyboard hint, **Send**, and **Send and End** are hidden
- **AND** the chronological feed receives the recovered vertical space
- **AND** active status or error messages remain visible

#### Scenario: Collapse pending general feedback

- **WHEN** the reviewer hides controls while general text or unsent drafts remain
- **THEN** the pending work remains unchanged
- **AND** the compact control indicates pending feedback visually and through its accessible label
- **AND** showing the controls restores the same text, drafts, send availability, and textarea focus

#### Scenario: Restore the composer preference

- **WHEN** the reviewer reloads after changing the feedback-controls disclosure state
- **THEN** the browser restores that local preference
- **AND** the remaining disclosure control can always restore the action tray
