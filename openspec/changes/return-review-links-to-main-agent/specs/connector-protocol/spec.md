# Connector Protocol Delta

## MODIFIED Requirements

### Requirement: Present review URLs in the coding conversation

An installed integration SHALL show a concise startup notice in the invoking conversation before beginning review attachment.
After attachment, URL validation, binding persistence, and bridge startup succeed, it SHALL request and store an exact Markdown-only assistant response containing the available review links in that same conversation.
It SHALL NOT create a child session for review links or launch a browser automatically.

#### Scenario: Show review startup feedback

- **WHEN** a reviewer invokes the review command without arguments
- **THEN** the invoking conversation shows `Starting TrueSpec review...` before attachment begins

#### Scenario: Present a local review URL

- **WHEN** an integration opens a review in local mode
- **THEN** the invoking conversation's assistant response contains exactly `[Local](<loopback-review-url>)`
- **AND** the label links to the canonical loopback review URL

#### Scenario: Present tailnet and local review URLs

- **WHEN** an integration opens a review in tailnet mode
- **THEN** the invoking conversation's assistant response contains exactly `[Tailnet](<tailnet-review-url>) · [Local](<loopback-review-url>)`
- **AND** each label links to its canonical review URL

#### Scenario: Admit links without an agent turn

- **WHEN** an integration would otherwise present review URLs without an invoking-agent turn
- **THEN** OpenCode issues a model request in the invoking conversation and stores the resulting assistant response there
- **AND** no review-link child session or subagent completion notice is created

#### Scenario: Navigate from the parent to review links

- **WHEN** the invoking conversation stores the review-link assistant response
- **THEN** activating either available Markdown label opens its canonical review URL directly
- **AND** the reviewer does not need to navigate to a child conversation

#### Scenario: Present URLs without launching a browser

- **WHEN** an integration opens or resumes a review in local or tailnet mode
- **THEN** it leaves browser navigation under the user's control
- **AND** it does not invoke an operating-system browser launcher
