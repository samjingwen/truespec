# Proposal

## Why

OpenCode renders normal user messages as plain text, so Markdown link labels appear literally instead of becoming clickable.
Raw canonical URLs let OpenCode and the terminal recognize the destinations without launching a browser or starting an agent turn.

## What Changes

- Replace compact Markdown labels with raw canonical review URLs.
- In local mode, display the loopback URL once.
- In tailnet mode, display the tailnet URL first and loopback URL second.
- Preserve normal no-reply message admission, no browser launch, and future conversation context.
- Verify no model request or assistant turn occurs.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `connector-protocol`: Present raw review URLs in deterministic order for client and terminal link detection.

## Impact

- Affects the generated OpenCode plugin, isolated OpenCode tests, README guidance, and accepted connector protocol.
- Does not change protocol fields, service behavior, review routing, or connector persistence.
