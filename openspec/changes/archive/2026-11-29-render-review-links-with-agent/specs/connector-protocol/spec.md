# Connector Protocol Delta

## MODIFIED Requirements

### Requirement: Present review URLs in the coding conversation

An installed integration SHALL create a child agent session that returns an exact Markdown-only response containing the available review links.
The parent conversation SHALL receive a completion notice that navigates to that child.
It SHALL NOT launch a browser automatically.

#### Scenario: Present a local review URL

- **WHEN** an integration opens a review in local mode
- **THEN** the child assistant response contains exactly `[Local](<loopback-review-url>)`
- **AND** the label links to the canonical loopback review URL

#### Scenario: Present tailnet and local review URLs

- **WHEN** an integration opens a review in tailnet mode
- **THEN** the child assistant response contains exactly `[Tailnet](<tailnet-review-url>) · [Local](<loopback-review-url>)`
- **AND** each label links to its canonical review URL

#### Scenario: Admit links without an agent turn

- **WHEN** an integration presents review links
- **THEN** OpenCode issues a model request and stores the resulting assistant response
- **AND** the instruction and response remain in the child conversation history

#### Scenario: Navigate from the parent to review links

- **WHEN** the review-link child becomes idle after responding
- **THEN** the parent receives a completion notice associated with that child session
- **AND** activating the notice opens the child conversation

#### Scenario: Present URLs without launching a browser

- **WHEN** an integration opens or resumes a review in local or tailnet mode
- **THEN** it leaves browser navigation under the user's control
- **AND** it does not invoke an operating-system browser launcher
