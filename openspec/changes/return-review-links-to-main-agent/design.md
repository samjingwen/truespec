# Design

## Context

See `proposal.md` for motivation.
The OpenCode plugin currently validates review URLs, starts the delivery bridge, creates a child session, waits for its exact Markdown response, and publishes a non-resuming synthetic subagent notice to the parent.
OpenCode renders that parent notice as navigation metadata rather than its text, so the main conversation never displays the links.
OpenCode's documented command-plugin path supports admitting a prompt directly to the invoking session with the command's selected delivery mode.

## Goals / Non-Goals

**Goals:**

- Make command startup visible before attachment can block on service or connector work.
- Produce clickable assistant Markdown in the invoking conversation.
- Preserve initialization ordering, URL validation, no-browser behavior, and busy-session delivery semantics.
- Remove review-link child sessions and their completion notices.

**Non-Goals:**

- Add a custom OpenCode TUI renderer.
- Change review attachment, connector transport, or feedback-batch delivery.
- Eliminate the model request used to produce assistant-rendered Markdown.
- Guarantee arbitrary model output beyond a narrow instruction and deterministic integration coverage.

## Decisions

### Admit an immediate non-resuming startup notice

Before running attachment, the command admits one synthetic message with the visible description `Starting TrueSpec review...` and `resume: false`.
The message uses TrueSpec metadata rather than subagent metadata, so OpenCode renders it as an ordinary notice without child navigation or an agent wake.
Argument validation remains first, so an invalid command does not announce a review that will not start.

### Prompt the invoking session after initialization succeeds

After attachment, canonical URL validation, binding persistence, and delivery bridge startup, the command submits the exact-format review-link instruction through `ctx.session.prompt` using the invoking session ID.
It forwards the command invocation's delivery mode so OpenCode can steer an idle turn or queue behind active work using its normal session semantics.
The prompt requests the same exact Local or Tailnet and Local Markdown line and forbids tools, fences, or explanation.

This replaces child creation, child waiting, response inspection, synthetic subagent metadata, and notice retries.
The main assistant response becomes the user-visible result.

### Use the standard command-plugin path instead of a renderer

A custom TUI renderer could expose synthetic text deterministically, but it would couple TrueSpec to another OpenCode plugin surface and would not make the links an assistant response.
Resuming the existing subagent notice would retain an unnecessary child and require a second model turn to relay its output.
Direct parent prompting is the documented OpenCode V2 command pattern and requires one model turn.

## Risks / Trade-offs

- [The selected model adds text or calls a tool] -> Keep the instruction exact and narrow, retain deterministic provider coverage, and avoid presenting unvalidated URLs to the prompt.
- [The invoking session is already active] -> Forward OpenCode's command delivery mode instead of forcing an out-of-band wake.
- [Attachment fails after the startup notice] -> Let the command surface its existing actionable error and do not submit a link prompt.
- [Repeated command invocations create repeated startup notices and assistant link responses] -> Treat each explicit invocation as a new observable command attempt while reusing the same review binding.

## Migration Plan

1. Install the updated TrueSpec binary.
2. Refresh generated OpenCode files with `truespec init --integration opencode --force`.
3. Run `/reload` if OpenCode has not already observed the generated plugin change.
4. Rollback restores child-session link delivery and requires the same forced integration refresh.
