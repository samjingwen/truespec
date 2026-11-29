# Proposal

## Why

The collapsed Documents and Review controls still overlap the document toolbar on a phone, obscuring the path and annotation controls.
They need a dedicated responsive position that remains clear when toolbar height changes.

## What Changes

- Position both narrow-viewport panel controls below the rendered document toolbar.
- Reserve horizontal and vertical reading space so the fixed controls do not cover the first heading or scrolled document content.
- Derive the vertical offset from measured toolbar geometry and refresh it after document rendering or viewport changes.
- Add browser geometry coverage and inspect phone and desktop captures.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `document-reading`: Require collapsed narrow-viewport panel controls to remain clear of the toolbar and document reading column.

## Impact

- Affects `web/app.css`, `web/app.js`, and `tests/browser.mjs`.
- Does not change panel dimensions, drawer behavior, safe-area handling, keyboard behavior, or desktop layout.
