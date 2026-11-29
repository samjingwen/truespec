# Tasks

## 1. Deliver Review Links in the Main Conversation

- [x] 1.1 Extend `tests/opencode.mjs` to reproduce the child-only result and verify an immediate `Starting TrueSpec review...` notice, exact parent assistant links, no review-link child session, no subagent completion notice, and preserved local, tailnet, reattachment, and delivery behavior.
- [x] 1.2 Replace the OpenCode plugin's review-link child flow with a non-resuming startup notice and a parent-session prompt that forwards command delivery, then verify the focused OpenCode integration test passes.
- [x] 1.3 Update the README OpenCode workflow and upgrade guidance for startup feedback and main-conversation links, then verify every documented command matches the implemented interface.

## 2. Integration Verification

- [x] 2.1 Run the ordinary Rust and strict OpenSpec gates plus the OpenCode integration gate, review the complete base-to-head diff with Hardlook, and verify no private URL, identity, local path, log, screenshot, or generated runtime state is included.
