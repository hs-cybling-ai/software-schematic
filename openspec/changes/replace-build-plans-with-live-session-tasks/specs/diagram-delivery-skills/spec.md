## REMOVED Requirements

### Requirement: Portable skill suite
**Reason**: The executable versioned-plan delivery workflow and its guidance are replaced by live design sessions with concurrent implementation.
**Migration**: Use the single chat-owned session and current node-linked tasks defined in live-design-sessions; retain legacy evidence as read-only history.

### Requirement: Interview-driven design skill
**Reason**: The executable versioned-plan delivery workflow and its guidance are replaced by live design sessions with concurrent implementation.
**Migration**: Use the single chat-owned session and current node-linked tasks defined in live-design-sessions; retain legacy evidence as read-only history.

### Requirement: Conversational plan skill
**Reason**: The executable versioned-plan delivery workflow and its guidance are replaced by live design sessions with concurrent implementation.
**Migration**: Use the single chat-owned session and current node-linked tasks defined in live-design-sessions; retain legacy evidence as read-only history.

### Requirement: Natural-language node-scoped build skill
**Reason**: The executable versioned-plan delivery workflow and its guidance are replaced by live design sessions with concurrent implementation.
**Migration**: Use the single chat-owned session and current node-linked tasks defined in live-design-sessions; retain legacy evidence as read-only history.

## ADDED Requirements

### Requirement: Replacement live delivery guidance
Managed delivery guidance for supported hosts SHALL be replaced in full with a short live-session coordinator and worker loop. It SHALL NOT retain plan selection, semantic version prompts, exhaustive pre-build interviews, mandatory step publication, or repeated blanket validation. The plan entry point SHALL only add or reconcile tasks in the current session. The coordinator SHALL support remote Codex and Dot workers and continue design conversation while multiple writers execute. Saved design updates SHALL automatically open the node and trigger evaluation. Workers SHALL implement exactly the design with minimal documentation and no speculative persistence, failure flows, or hardening; a required question SHALL be asked by the controller while the worker moves to another ready task. Remote app answers SHALL resume only affected work. Large saved BPMN changes SHALL be shown as rendered flow images in chat when the renderer is available.

#### Scenario: Existing managed installation
- **WHEN** a project upgrades known managed guidance
- **THEN** all active managed historical variants are replaced without leaving conflicting instructions effective

#### Scenario: Build invoked
- **WHEN** the developer asks to build
- **THEN** the adapter resumes the current chat session and dispatches ready tasks without a plan menu

#### Scenario: Customized obsolete guidance
- **WHEN** project-local customized instructions conflict with the new protocol
- **THEN** the upgrade identifies the exact conflict and does not silently report a successful guidance replacement

#### Scenario: Remote host unsupported
- **WHEN** the selected provider lacks required remote execution capabilities
- **THEN** the adapter reports the missing capability rather than claiming work is executing

