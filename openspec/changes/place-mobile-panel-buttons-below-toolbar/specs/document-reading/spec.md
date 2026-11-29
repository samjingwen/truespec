# Document Reading Delta

## ADDED Requirements

### Requirement: Keep narrow panel controls clear of reading content

On narrow viewports, the viewer SHALL keep collapsed Documents and Review controls fixed below the document toolbar and outside the document reading column.
It SHALL adapt their shared vertical position to the rendered toolbar height without changing drawer interaction or safe-area behavior.

#### Scenario: Read with both narrow panels closed

- **WHEN** a reviewer reads a document on a narrow viewport with Documents and Review closed
- **THEN** both edge controls are aligned below the toolbar
- **AND** neither control covers the toolbar, the first document block, or the horizontal reading column

#### Scenario: Adapt to responsive toolbar geometry

- **WHEN** the rendered toolbar height changes after document rendering or a viewport resize
- **THEN** both edge controls retain their shared gap below the toolbar
- **AND** the document remains clear of the fixed controls
