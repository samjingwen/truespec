# Project Initialization Delta

## MODIFIED Requirements

### Requirement: Keep the public CLI focused

Normal TrueSpec help SHALL expose `init`, `update`, `up`, `status`, `down`, help, and version as the complete user command surface.
Daemon internals, update handoff operations, integration transport, and browser API operations SHALL remain versioned but hidden from normal user help.

#### Scenario: Inspect command help

- **WHEN** a user runs `truespec --help`
- **THEN** the output presents repository initialization, self-update, and shared-service lifecycle commands
- **AND** it does not advertise daemon internals, update handoff operations, viewer reset, manual inbox, relink, setup, or connector transport commands
