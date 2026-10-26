## MODIFIED Requirements

### Requirement: Scope-aware assistant prompting
The application SHALL construct one versioned, size-bounded context snapshot when a magic-button invocation opens, using the latest persisted content for that invocation scope. Every normalized diagram element in assistant context SHALL include ID, Type, Label, the single complete Name, Implementation Status, and Documentation when included by scope. Context SHALL NOT contain separate local Name, qualified symbol, composition path, or Documentation-path fields. A node-scoped snapshot SHALL additionally identify the primary node and include its Markdown; a supported edge-scoped snapshot SHALL identify the primary edge and include its Markdown; a diagram-scoped snapshot SHALL treat the complete active diagram as modifiable scope without selecting a primary element. The application SHALL flush pending relevant edits before creating the opening snapshot, SHALL disclose when optional context was truncated, and SHALL save a bounded recovery record for the invocation before advancing its workflow. Before generating structured suggestions, the application SHALL refresh the persisted scoped snapshot and revision while retaining only the turns from the current invocation.

#### Scenario: Node-scoped invocation starts
- **WHEN** the user activates a node magic action
- **THEN** a new invocation starts from the latest persisted active diagram context plus the selected node identity, status, and Markdown as the primary target, resuming only the exact invoked object’s saved session when available

#### Scenario: Node-scoped request is submitted
- **WHEN** the user submits an interview turn or explicitly requests suggested updates from a node magic action
- **THEN** the provider request contains the current invocation transcript and active diagram context plus the selected node identity, status, and Markdown as the primary target context

#### Scenario: Diagram-scoped invocation starts
- **WHEN** the user activates the diagram magic action
- **THEN** a new invocation starts from the latest persisted complete active diagram and diagram Markdown with no primary-element restriction and only that diagram magic action’s saved context

#### Scenario: Diagram-scoped request is submitted
- **WHEN** the user submits an interview turn or explicitly requests suggested updates from the diagram magic action
- **THEN** the provider request contains the current invocation transcript and complete active diagram and diagram Markdown with no primary-element restriction

#### Scenario: Supported edge-scoped invocation starts
- **WHEN** an assistant entry point invokes assistance for an eligible edge
- **THEN** a new invocation starts from the latest persisted connected diagram context plus that edge's identity, endpoints, status, and Markdown as the primary target

#### Scenario: Pending content exists when assistance opens
- **WHEN** the active diagram or relevant Markdown has pending local edits at invocation time
- **THEN** the application flushes those edits and derives the opening snapshot revision from the resulting persisted state

#### Scenario: Pending content exists
- **WHEN** the active diagram or relevant Markdown has pending local edits at invocation time or structured-suggestion time
- **THEN** the application flushes those edits and derives the applicable snapshot revision from the resulting current persisted state

#### Scenario: Durable scope changes during the interview
- **WHEN** persisted in-scope content changes after the invocation opens and the user requests suggested updates
- **THEN** the application refreshes the scoped snapshot, binds the structured request to its current revision, and retains only compatible turns from the current open invocation

#### Scenario: Required context exceeds limits
- **WHEN** the structural context required to interpret the active diagram cannot fit within configured request limits
- **THEN** the application refuses the invocation and explains the exceeded limit rather than silently omitting required structure

For magic invocations, automatic transition at the question limit or an earlier Draw now request SHALL be equivalent to an explicit suggestion request. Recovery SHALL require automatic recovery of the saved session for the exact invoked object and a fresh scope/revision snapshot; a deliberate Start fresh SHALL clear only that object’s session.

### Requirement: Provider-neutral interview and suggestion modes
The assistant service SHALL expose provider-neutral conversational and structured-suggestion modes over the same bounded invocation context. Conversational mode SHALL accept the ordered turns from the current invocation and return assistant prose without diagram operations. Structured-suggestion mode SHALL accept that same invocation transcript and a current revision-bound snapshot and SHALL return only the versioned structured plan required by the operation schema. Provider adapters SHALL disable tools and external mutation authority in both modes, and adding a provider SHALL NOT require provider-specific browser behavior.

#### Scenario: User continues the interview
- **WHEN** the user submits a message while the invocation is in interview mode
- **THEN** the provider returns a conversational answer or focused follow-up with no structured diagram operations

#### Scenario: User requests suggested updates
- **WHEN** the user explicitly asks the current invocation to suggest updates from its context
- **THEN** the provider receives the ordered current-invocation transcript and latest scoped snapshot and returns a correlated structured plan

#### Scenario: Conversation provider emits operations
- **WHEN** a provider returns structured mutations during conversational mode
- **THEN** the service rejects or ignores those mutations and exposes no proposal for approval

For magic invocations, automatic transition at the question limit or an earlier Draw now request SHALL be equivalent to an explicit suggestion request. Recovery SHALL require automatic recovery of the saved session for the exact invoked object and a fresh scope/revision snapshot; a deliberate Start fresh SHALL clear only that object’s session.

### Requirement: Proposal preview and explicit approval
The application SHALL show every valid structured proposal inline in the conversation transcript as a human-readable, outlined `Suggested updates` section grouped by affected diagram and documentation file. The section SHALL identify replacements, additions, connections, composition creation or reuse, Markdown changes, assumptions, and warnings. It SHALL contain a prominent `Approve changes` action and a secondary `Continue interview` action, while dialog close remains available without applying changes. Continuing the interview SHALL invalidate the displayed proposal and return focus to the anchored conversation composer; closing SHALL suspend and preserve the invocation for object-scoped recovery; neither action SHALL mutate project content.

#### Scenario: Valid proposal is previewed
- **WHEN** a provider returns a plan that passes validation
- **THEN** the dialog appends an outlined `Suggested updates` section containing its summary, complete grouped semantic change list, assumptions, warnings, and approval controls without mutating the project

#### Scenario: User continues from a proposal
- **WHEN** the user chooses to continue the interview from a displayed proposal
- **THEN** the proposal card becomes non-approvable, its summary remains available as current-invocation conversation context, and focus returns to the blank bottom composer for another conversational turn

#### Scenario: User closes a proposal
- **WHEN** the user closes the dialog while a proposal is displayed
- **THEN** the proposal loses application authority and the invocation is saved for object-scoped recovery and all diagrams, documentation, tabs, and files remain unchanged

#### Scenario: User rejects a proposal
- **WHEN** the user rejects the displayed candidate by continuing the interview or closes the proposal preview
- **THEN** the candidate is no longer approvable and all diagrams, documentation, tabs, and files remain unchanged

#### Scenario: User approves a current proposal
- **WHEN** the user explicitly approves a valid proposal whose source revision remains current
- **THEN** the application begins coordinated application of exactly the previewed operations

For magic invocations, automatic transition at the question limit or an earlier Draw now request SHALL be equivalent to an explicit suggestion request. Recovery SHALL require automatic recovery of the saved session for the exact invoked object and a fresh scope/revision snapshot; a deliberate Start fresh SHALL clear only that object’s session.

### Requirement: Deep interview with early visualization
Magic-button workflows SHALL ask at most four individual clarification questions per invocation, one at a time, and SHALL transition automatically to structured suggested updates after the fourth answer or earlier when context is sufficient. The initial user request SHALL NOT count as a clarification question. Retries, repairs, resume, and continuing from a preview SHALL NOT reset the question count. The assistant SHALL record remaining gaps as visible assumptions and unresolved items instead of requiring further interview answers. External design-skill interviews retain their existing iterative contract.

#### Scenario: Four answers reach a drawing
- **WHEN** the user answers the fourth clarification question
- **THEN** generation starts automatically without another question or a separate Suggest changes click

#### Scenario: Enough context is available
- **WHEN** the initial request or fewer than four answers supplies sufficient context
- **THEN** the assistant generates suggested updates immediately

#### Scenario: Bundled questions would exceed the budget
- **WHEN** a provider returns multiple questions or asks a fifth question
- **THEN** the service enforces one question at a time and the remaining total budget before displaying the response

#### Scenario: User continues at the limit
- **WHEN** the user requests a refinement after all four questions have been used
- **THEN** the assistant accepts supplied details and regenerates suggestions without asking further clarification questions

#### Scenario: A design slice becomes clear
- **WHEN** enough details settle a useful model slice
- **THEN** magic generates suggestions immediately; external design interviews retain their iterative behavior

#### Scenario: User requests visualization
- **WHEN** the developer requests drawing or suggestions
- **THEN** a typed proposal is generated without further questions

#### Scenario: A material decision is unresolved
- **WHEN** the answer could change structure or a contract
- **THEN** magic asks within its remaining budget or records a visible assumption and unresolved item without declaring build-readiness

### Requirement: In-editor conversational diagram interview
The diagram tool SHALL retain the current invocation decisions and documentation durably while distinguishing conversational input from proposed mutations. It SHALL produce a structured change set automatically under the bounded interview contract or upon Draw now. Closing SHALL save the invocation without applying changes. A subsequent magic action SHALL offer automatic same-object resume of a compatible saved session or a fresh invocation; resume SHALL validate project, scope, protocol, and current source revisions.

#### Scenario: Close and reopen
- **WHEN** the user closes an unfinished interview and later invokes magic for the same scope
- **THEN** the saved work is offered for automatic same-object resume and a new invocation remains available

#### Scenario: Failure retains design work
- **WHEN** generation or application fails
- **THEN** accepted answers, decisions, documentation drafts, and safe diagnostics remain recoverable


#### Scenario: User refines a diagram conversationally
- **WHEN** the user supplies answers and refinements
- **THEN** the same object retains decisions and proceeds to suggestions within the total four-question budget

#### Scenario: User asks for an explanation only
- **WHEN** the user explicitly requests explanation without changes
- **THEN** the assistant answers without generating a mutation proposal

#### Scenario: User reopens the same magic action
- **WHEN** the user reopens magic on the same selected object
- **THEN** that object’s saved context resumes automatically against fresh revisions

#### Scenario: User selects another object
- **WHEN** magic is invoked on a different object
- **THEN** no prior object’s interview context is reused

## ADDED Requirements





### Requirement: Recoverable magic generation and application
All magic workflow failures SHALL leave the editor usable and preserve saved design work. Repairable schema, task-type, reference, and documentation defects SHALL receive at most one automatic full-proposal repair per generation attempt under bounded timeouts. Missing start/end events SHALL be warnings for valid partial BPMN models and repairable completeness diagnostics only when the request requires a complete flow. Failed repair SHALL offer retry from saved context, export, and close; it SHALL NOT require restarting the interview. Unsafe or out-of-scope proposals SHALL remain rejected. No invalid object or operation SHALL become approvable; independent valid groups SHALL remain available for creation. Application failure SHALL restore only the failed dependency group, preserve recovery state, and continue applying independent valid groups.

#### Scenario: Invalid task type
- **WHEN** a provider proposes an unsupported or malformed task type
- **THEN** the system repairs within its budget or presents a recoverable diagnostic without crashing

#### Scenario: Missing start event
- **WHEN** a valid partial process lacks an explicit start event
- **THEN** the system can preview it with a completeness warning

#### Scenario: Complete process lacks a trigger
- **WHEN** the user requests a complete process and its proposed trigger is missing
- **THEN** the system attempts bounded repair and otherwise preserves the work with a recoverable diagnostic

#### Scenario: Provider or browser failure
- **WHEN** a timeout, malformed response, cancellation, browser validation error, or failed application occurs
- **THEN** busy state terminates, recovery actions remain usable, and the exact applied and skipped groups are reported


## MODIFIED Requirements

### Requirement: Endpoint-aware system-flow interview
When designing a BPMN process that crosses service or system boundaries, the interview SHALL ask for the participating systems and relevant service endpoints, including operation or method, logical route or topic, caller, receiver, request and response purpose, authentication or trust boundary when material, success outcome, timeout or retry behavior, and modeled failure path. It SHALL place endpoint detail in the Markdown owned by the calling activity, receiving activity, or message flow while keeping diagram Labels concise.

#### Scenario: Service call lacks an endpoint contract
- **WHEN** the user identifies a service-to-service call but the endpoint or message contract is not documented
- **THEN** the interview asks focused endpoint questions before declaring that part of the BPMN design build-ready

#### Scenario: Endpoint details are confirmed
- **WHEN** the user confirms that an activity calls `PUT /objects/{key}` on an S3-compatible service
- **THEN** the proposal keeps a concise operation-style activity Label, records the endpoint and behavioral details in owned Markdown, and represents the cross-system interaction with a message flow

For magic-button sessions, these behaviors SHALL follow the bounded interview contract: automatic suggestion transition or Draw now replaces the explicit-only transition; closing preserves recovery state. Domain clarification questions count toward the same four-question maximum. Remaining gaps SHALL be recorded as assumptions/unresolved items without declaring the affected contract build-ready. Starting fresh clears only the selected object; reopening its magic action automatically resumes its saved context.

### Requirement: Interview completeness and annotation quality
Conversational design SHALL evaluate each in-scope process for actors, triggers, outcomes, happy path, alternatives, failures, data or message contracts, system boundaries, dependencies, non-functional constraints, acceptance evidence, and implementation status. It SHALL record applicable answers as concise Markdown owned by the relevant diagram, node, or edge and SHALL explicitly identify unresolved decisions rather than silently omitting them.

#### Scenario: Process lacks failure behavior
- **WHEN** the interview defines a happy path but no failure outcome for an external call
- **THEN** the assistant asks for failure behavior or records an explicitly approved unresolved decision before declaring the design ready to build

#### Scenario: Answer applies to one flow
- **WHEN** an answer constrains a specific transition rather than the whole process
- **THEN** the resulting annotation is attached to that edge instead of being duplicated in diagram-level prose

For magic-button sessions, these behaviors SHALL follow the bounded interview contract: automatic suggestion transition or Draw now replaces the explicit-only transition; closing preserves recovery state. Domain clarification questions count toward the same four-question maximum. Remaining gaps SHALL be recorded as assumptions/unresolved items without declaring the affected contract build-ready. Starting fresh clears only the selected object; reopening its magic action automatically resumes its saved context.

### Requirement: Message-edge names and contracts
Every modeled message edge SHALL have a short Name or Label reflecting the function call, command, event, or data being transferred. Its edge-owned Markdown SHALL contain the applicable message contract, including producer and consumer, transport or endpoint, direction, payload purpose and schema or fields, correlation and identity rules, delivery guarantees, security constraints, success acknowledgement, timeout or retry behavior, and failure semantics when applicable.

#### Scenario: Activity sends object data to S3
- **WHEN** a message flow represents an activity storing object data in an S3-compatible system
- **THEN** the edge has a concise name such as `putObject` or `Object data` and its Markdown contains the complete request, response, delivery, security, and failure contract

#### Scenario: Message contract details are incomplete
- **WHEN** a proposed message edge lacks material producer, consumer, payload, transport, delivery, or failure information
- **THEN** the interview asks focused questions or records explicitly approved unresolved items before declaring the edge build-ready

For magic-button sessions, these behaviors SHALL follow the bounded interview contract: automatic suggestion transition or Draw now replaces the explicit-only transition; closing preserves recovery state. Domain clarification questions count toward the same four-question maximum. Remaining gaps SHALL be recorded as assumptions/unresolved items without declaring the affected contract build-ready. Starting fresh clears only the selected object; reopening its magic action automatically resumes its saved context.


## ADDED Requirements

### Requirement: Independent valid diagram objects survive invalid siblings
The assistant SHALL partition proposed mutations into dependency groups, validate each group, and isolate invalid objects with only their dependent operations. Independent valid groups SHALL appear in Suggested updates and SHALL be created upon approval even when another group is invalid. Connections to omitted objects SHALL be skipped rather than leave dangling references. Documentation for skipped objects SHALL remain in saved draft notes. Apply-time failures SHALL roll back only their dependency group and continue with independent groups. The UI SHALL report applied, skipped, and failed objects precisely and allow retry of skipped groups without recreating successful ones. Global authentication, stale-revision, or unsafe-envelope errors SHALL remain recoverable blocking errors; the system SHALL NOT bypass these protections or pretend an unavailable provider produced a diagram.

#### Scenario: One invalid object among valid objects
- **WHEN** one proposed task is invalid while other proposed objects are independently valid
- **THEN** the valid objects remain approvable and are drawn, while the invalid task and connections requiring it are skipped with saved documentation

#### Scenario: One object fails during creation
- **WHEN** an approved object's dependency group fails during staging or application
- **THEN** only that group is restored, independent approved groups continue, and the UI reports exactly what was drawn and skipped

#### Scenario: Retry a skipped object
- **WHEN** the user retries a skipped group after independent groups succeeded
- **THEN** generation uses current revisions and saved object context without duplicating successful objects

## MODIFIED Requirements

### Requirement: Independent proposal validation
The application SHALL treat provider output as untrusted and SHALL validate global request guards and every dependency group before preview and again before application. Validation SHALL confirm schema and request correlation, current source revision, existing references, unique created IDs, permitted BPMN replacements and connections, valid complete Names, configured size and operation limits, and Implementation Status constraints. An operation SHALL NOT modify, replace, delete, relabel, or reconfigure a `locked` element. `new` and `modify` SHALL be supplied as positive authoring hints but SHALL NOT bypass validation.

#### Scenario: Locked node would change
- **WHEN** any operation would change a node whose live status is `locked`
- **THEN** the application rejects the offending dependency group, identifies the protected node, and makes no changes

#### Scenario: Proposal becomes stale
- **WHEN** the diagram or relevant Markdown revision changes after proposal generation and before approval
- **THEN** approval is refused and the user is asked to regenerate the proposal from current context

#### Scenario: Created identifier conflicts
- **WHEN** two proposed elements share an ID or a proposed ID already belongs to an incompatible existing element
- **THEN** validation rejects the offending dependency group and identifies the conflict

For magic proposals, independent valid groups SHALL survive object-level validation or application failures. Global correlation, source revision, authentication, size/envelope security, and manifest guards SHALL still block the request when invalid. Node scope SHALL remain confined to its invoked object and owned composition; group isolation SHALL NOT broaden it.


## MODIFIED Requirements

### Requirement: Coordinated application and recovery
The application SHALL validate and stage all approved diagram, composition, connection, linkage, and Markdown operations before reporting success; SHALL apply live diagram mutations through supported `bpmn-js` services; SHALL use existing confined server operations for composition and file handling; SHALL preserve complete before-state for every affected diagram and Markdown document; and SHALL integrate resulting writes with automatic persistence. If any operation cannot be staged or applied, the application SHALL restore content affected by the failed dependency group, continue independent approved groups, and SHALL report exact applied/skipped results. Successful application SHALL provide coherent per-diagram undo where supported and one assistant-level revert action for the coordinated change.

#### Scenario: Cross-diagram proposal succeeds
- **WHEN** an approved plan replaces a parent task, creates and populates a child composition, and updates related Markdown successfully
- **THEN** every affected diagram and document reflects the previewed state, opens through canonical tab behavior as needed, and enters existing persistence handling

#### Scenario: Operation fails during staging
- **WHEN** any approved operation fails before the coordinated change commits
- **THEN** the application restores the failing group’s affected content to its captured before-state, continues independent groups, and preserves all draft documentation and reports the failing operation

#### Scenario: User reverts an applied proposal
- **WHEN** the user invokes assistant-level revert for the most recently applied coordinated proposal and no conflicting later revision prevents it
- **THEN** the application restores the captured before-state across all affected diagrams and documentation

For magic proposals, independent valid groups SHALL survive object-level validation or application failures. Global correlation, source revision, authentication, size/envelope security, and manifest guards SHALL still block the request when invalid. Node scope SHALL remain confined to its invoked object and owned composition; group isolation SHALL NOT broaden it.


## MODIFIED Requirements

### Requirement: Acute element-scoped mutations
An element-scoped structured proposal SHALL treat the invoked element as the only mutable element in the active parent diagram. It SHALL permit changes to that element's properties and owned Markdown and MAY create or update a composition directly owned or referenced by that element. It SHALL NOT mutate unrelated peer elements in the parent diagram. A diagram-scoped proposal SHALL be required for changes spanning unrelated parent-diagram elements.

#### Scenario: Node interview proposes a peer change
- **WHEN** a node-scoped structured plan attempts to rename, move, connect, disconnect, document, or remove an unrelated peer element in the active diagram
- **THEN** validation rejects the offending dependency group and directs the user to invoke diagram-level assistance for multi-element changes

#### Scenario: Node becomes a subprocess
- **WHEN** a node-scoped interview concludes that the invoked node should reference a subprocess and the structured plan updates that node and populates its directly owned composition
- **THEN** validation permits the selected-node and child-composition operations without broadening mutation authority to peer nodes in the parent diagram

#### Scenario: Diagram assistance coordinates multiple nodes
- **WHEN** a diagram-scoped structured plan changes multiple eligible elements in the active diagram
- **THEN** validation evaluates those operations under the complete-diagram scope

For magic proposals, independent valid groups SHALL survive object-level validation or application failures. Global correlation, source revision, authentication, size/envelope security, and manifest guards SHALL still block the request when invalid. Node scope SHALL remain confined to its invoked object and owned composition; group isolation SHALL NOT broaden it.


## MODIFIED Requirements

### Requirement: Provider-neutral structured proposals
The Rust server SHALL expose a confined assistant-proposal operation backed by a provider-neutral interface and SHALL require the selected provider to return a versioned structured plan containing a summary, assumptions or warnings, and ordered operations from an allowed schema. The first implementation SHALL include an OpenAI Responses API adapter and a deterministic fake provider for tests; adding another provider SHALL NOT require changes to the browser dialog, context schema, plan schema, validators, or executor. The server SHALL reject arbitrary code, shell commands, unrestricted filesystem paths, raw patches, and unsupported operations.

#### Scenario: Provider returns a valid plan
- **WHEN** a configured provider returns a plan conforming to the current operation schema
- **THEN** the server returns the correlated proposal and usage metadata to the browser without applying it

#### Scenario: Provider returns invalid output
- **WHEN** provider output is malformed, exceeds limits, references an unsupported schema version, or contains an unallowed operation
- **THEN** the server rejects it with a redacted actionable error and no changes from rejected groups; independent valid groups remain eligible for preview

#### Scenario: Provider request is cancelled
- **WHEN** the user cancels an in-progress request
- **THEN** the server cancels or abandons the provider operation, releases request resources, and does not return a proposal for application

#### Scenario: Provider is not configured
- **WHEN** the user submits a request without a usable provider and credential configuration
- **THEN** the dialog explains how to configure assistance without exposing or requesting a credential in browser content

For magic proposals, independent valid groups SHALL survive object-level validation or application failures. Global correlation, source revision, authentication, size/envelope security, and manifest guards SHALL still block the request when invalid. Node scope SHALL remain confined to its invoked object and owned composition; group isolation SHALL NOT broaden it.


## ADDED Requirements

### Requirement: Valid component generation before drawing
The assistant SHALL generate components using the advertised modeler capabilities and typed construction requirements, including required properties, hosts, containment, references, and documentation. It SHALL preflight candidates and repair detectable component defects before presenting them as drawable. An invalid component SHALL never be inserted into the diagram. Group isolation SHALL be a recovery fallback after bounded repair fails, not the ordinary generation strategy; valid independent components SHALL still be drawn after approval.

#### Scenario: Component requires a specialized construction
- **WHEN** generation selects a supported task or event with required structural properties
- **THEN** the assistant supplies its required typed construction and validates it before approval or insertion

#### Scenario: Provider generates an invalid component
- **WHEN** preflight finds an invalid component
- **THEN** bounded repair attempts to produce a valid replacement, and an unresolved invalid component is omitted while valid independent components remain drawable
