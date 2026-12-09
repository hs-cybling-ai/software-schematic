## ADDED Requirements

### Requirement: Portable adapters report readable task execution
The managed plan/build workflow for both Codex and Claude SHALL prepare the same durable execution breakdown before source edits, describe tasks using concrete actions and bounded outcomes, report the current step and concise factual activity around bounded actions and long calls, and commit verified results as steps finish. It SHALL include integration verification and required contract publication in visible finalization. Tasks SHALL be granular enough to report meaningful intermediate outcomes during multi-hour work without requiring a fixed task count or fabricating activity. Both adapters SHALL consume and acknowledge skip, pause, guidance, answers, and MVP requests at safe checkpoints and preserve all existing scope and modification permissions. Adapters lacking the reporting protocol SHALL receive actionable upgrade guidance before step-enabled execution.

#### Scenario: Agent spends hours implementing a broad work item
- **WHEN** the implementation consists of several meaningful changes and checks
- **THEN** the adapter publishes those steps, identifies the active one, and records each verified outcome as it finishes rather than waiting until the entire schematic item is done

#### Scenario: Worker receives user guidance
- **WHEN** a checkpoint returns new task guidance
- **THEN** the adapter acknowledges that revision before further bounded edits and reports whether it can comply within existing authority or requires a decision

#### Scenario: Old adapter tries to claim step-enabled work
- **WHEN** an adapter cannot persist steps and acknowledge task guidance
- **THEN** the runtime refuses the claim with instructions to update the managed adapter


### Requirement: Adapters preserve chat ownership
Design, plan, and build adapters SHALL use one stable host chat identity and readable chat name per conversation. When unavailable, a unique ID SHALL be generated once and retained in the conversation. Plan creation SHALL include chat ownership. Build defaults SHALL filter plans by this identity before using isCurrent and SHALL NOT use the browser's viewed chat to select execution. Existing claim ownership and modification permissions remain enforced.

#### Scenario: Two hosts prepare plans
- **WHEN** two conversations create plans for the same project
- **THEN** each uses its own chat identity and can claim its own current plan independently

## MODIFIED Requirements

### Requirement: Conversational plan skill
The `plan` skill SHALL accept a natural-language description of the pool, participant, process, node, label, event, edge, or composed item the developer intends to build; verify project identity and graph publication; search only the reachable diagram stack; resolve one stable scope identity or present a bounded numbered candidate list; use automatic fix/patch revisions for routine replanning while honoring explicit developer major/minor overrides; and invoke the same plan-creation operation as Play. It SHALL NOT implement code, approve diagram proposals, use orphan diagrams, or create a prose task specification.

#### Scenario: Developer describes a unique labeled activity
- **WHEN** the developer invokes `plan` with natural language that confidently matches one reachable labeled activity
- **THEN** the skill confirms its diagram and label, applies the normal version rule, and creates the same selected-boundary plan as Play

#### Scenario: Label occurs in multiple compositions
- **WHEN** the requested label exists in more than one reachable diagram or composition
- **THEN** the skill presents short numbered candidates with their human diagram stack and waits for selection

#### Scenario: Requested item is not reachable
- **WHEN** the description matches only an orphan diagram or no current model entity
- **THEN** the skill creates no plan and directs the developer back to the reachable design

#### Scenario: Scope contract changed since its latest plan
- **WHEN** the resolved scope has a prior plan but a different current scope-contract revision
- **THEN** the skill creates the current scope plan using the next fix/patch revision without a version-choice interruption and reports the current root and state
