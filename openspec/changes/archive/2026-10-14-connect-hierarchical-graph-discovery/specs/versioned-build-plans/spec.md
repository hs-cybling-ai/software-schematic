## MODIFIED Requirements

### Requirement: Selected-boundary target derivation
The runtime SHALL derive plan targets from the selected entity without traversing upward into an owning or parent service. Selecting a pool SHALL include its contained service boundary, downward-contained entities, and recursively reachable compositions. Selecting a node SHALL include that component, its contained entities, incident edges and events, connected items needed to understand or realize its behavior, and downward compositions reached through an in-scope composable node. Downward expansion SHALL use canonical `CONTAINS` and `REFERENCES` relationships consistently with graph queries, including authored nested CMMN package ownership and Process Task references. It SHALL deduplicate shared descendants and terminate cycles. Ancestors and sibling callers of a shared composition SHALL NOT become implementation targets merely because they reference the same diagram. Only entities marked `new` or `modify` SHALL become implementation work items; `open` and `locked` entities SHALL remain context-only.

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
- **WHEN** a connected, contained, edge, or event entity is `open` or `locked`
- **THEN** it may be supplied as context but does not become a work item or authorize code changes for its feature

#### Scenario: CMMN service task selects nested process implementation
- **WHEN** a uniquely resolved `new` or `modify` service task references a process with further referenced processes
- **THEN** conversational planning and Play produce equivalent selected boundaries and include eligible downward process work items, with `open` and `locked` entities retained only as context

#### Scenario: Referenced process is shared
- **WHEN** another service also references a process in the selected service's downward scope
- **THEN** work items contain each eligible descendant once and do not include the other service or its ancestors

