# Document Reading Delta

## ADDED Requirements

### Requirement: Keep narrow panel controls clear of the toolbar

On narrow viewports, the viewer SHALL keep collapsed Documents and Review controls fixed below the document toolbar.
It SHALL adapt their shared vertical position to the rendered toolbar height without narrowing the standard Markdown reading column or changing drawer interaction and safe-area behavior.

#### Scenario: Read with both narrow panels closed

- **WHEN** a reviewer reads a document on a narrow viewport with Documents and Review closed
- **THEN** both edge controls are aligned below the toolbar
- **AND** neither control covers the path or annotation action
- **AND** rendered Markdown retains the standard narrow-viewport width even when the controls overlay it

#### Scenario: Adapt to responsive toolbar geometry

- **WHEN** the rendered toolbar height changes after document rendering or a viewport resize
- **THEN** both edge controls retain their shared gap below the toolbar
- **AND** the Markdown reading width remains unchanged
