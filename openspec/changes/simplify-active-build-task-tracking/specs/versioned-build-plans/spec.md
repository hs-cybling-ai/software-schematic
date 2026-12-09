## ADDED Requirements

### Requirement: Durable granular execution breakdown
Each executable plan SHALL expose an ordered execution breakdown with stable step identifiers, parent work-item or finalization ownership, imperative human-readable labels, bounded outcomes, acceptance criteria, and dependencies. Steps SHALL represent independently reportable implementation or verification outcomes rather than merely repeat schematic labels. Preparing the breakdown SHALL be visible before source implementation begins. Safe revisions SHALL preserve completed evidence and immutable scope; newly discovered out-of-scope work SHALL require replanning.

#### Scenario: One schematic task needs substantial work
- **WHEN** a work item requires validation, integration wiring, and verification
- **THEN** its breakdown exposes those meaningful outcomes separately before implementation begins

#### Scenario: Broad step needs decomposition
- **WHEN** the worker discovers a remaining step contains several independently verifiable outcomes
- **THEN** it records a revision-checked refinement at a safe checkpoint without erasing completed steps or expanding authority

### Requirement: Step evidence and finalization integrity
The runtime SHALL persist step execution states, results, factual activity, and guidance separately from immutable scope, atomically with monotonic progress revisions and events. Only a valid worker claim or equivalent validated finalization authority SHALL publish execution results. Completing a step SHALL require its acceptance evidence; completing a work item SHALL additionally require its baseline, permissions, and required contracts. Plan completion SHALL require successful visible finalization and SHALL reject unfinished or skipped required work. Heartbeats and elapsed time SHALL never count as completion.

#### Scenario: Worker reports partial progress
- **WHEN** one step passes its checks while later steps remain
- **THEN** that step is durably complete while its parent work item remains incomplete across runtime restarts

#### Scenario: Result uses a released claim
- **WHEN** a worker submits a step result after its claim was released or revision superseded
- **THEN** the runtime rejects the result without overwriting current evidence

#### Scenario: Legacy plan has no breakdown
- **WHEN** an existing plan without step records is loaded
- **THEN** its original evidence and authoritative work-item state remain readable, and remaining work receives a breakdown at a safe checkpoint without fabricating historical steps

### Requirement: Saved revisions and scope version continuity
The runtime SHALL atomically persist all saved revisions, their chat ownership and suspension state, and root version counters in the workflow graph. New plans SHALL NOT delete completed, stale, or superseded revisions. Listing SHALL mark changed captured root contracts stale without deleting evidence or reviving prior suspended plans. Scope-relative semantic versions SHALL remain unique across chats, and unchanged-scope reuse SHALL apply only within the owning chat.

#### Scenario: Historical records are migrated
- **WHEN** existing storage contains several versions for one root
- **THEN** migration preserves those revisions, computes the highest root version, and retains at most one active plan per legacy chat without resurrecting an older ready version over a terminal head

#### Scenario: Stale worker reports after suspension
- **WHEN** a worker reports using a stale revision or released claim
- **THEN** the runtime rejects the mutation and preserves saved evidence

## MODIFIED Requirements

### Requirement: Scope-relative semantic plan identity
Each build plan SHALL be identified by the selected scope's stable graph identity plus a semantic version and an opaque plan ID. The first plan for a scope SHALL use `1.0.0`; a later materially changed plan SHALL automatically advance the scope's latest fix/patch revision unless the developer explicitly requests a major or minor advance; and retrying the same unchanged scope and graph contract in the same chat SHALL reuse that chat's existing plan version. A semantic version SHALL NOT be treated as globally unique across unrelated scopes.

#### Scenario: First plan for a component
- **WHEN** the developer clicks Play for a scope that has no prior plan
- **THEN** the runtime creates an immutable plan identified as that scope at version `1.0.0`

#### Scenario: Developer selects a minor advance
- **WHEN** the scope already has version `1.2.3` and the developer selects a minor change for a materially changed graph contract
- **THEN** the runtime creates version `1.3.0` for that scope

#### Scenario: Unchanged build is retried
- **WHEN** Play selects the same scope against the same graph contract as an existing incomplete or failed plan owned by the same chat
- **THEN** the runtime resumes or retries that plan without inventing a new semantic version

#### Scenario: Routine scope refresh
- **WHEN** a changed or retired scope is replanned without an explicit version override
- **THEN** the runtime creates the next fix/patch revision without asking the developer to choose a version
