# Design

## Context

See `proposal.md` for motivation.
OpenCode assistant messages render Markdown links, while plugin-created user and synthetic messages do not provide compact clickable labels.
OpenCode's public session API supports child creation, direct child prompting, waiting for idle, and parent notices with subagent navigation metadata.

## Goals / Non-Goals

**Goals:**

- Produce exact clickable assistant Markdown.
- Start link generation only after review attachment, URL validation, binding persistence, and bridge startup complete.
- Provide a parent notice that navigates to the child response.
- Preserve canonical URL validation and no-browser behavior.

**Non-Goals:**

- Avoid model cost or child-session history.
- Guarantee output from arbitrary models beyond a strict instruction and test fixture.
- Add a custom OpenCode renderer.

## Decisions

Create a child session with the current session as parent after the review is completely initialized and its delivery bridge has started.
Prompt the child with the exact Markdown inside dedicated delimiters and instruct the model to return only that line without tools, fences, or explanation.
Wait for the child to become idle.
Read the completed assistant text and require exact equality with the validated Markdown link line before notifying the parent.

After completion, admit a non-resuming parent synthetic notice whose metadata uses OpenCode's subagent source, child ID, agent, and completed state.
OpenCode renders that notice as navigation to the child session.
Use a deterministic notice ID and bounded exponential retries so transient admission failures reconcile idempotently.
The deterministic provider fixture recognizes the delimiters and returns the enclosed Markdown verbatim.

## Risks / Trade-offs

- [A model ignores the exact-format instruction] -> Keep the instruction narrow and verify deterministic integration behavior.
- [The command costs tokens and adds a turn] -> This is the user-selected trade-off for clickable assistant Markdown.
- [The child creation or model call fails] -> Log one bounded warning and do not publish a misleading completion notice.
- [The child returns extra or altered text] -> Reject the result and do not publish parent navigation.
- [Parent notice admission fails transiently] -> Retry idempotently three times with bounded backoff.
- [Review startup fails] -> Never create the child because all review initialization and URL checks precede child creation.

## Migration Plan

Refresh the generated integration with `truespec init --integration opencode --force`.
Rollback restores raw no-reply URLs.
