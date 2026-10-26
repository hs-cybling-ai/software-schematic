## MODIFIED Requirements

### Requirement: Root-reachable schematic loading
The system SHALL load a schematic graph from the confined project `schematics/main.cmmn` anchor and SHALL recursively follow supported authored composition Names to existing CMMN and BPMN diagrams using the same owner-relative, type-aware Name-to-path rules as editor composition navigation. Nested authored package links SHALL resolve to `main.cmmn`, and supported process links SHALL resolve to `main.bpmn`; dotted folder names alone SHALL NOT establish ownership. It SHALL visit each normalized diagram path at most once and SHALL NOT include unreferenced diagrams as authoritative model content.

#### Scenario: Nested compositions are reachable
- **WHEN** the root CMMN links to a BPMN process whose nodes link to further existing compositions
- **THEN** the loader includes each reachable diagram exactly once and records each authored composition relationship

#### Scenario: Composition cycle is encountered
- **WHEN** two reachable diagrams refer to one another
- **THEN** the loader terminates without duplicate diagrams and preserves both composition relationships

#### Scenario: Orphan diagram exists
- **WHEN** a valid diagram exists under `schematics/` but no reachable composition refers to it
- **THEN** the graph excludes it from authoritative model content and the load summary reports it as skipped or orphaned

#### Scenario: Nested package contains a service design
- **WHEN** the root links to an existing nested CMMN package containing a Process Task that links to an existing BPMN design using an owner-relative Name
- **THEN** all three diagrams and their modeled nodes are loaded and connected through explicit hierarchy and reference relationships


### Requirement: Validated atomic snapshot construction
The system SHALL parse and validate source content, populate a replacement in-memory Grafeo graph, and complete available text and vector index readiness before publishing it. A reachable malformed diagram, invalid composition Name, containment cycle, disconnected compiled entity, duplicate graph identity, path escape, unsupported endpoint, text-index failure, or configured resource-limit violation SHALL fail the build with source context and SHALL NOT publish a partial snapshot. Missing or invalid persisted embeddings SHALL degrade vector readiness but SHALL NOT fail initial graph publication; a later valid artifact update SHALL atomically publish vector-capable retrieval for the affected current revision.

#### Scenario: Reachable diagram is malformed
- **WHEN** a referenced diagram cannot be parsed and no prior snapshot exists
- **THEN** loading fails with its relative path and parse cause and no graph is exposed

#### Scenario: Incremental refresh succeeds
- **WHEN** the changed paths and their dependency closure produce a valid complete candidate snapshot
- **THEN** the system atomically publishes that snapshot and no reader observes a mixture of old and new graph content

#### Scenario: Incremental impact is uncertain
- **WHEN** the loader cannot prove that its invalidation set covers every entity, relationship, source-map entry, chunk, embedding, and index entry affected by a change
- **THEN** it uses the complete loader rather than publishing the incremental candidate

#### Scenario: Reload fails
- **WHEN** a service with a valid snapshot attempts to reload invalid authoritative project content
- **THEN** the reload reports diagnostics and all readers continue to see the prior complete snapshot

#### Scenario: Embeddings are still pending
- **WHEN** authoritative diagrams and Markdown are valid but one or more current vector artifacts are not ready
- **THEN** the system atomically publishes a text-searchable snapshot within the graph startup budget and later replaces it atomically when valid current vectors become available

#### Scenario: Named target has not been created
- **WHEN** an otherwise valid reachable task names a confined composition whose diagram does not yet exist
- **THEN** publication retains the authored task with an uncreated-target diagnostic and does not invent an edge or process implementation contract


## ADDED Requirements

### Requirement: Canonical hierarchy and process references
The graph SHALL expose `CONTAINS` from a diagram or modeled container to its owned children, including authored nested-package diagrams, and `REFERENCES` from a modeled Process Task, call activity, or externally exploded subprocess to its resolved diagram. Inline subprocess contents SHALL use `CONTAINS` without an invented external reference. Every loaded diagram, node, and edge SHALL be reachable from the root through these relationships; document chunks SHALL be reachable through their owner relationships. Relationship direction SHALL be explicit and identities SHALL remain stable. Multiple callers SHALL retain distinct reference edges to one shared diagram. Cycles SHALL terminate during traversal without losing authored edges. `COMPOSES_TO` filters SHALL remain accepted as an alias for `REFERENCES`, without duplicating traversal results.

#### Scenario: Shared exploded process
- **WHEN** two modeled callers reference the same existing process
- **THEN** both callers have outgoing `REFERENCES` edges to the single diagram and its contents are reachable through `CONTAINS`

#### Scenario: Parent appears after child in source order
- **WHEN** an owned child is encountered before its parent during parsing
- **THEN** final containment identifies the actual parent and does not silently attach the child to the diagram root

#### Scenario: Unconnected entity is compiled
- **WHEN** candidate graph validation finds a loaded entity without a root path
- **THEN** publication fails with a bounded source diagnostic and readers retain the prior complete snapshot

### Requirement: Name and description retrieval coverage
The system SHALL index every non-empty canonical entity Name or, when absent, Label as independently identified name text and import its current persisted vector into the native graph vector index. Authored Markdown descriptions SHALL retain separate chunk identities and role metadata. Entities with neither Name nor Label SHALL remain exactly addressable with explicit name-vector readiness of not applicable. Name vectors SHALL be usable without Markdown, and missing or invalid vectors SHALL preserve text search and degrade only vector readiness. Search SHALL aggregate name and description evidence by owner without counting duplicated reference paths as extra relevance or mixing logical and generated-contract authority.

#### Scenario: Named node has no Markdown
- **WHEN** a reachable node has a Name and a current name artifact but no documentation
- **THEN** semantic search can return that node with name-vector evidence and its stable owner identity

#### Scenario: Description explains an unnamed concept
- **WHEN** a concept occurs only in authored Markdown
- **THEN** semantic retrieval returns its owning entity with description evidence independently of its name evidence

### Requirement: Uncreated composition anchors remain discoverable
An authored supported composition Name whose target diagram has not been created SHALL leave its task in the graph with its actual ownership and a bounded diagnostic identifying the owner, target Name and expected diagram kind. The graph SHALL NOT invent a reference edge or discard the task. Existing malformed or escaping targets SHALL still fail publication. This uncreated state SHALL be available as design context without treating absent process content as an implementation contract.

#### Scenario: Named service awaits design
- **WHEN** a reachable Process Task has a valid Name but its BPMN target does not exist
- **THEN** lookup and design discovery retain the task and report the uncreated target explicitly
