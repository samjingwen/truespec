# Design

## Context

See `proposal.md` for motivation.
The narrow layout fixes both edge controls below the app header, while the sticky document toolbar has responsive content and a variable rendered height.
The measured toolbar offset keeps controls clear of its path and annotation action.
The initial implementation also reserved wide side gutters and a large first-block margin, but the controls may overlay scrollable Markdown and should not reduce its reading width.

## Goals / Non-Goals

**Goals:**

- Keep both fixed edge controls below the actual toolbar bottom.
- Preserve the standard narrow-viewport Markdown width.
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

### Let controls overlay scrollable Markdown

Place the controls one half rem below the measured toolbar boundary.
Retain the original narrow reader padding and first-block margin instead of reserving a control lane.
The controls may overlay Markdown at the viewport edges because the reviewer can scroll affected content to another position.

## Risks / Trade-offs

- [A toolbar wraps after a viewport change] -> Recompute its offset on both resize surfaces.
- [Fixed controls can overlap rendered Markdown] -> Preserve scrolling so reviewers can move covered content while retaining the full reading width.
- [No document has rendered yet] -> Use a conservative CSS offset until measured geometry is available.
