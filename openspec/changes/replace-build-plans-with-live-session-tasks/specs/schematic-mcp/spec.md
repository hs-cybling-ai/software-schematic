## MODIFIED Requirements

### Requirement: Proposal-language development-scope resolution
The MCP server SHALL resolve natural-language intent using reachable graph entities, authored Markdown, and relevant links. Open nodes SHALL be evaluation candidates and current in-progress nodes SHALL resolve to their existing session tasks rather than duplicate work. Closed nodes SHALL be context-only until opened or their authored design is updated. Ambiguous roots SHALL return bounded labeled candidates, with project identity and canonical node identities retained.

#### Scenario: Unique open match
- **WHEN** intent strongly matches one open node
- **THEN** resolution returns its canonical identity and bounded current context for evaluation in the same session

#### Scenario: Ambiguous roots
- **WHEN** multiple nodes plausibly match
- **THEN** the response returns bounded human-readable candidates without silently choosing

#### Scenario: Closed match
- **WHEN** intent matches only a closed node
- **THEN** resolution explains its context-only state without assigning implementation work

#### Scenario: Natural language has one strong eligible match
- **WHEN** intent matches one open node
- **THEN** the service returns its canonical identity and bounded current evaluation context

#### Scenario: Multiple eligible roots are plausible
- **WHEN** multiple open nodes plausibly match
- **THEN** ranked bounded labeled candidates are returned without silent selection

#### Scenario: No eligible node matches
- **WHEN** only closed nodes match or no node matches
- **THEN** no evaluation target is assigned and the service explains how to open the intended node

#### Scenario: Explicit root is provided by a proposal
- **WHEN** a canonical root is supplied
- **THEN** the service validates its current lifecycle and session boundary without semantic reselection

### Requirement: Node-linked lightweight proposals
Managed guidance SHALL keep design in the diagram and minimal node Markdown and SHALL link every live implementation task to its current canonical target nodes. It SHALL NOT require a separate proposal or plan for every saved design increment. Necessary supporting code effects SHALL remain attributable to designed behavior.

#### Scenario: Design increment
- **WHEN** a saved node design update adds behavior
- **THEN** evaluation updates the existing session’s node-linked tasks without another planning artifact

#### Scenario: Unmodeled feature
- **WHEN** a worker considers behavior absent from the node design and linked context
- **THEN** the worker omits it or asks a required controller question without adding speculative complexity

#### Scenario: Agent creates an OpenSpec proposal
- **WHEN** a separate OpenSpec proposal is explicitly requested for a model-linked change
- **THEN** it records resolved node identities concisely without making proposals mandatory for normal saved edits

#### Scenario: Task lacks an in-scope node
- **WHEN** proposed feature work has no current in-scope node
- **THEN** the controller asks about the missing design rather than adding unmodeled behavior

### Requirement: Read-only constrained MCP surface
Graph queries SHALL remain read-only and reject raw XML replacement, unrestricted filesystem writes, executable payloads, and arbitrary graph mutation. Typed workflow operations SHALL permit current session/task transitions, durable controller questions and answers, lifecycle publication, and bounded implementation evidence with project and task-generation validation. Documentation outputs SHALL be minimal, derived from node identity, and limited to actual designed behavior.

#### Scenario: Question needed
- **WHEN** a worker lacks a required design decision
- **THEN** the workflow records a correlated controller question and releases the worker to other ready work

#### Scenario: Implementation evidence
- **WHEN** a worker submits current task evidence and a necessary interface description
- **THEN** the runtime validates current attempt authority and derives bounded output paths without a plan version

#### Scenario: Mutation enumeration
- **WHEN** a client lists mutation-capable tools
- **THEN** the tools expose bounded design and live-session operations without executable historical plan activation

#### Scenario: AI needs more contract detail
- **WHEN** a required product decision is missing
- **THEN** the worker yields that task, the controller asks, and independent coding continues

#### Scenario: Build records actual implementation contract
- **WHEN** current task implementation changes a designed interface
- **THEN** minimal useful implementation documentation is persisted at runtime-derived paths with task/node provenance

#### Scenario: Client enumerates MCP capabilities
- **WHEN** the client lists capabilities
- **THEN** mutations are limited to typed design operations and current session/task/question/evidence/lifecycle operations

### Requirement: Model-driven workflow tools
The MCP surface SHALL expose capability discovery, design workspace/proposal operations, graph synchronization/query, current session/task dispatch and result operations, controller question/answer exchange, scope/context lookup, and BPMN-to-image delivery through the available rendering adapter. Closed-to-open and saved design updates SHALL drive evaluation without a new plan or repeated Play. Remote Codex and Dot SHALL use the same current task and question identities.

#### Scenario: Build starts
- **WHEN** a chat requests implementation
- **THEN** tools return its one current session and dispatch ready tasks without plan selection

#### Scenario: Remote answer
- **WHEN** a Codex app user answers a controller question
- **THEN** the answer is correlated to the current node/task generation and only affected work is resumed

#### Scenario: Large design update
- **WHEN** many nodes are added in a saved BPMN change
- **THEN** the controller can return a rendered flow image to chat while execution continues

#### Scenario: AI enters the design workflow
- **WHEN** the design skill opens the workspace
- **THEN** it receives project orientation without self-approval authority

#### Scenario: AI submits a diagram proposal
- **WHEN** typed design operations reference current saved revisions
- **THEN** the proposal uses the existing approval workflow and cannot self-approve

#### Scenario: AI waits for Play
- **WHEN** a session has not yet been started and the client waits for initial Play
- **THEN** the wait returns the same chat-owned session when started; subsequent node reopen/design edits need no further Play

#### Scenario: AI lists open builds
- **WHEN** build starts without a selector
- **THEN** the service returns the one current chat session without a version menu

#### Scenario: AI claims build work
- **WHEN** a worker supplies current session and task authority
- **THEN** the service atomically assigns ready work or reports no claimable task

#### Scenario: AI completes a build
- **WHEN** all current required tasks finish
- **THEN** satisfied nodes close and the session waits for updates without whole-plan finalization

### Requirement: Natural-language plan scope resolution
The compatibility plan entry point SHALL resolve natural-language scope against reachable diagram, pool, participant, node, edge, event, documentation, and composition context, then reconcile the current session. It SHALL NOT create or choose a semantic plan version. Uncertain matches SHALL return bounded human-readable candidates; orphan diagrams SHALL NOT become execution authority.

#### Scenario: Unique scope
- **WHEN** intent uniquely identifies a reachable scope
- **THEN** the same session evaluates its open nodes using current context

#### Scenario: Duplicate label
- **WHEN** multiple reachable nodes share the requested label
- **THEN** the service returns distinguishing candidates without starting ambiguous work

#### Scenario: Description uniquely identifies a composed node
- **WHEN** intent uniquely identifies a reachable composed node
- **THEN** the current session reconciles its open targets with canonical identity and readable breadcrumbs

#### Scenario: Description matches duplicate labels
- **WHEN** multiple nodes share a label
- **THEN** bounded distinguishing candidates are returned without choosing silently

### Requirement: Revision-bound implementation context
The MCP service SHALL return bounded current node Markdown implementation details, linked-node context, relationships, citations, node lifecycle, source provenance, and task/design generation for an explicitly resolved task. Unrelated graph changes SHALL NOT force rereads. Obsolete target generations SHALL require reconciliation of only affected work.

#### Scenario: Current task context
- **WHEN** a worker claims an evaluation or implementation task
- **THEN** the response contains the node’s documented behavior and bounded relevant linked context

#### Scenario: Unrelated graph update
- **WHEN** another unrelated node changes after dispatch
- **THEN** the current attempt stays valid without mandatory per-action context reloads

#### Scenario: Target design changed
- **WHEN** the node generation no longer matches the attempt
- **THEN** obsolete result authority is rejected and current work is reconciled

#### Scenario: Build requests current context
- **WHEN** a worker requests context for its current task generation
- **THEN** bounded node Markdown and linked context are returned for that attempt

#### Scenario: Requested revision is obsolete
- **WHEN** a task’s node design generation is obsolete
- **THEN** only affected work requires reconciliation and no obsolete result can be accepted

### Requirement: Package-qualified semantic scope discovery
Natural-language discovery SHALL combine node Name, Label, Markdown, and reachable package/process hierarchy. It SHALL return canonical identity, current lifecycle, evidence role, and bounded deterministic breadcrumbs, preserving shared-call-site alternatives with truncation. Traversal SHALL expose CONTAINS and REFERENCES and accept legacy COMPOSES_TO filters as reference aliases. Discovery SHALL use open evaluation eligibility and existing in-progress task ownership, with closed nodes context-only.

#### Scenario: Package qualification
- **WHEN** a package-qualified service description confidently matches an open reachable node
- **THEN** resolution returns that node and its downward context for current-session evaluation

#### Scenario: Repeated service names
- **WHEN** two packages contain equally plausible matches
- **THEN** the service returns distinguishing bounded breadcrumbs without choosing silently

#### Scenario: Closed service
- **WHEN** the matching service is closed
- **THEN** discovery explains the match without evaluating or implementing it

#### Scenario: Unresolved model reference
- **WHEN** an authored reference has no existing target
- **THEN** the response returns an actionable owner/target structural diagnostic

#### Scenario: Marketd service is requested by package
- **WHEN** a package-qualified service request confidently matches an open reachable node
- **THEN** the service returns its canonical identity and readable package/process context for current-session evaluation

#### Scenario: Service labels repeat across packages
- **WHEN** labels repeat without sufficient qualification
- **THEN** bounded distinguishing candidates are returned

#### Scenario: Status prevents implementation
- **WHEN** the best match is closed
- **THEN** its context is readable but no evaluation task is assigned

#### Scenario: Model reference is unresolved
- **WHEN** an authored reference cannot resolve
- **THEN** the response identifies its owner and target with an actionable structural diagnostic

## REMOVED Requirements

### Requirement: Versioned build-plan lookup
**Reason**: Executable historical selection contradicts a single current live task set.
**Migration**: Use the current project/chat session; expose legacy plan records only as read-only history.
