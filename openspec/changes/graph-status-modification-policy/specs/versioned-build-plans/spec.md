## MODIFIED Requirements

### Requirement: Selected-boundary target derivation
The runtime SHALL derive plan targets from the selected entity without traversing upward into an owning or parent service. Selecting a pool SHALL include its contained service boundary, downward-contained entities, and recursively reachable compositions. Selecting a node SHALL include that component, its contained entities, incident edges and events, connected items needed to understand or realize its behavior, and downward compositions reached through an in-scope composable node. Downward expansion SHALL use canonical `CONTAINS` and `REFERENCES` relationships consistently with graph queries, including authored nested CMMN package ownership and Process Task references. It SHALL deduplicate shared descendants and terminate cycles. Ancestors and sibling callers of a shared composition SHALL NOT become implementation targets merely because they reference the same diagram. Entities marked `new` or `modify` SHALL become automatic work items; `open` entities SHALL be represented as conditional work requiring permission before modification; `locked` entities SHALL remain excluded readable context.

The automatic/ask/block policy SHALL permit in-scope `new` and `modify` work automatically, require explicit user permission before each proposed modification to an `open` item, and prohibit all agent modifications to `locked` items. Missing or unrecognized status SHALL use the `open` permission rule. Permission SHALL identify the item and bounded proposed changes; scope selection, Play, plan creation, and generic requests to build SHALL NOT count as permission. New changes beyond the approved scope SHALL require another explicit decision. Permission SHALL NOT bypass graph boundaries or revision checks or change the persisted status.

#### Scenario: Pool selects a complete service
- **WHEN** Play is invoked with a participant or pool selected
- **THEN** the plan includes eligible `new` and `modify` entities within that participant and its downward compositions without including sibling or parent services

#### Scenario: Node selects one component
- **WHEN** Play is invoked with an eligible activity selected
- **THEN** the plan includes that component, eligible contained or connected implementation items, and its edge and event contracts without authorizing unrelated diagram branches

#### Scenario: Selected component owns a composition
- **WHEN** an in-scope subprocess or call activity marked `new` or `modify` links to a composed process
- **THEN** the plan may include eligible `new` and `modify` descendants in that composition while preserving the selected component as the scope boundary

#### Scenario: Connected entity is not implementation eligible
- **WHEN** a connected, contained, edge, or event entity is `locked`
- **THEN** it may be supplied as context but does not become a work item or authorize code changes for its feature

#### Scenario: CMMN service task selects nested process implementation
- **WHEN** a uniquely resolved `new` or `modify` service task references a process with further referenced processes
- **THEN** conversational planning and Play produce equivalent selected boundaries and include eligible downward process work items, with `open` entities retained as permission-required work and `locked` entities only as context

#### Scenario: Referenced process is shared
- **WHEN** another service also references a process in the selected service's downward scope
- **THEN** work items contain each eligible descendant once and do not include the other service or its ancestors

#### Scenario: Open modification awaits explicit permission
- **WHEN** an in-scope open item needs a proposed modification
- **THEN** the workflow explains the item and proposed changes and makes no modification until the user explicitly approves those changes

### Requirement: Working-software effects remain scope constrained
The build plan SHALL permit code, configuration, schema, migration, and test changes that are necessary to make authorized work items function in the repository's physical architecture even when those effects do not correspond one-to-one with logical diagram entities. The plan SHALL NOT authorize unrelated product capabilities, unmodeled replay behavior, unmodeled alternate flows, or new stubbed or duplicate services merely to satisfy a work item.

The automatic/ask/block policy SHALL permit in-scope `new` and `modify` work automatically, require explicit user permission before each proposed modification to an `open` item, and prohibit all agent modifications to `locked` items. Missing or unrecognized status SHALL use the `open` permission rule. Permission SHALL identify the item and bounded proposed changes; scope selection, Play, plan creation, and generic requests to build SHALL NOT count as permission. New changes beyond the approved scope SHALL require another explicit decision. Permission SHALL NOT bypass graph boundaries or revision checks or change the persisted status.

#### Scenario: Logical component uses shared physical infrastructure
- **WHEN** implementing an authorized component requires a bounded update to shared routing, dependency wiring, configuration, persistence, or tests
- **THEN** the build may make that supporting change and records it as an effect of the authorized work item

#### Scenario: Convenient adjacent feature is out of scope
- **WHEN** an implementation could add replay, another alternate path, or a duplicate service not authorized by an automatic target or an explicitly approved open modification
- **THEN** the build omits that feature and reports any resulting design gap rather than expanding the plan

#### Scenario: Open modification awaits explicit permission
- **WHEN** an in-scope open item needs a proposed modification
- **THEN** the workflow explains the item and proposed changes and makes no modification until the user explicitly approves those changes

## ADDED Requirements

### Requirement: Durable open modification decisions
The plan workflow SHALL persist permission requests and decisions separately from the immutable plan, bound to project, plan, item, selected scope contract, and proposed modification scope. Pending, denied, missing, or stale decisions SHALL grant no modification authority. Context may be inspected to formulate the request, but open mutation authority, generated-contract publication, and success evidence SHALL require matching approval. Resuming a build SHALL reuse only still-valid approvals covering the exact changes; a changed scope contract SHALL invalidate prior authority. An item SHALL NOT complete while required open changes remain unapproved. The runtime SHALL reject claims of approved open completion without matching decision evidence.

#### Scenario: Interrupted approval resumes
- **WHEN** a build resumes with a valid recorded approval for unchanged proposed modifications and scope contract
- **THEN** it can continue those approved modifications without asking again

#### Scenario: Approval no longer matches
- **WHEN** the graph scope contract or proposed modification scope changes after approval
- **THEN** the old approval grants no authority for the new modification and the workflow requires a fresh decision

#### Scenario: Legacy plan has no approval record
- **WHEN** an older plan is resumed without explicit open permission evidence
- **THEN** it grants no authority to modify open items and preserves locked exclusions
