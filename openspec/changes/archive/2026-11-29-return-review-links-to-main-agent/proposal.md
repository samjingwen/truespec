# Proposal

## Why

`/truespec-review` currently leaves the clickable review links in a child session and shows only a generic completion notice in the main conversation.
Reviewers need immediate startup feedback and the usable links in the conversation where they invoked the command.

## What Changes

- Show a concise `Starting TrueSpec review...` notice in the invoking conversation before attachment work begins.
- Return the validated Local or Tailnet and Local Markdown links through an assistant response in the invoking conversation.
- Remove the review-link child session and its subagent completion notice.
- Preserve exact URL validation, binding persistence, bridge startup ordering, and no-browser behavior.
- Update OpenCode integration coverage and public workflow documentation for the main-conversation flow.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `connector-protocol`: Change review-link presentation from a child conversation to startup feedback followed by a clickable assistant response in the invoking conversation.

## Impact

- Affects the generated OpenCode plugin in `.opencode/plugins/truespec/`, its installed copy, and `tests/opencode.mjs`.
- Updates the OpenCode workflow in `README.md`.
- Existing installations must refresh the generated OpenCode integration with `truespec init --integration opencode --force`.
- Does not change connector transport, browser URLs, review state, or the public TrueSpec command surface.
