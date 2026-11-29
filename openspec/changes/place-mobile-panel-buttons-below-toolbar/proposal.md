# Proposal

## Why

The collapsed Documents and Review controls must remain below the document toolbar on a phone without narrowing rendered Markdown.
Reviewers can scroll content away from the fixed controls, so the reading column should retain its original width.

## What Changes

- Position both narrow-viewport panel controls below the rendered document toolbar.
- Allow the fixed controls to overlay rendered Markdown while preserving the standard mobile reading width.
- Derive the vertical offset from measured toolbar geometry and refresh it after document rendering or viewport changes.
- Add browser geometry coverage and inspect phone and desktop captures.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `document-reading`: Require collapsed narrow-viewport panel controls to remain clear of the toolbar without reserving Markdown space.

## Impact

- Affects `web/app.css`, `web/app.js`, and `tests/browser.mjs`.
- Does not change panel dimensions, drawer behavior, safe-area handling, keyboard behavior, desktop layout, or standard mobile Markdown width.
