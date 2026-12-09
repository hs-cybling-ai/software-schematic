## MODIFIED Requirements

### Requirement: Proposal-language development-scope resolution
The MCP server SHALL expose `resolve_development_scope` accepting natural proposal language and an optional explicit root universal URN or `{ownerName, sourceId}`. It SHALL use Grafeo hybrid search restricted to `new`, `modify`, and `open` schematic candidates and graph relationships to rank root candidates. It SHALL automatically select a root only when the highest candidate satisfies configured confidence and separation thresholds; otherwise it SHALL return bounded candidates for user selection. A selected root SHALL have status `new`, `modify`, or `open`. Open candidates SHALL carry conditional authority and locked neighbors SHALL remain context only.

The automatic/ask/block policy SHALL permit in-scope `new` and `modify` work automatically, require explicit user permission before each proposed modification to an `open` item, and prohibit all agent modifications to `locked` items. Missing or unrecognized status SHALL use the `open` permission rule. Permission SHALL identify the item and bounded proposed changes; scope selection, Play, plan creation, and generic requests to build SHALL NOT count as permission. New changes beyond the approved scope SHALL require another explicit decision. Permission SHALL NOT bypass graph boundaries or revision checks or change the persisted status.

#### Scenario: Natural language has one strong eligible match
- **WHEN** proposal language strongly matches one green or orange node and its documented neighborhood
- **THEN** the tool returns that node's universal URN ID, semantic owner Name, `sourceId`, matching evidence, and reachable `new`/`modify` scope without requiring an ID in the user's prompt

#### Scenario: Multiple eligible roots are plausible
- **WHEN** two or more `new` or `modify` nodes have close proposal-language relevance
- **THEN** the tool returns ranked candidates with statuses, paths, excerpts, and scores and does not silently choose a root

#### Scenario: No eligible node matches
- **WHEN** proposal language matches only `locked` nodes or no modeled node
- **THEN** the tool returns no authorized scope and instructs the user to mark the intended node `new` or `modify` in the diagram

#### Scenario: Explicit root is provided by a proposal
- **WHEN** a proposal already contains a universal root URN or unambiguous `{ownerName, sourceId}`
- **THEN** the tool validates that root is still `new`, `modify`, or permission-required `open` and returns its current authorized scope without semantic reselection

#### Scenario: Open modification awaits explicit permission
- **WHEN** an in-scope open item needs a proposed modification
- **THEN** the workflow explains the item and proposed changes and makes no modification until the user explicitly approves those changes

### Requirement: Node-linked lightweight proposals
Managed agent guidance SHALL require generated code proposals to record the MCP-resolved root identity and require every implementation task to reference at least one authorized diagram entity. It SHALL direct agents to keep detailed requirements and design in diagram structure and Markdown and SHALL NOT require the user to include IDs in natural-language requests.

The automatic/ask/block policy SHALL permit in-scope `new` and `modify` work automatically, require explicit user permission before each proposed modification to an `open` item, and prohibit all agent modifications to `locked` items. Missing or unrecognized status SHALL use the `open` permission rule. Permission SHALL identify the item and bounded proposed changes; scope selection, Play, plan creation, and generic requests to build SHALL NOT count as permission. New changes beyond the approved scope SHALL require another explicit decision. Permission SHALL NOT bypass graph boundaries or revision checks or change the persisted status.

#### Scenario: Agent creates an OpenSpec proposal
- **WHEN** MCP confidently resolves the user's request to a development root
- **THEN** the proposal remains concise, records the returned root, and records `nodeRefs` on every task instead of duplicating the detailed diagram contract

#### Scenario: Task lacks an in-scope node
- **WHEN** an agent identifies necessary work that cannot be linked to an in-scope automatic or conditionally permitted `open` entity
- **THEN** the agent stops and asks for the diagram scope to be updated rather than adding an unscoped task

#### Scenario: Open modification awaits explicit permission
- **WHEN** an in-scope open item needs a proposed modification
- **THEN** the workflow explains the item and proposed changes and makes no modification until the user explicitly approves those changes

### Requirement: Revision-bound implementation context
The MCP service SHALL allow a client to request bounded implementation context for an explicitly resolved authorized entity set and graph revision. The response SHALL include relevant annotations, relationships, citations, status, and source-manifest revision and SHALL reject a request whose graph revision is no longer available or whose entities are not eligible implementation targets.

The automatic/ask/block policy SHALL permit in-scope `new` and `modify` work automatically, require explicit user permission before each proposed modification to an `open` item, and prohibit all agent modifications to `locked` items. Missing or unrecognized status SHALL use the `open` permission rule. Permission SHALL identify the item and bounded proposed changes; scope selection, Play, plan creation, and generic requests to build SHALL NOT count as permission. New changes beyond the approved scope SHALL require another explicit decision. Permission SHALL NOT bypass graph boundaries or revision checks or change the persisted status.

#### Scenario: Build requests current context
- **WHEN** the build skill supplies a current graph revision and eligible resolved entities
- **THEN** the service returns a deterministic bounded implementation context for that exact revision

#### Scenario: Requested revision is obsolete
- **WHEN** the build skill supplies a graph revision that can no longer validate the entities' contracts
- **THEN** the service returns a revalidation-required result instead of silently substituting current context

#### Scenario: Open modification awaits explicit permission
- **WHEN** an in-scope open item needs a proposed modification
- **THEN** the workflow explains the item and proposed changes and makes no modification until the user explicitly approves those changes

### Requirement: Package-qualified semantic scope discovery
Natural-language search and scope resolution SHALL combine entity Name, Label, authored Markdown, and reachable package/process hierarchy evidence. A qualified package in the request SHALL distinguish otherwise similar service candidates; weak or ambiguous matches SHALL return bounded candidates without creating a plan. Results SHALL identify the matched modeled scope, status, evidence role, and deterministic human-readable root-to-scope breadcrumb. Breadcrumbs SHALL preserve shared-call-site alternatives with explicit bounded truncation. Lookup and traversal SHALL expose canonical `CONTAINS` and `REFERENCES` relationships and accept legacy `COMPOSES_TO` filters as reference aliases.

The automatic/ask/block policy SHALL permit in-scope `new` and `modify` work automatically, require explicit user permission before each proposed modification to an `open` item, and prohibit all agent modifications to `locked` items. Missing or unrecognized status SHALL use the `open` permission rule. Permission SHALL identify the item and bounded proposed changes; scope selection, Play, plan creation, and generic requests to build SHALL NOT count as permission. New changes beyond the approved scope SHALL require another explicit decision. Permission SHALL NOT bypass graph boundaries or revision checks or change the persisted status.

#### Scenario: Marketd service is requested by package
- **WHEN** “plan the implementation of the marketd service in the cybling.storage package” confidently matches a reachable eligible CMMN task within that package whose design is referenced downward
- **THEN** resolution selects that task, returns its readable package and process path, and exposes the referenced design for plan creation without requiring paths or IDs

#### Scenario: Service labels repeat across packages
- **WHEN** two reachable tasks share a service label and the request lacks enough package or description evidence
- **THEN** resolution returns deterministic candidates with distinguishing breadcrumbs and creates no plan

#### Scenario: Status prevents implementation
- **WHEN** the best matching service is `locked`
- **THEN** discovery can explain the match and graph path but does not authorize that entity as an implementation target

#### Scenario: Model reference is unresolved
- **WHEN** the authored reference cannot resolve to an existing diagram
- **THEN** the response identifies the authored owner and target through an actionable structural diagnostic rather than claiming a semantic search miss

#### Scenario: Open modification awaits explicit permission
- **WHEN** an in-scope open item needs a proposed modification
- **THEN** the workflow explains the item and proposed changes and makes no modification until the user explicitly approves those changes
