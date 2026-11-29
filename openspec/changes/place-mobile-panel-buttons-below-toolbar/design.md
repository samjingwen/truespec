# Design

## Context

See `proposal.md` for motivation.
The narrow layout fixes both edge controls to a constant offset below the app header, while the sticky document toolbar has responsive content and a variable rendered height.
A larger constant offset can still fail when the path or actions wrap, and moving the controls into normal flow would make them unavailable after scrolling.

## Goals / Non-Goals

**Goals:**

- Keep both fixed edge controls below the actual toolbar bottom.
- Keep document content horizontally and vertically clear of the controls.
- Preserve fixed access while reading, safe-area math, drawer behavior, and desktop geometry.

**Non-Goals:**

- Resize or redesign the controls.
- Move controls into the document toolbar or normal scroll flow.
- Change toolbar content or panel interaction behavior.

## Decisions

### Measure the toolbar offset after rendering

After a document renders, compute the toolbar bottom relative to the reader top and publish that value as a root CSS custom property.
Refresh the measurement on layout-viewport and visual-viewport resize events.
Keep a CSS fallback for the short interval before the first document renders.

### Reserve a narrow-viewport control lane

Place the controls one half rem below the measured toolbar boundary.
Use three rem inline reader padding so neither control overlaps the reading column while fixed.
Increase the first prose block margin enough to fit the controls and matching gaps before the heading.

## Risks / Trade-offs

- [A toolbar wraps after a viewport change] -> Recompute its offset on both resize surfaces.
- [The narrower reading column adds line wraps] -> Limit the inset to narrow layouts and retain the existing desktop reader dimensions.
- [No document has rendered yet] -> Use a conservative CSS offset until measured geometry is available.
