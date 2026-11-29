# Proposal

## Why

OpenCode renders plugin-created user messages as plain text, so neither Markdown labels nor raw URLs reliably provide compact clickable links.
A child agent session can return normal assistant Markdown, and a parent completion notice can navigate to that child.

## What Changes

- After the chosen review is initialized, validated, bound, and bridged, create a child session and prompt it for an exact Markdown-only review-link response.
- Render **Tailnet** and **Local** links in tailnet mode and **Local** in local mode.
- Publish a parent completion notice that opens the child session.
- Keep automatic browser launching disabled.
- Document model cost, child-session navigation, and child-history effects.
- Verify the deterministic provider fixture returns the exact assistant Markdown.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `connector-protocol`: Present review links through an intentional agent-rendered assistant response.

## Impact

- Affects the OpenCode plugin, integration tests, README, and connector contract.
- Does not change protocol fields, service behavior, review routing, or connector persistence.
