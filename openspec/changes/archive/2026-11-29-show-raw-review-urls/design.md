# Design

## Context

See `proposal.md` for motivation.
OpenCode's normal user-message surface preserves Markdown syntax literally, while raw URLs remain available for client or terminal link detection.

## Goals / Non-Goals

**Goals:**

- Emit raw canonical URLs in deterministic order.
- Preserve normal `resume: false` admission and no-browser behavior.
- Verify exact text and absence of model or assistant activity.

**Non-Goals:**

- Add labels, Markdown links, URL shortening, or a custom OpenCode renderer.
- Guarantee link activation behavior in every terminal.
- Keep the message out of future model context.

## Decisions

Use the selected canonical URL as the first line and append the local canonical URL only when it differs.
Continue using `session.prompt({ resume: false })` because it gives normal message placement without waking the agent loop.
Do not use synthetic descriptions because they are rendered as muted timeline notices.

## Risks / Trade-offs

- [Raw URLs are long] -> They are the only current no-reply representation that clients and terminals can recognize directly.
- [Link activation varies by client] -> TrueSpec emits valid absolute URLs and leaves rendering behavior to OpenCode and the terminal.
- [The message enters future model context] -> This remains an explicit user-approved trade-off.

## Migration Plan

Refresh the generated integration with `truespec init --integration opencode --force`.
Rollback restores compact Markdown syntax without changing service or review state.
