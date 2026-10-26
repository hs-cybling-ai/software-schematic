## ADDED Requirements

### Requirement: Modeler-derived BPMN proposal coverage
The assistant capability contract SHALL admit every standard BPMN 2.0 diagram entity that the active bundled BPMN modeler can create, replace, attach, connect, update, move, remove, serialize, undo, and restore through supported modeler services. The application SHALL NOT reject a standard BPMN entity solely because Software Schematic does not contain that entity type in a hand-maintained allowlist. The contract SHALL represent required parent, attachment, event-definition, endpoint, and standard semantic properties as typed data and SHALL continue to reject raw XML, executable code, arbitrary filesystem paths, and unregistered vendor extension payloads.

#### Scenario: Assistant proposes a receive task
- **WHEN** a structured proposal creates or replaces an element with the standard BPMN type `bpmn:ReceiveTask`
- **THEN** the proposal is validated and executed using the active modeler's advertised receive-task capability rather than rejected as an unsupported product-specific type

#### Scenario: Assistant proposes a specialized event
- **WHEN** a proposal creates a standard BPMN event whose valid construction requires an attachment or event definition
- **THEN** the capability contract accepts the event type, requires its typed structural data, and applies it through supported modeler services

#### Scenario: Standard BPMN support grows with the bundled modeler
- **WHEN** an upgraded bundled modeler advertises another standard BPMN diagram entity with complete create, preview, apply, undo, and restore support
- **THEN** that entity becomes available to assistant proposals without adding its type to a separate browser or server allowlist

#### Scenario: Provider supplies an unsafe extension payload
- **WHEN** a proposal includes raw XML, executable content, an arbitrary extension element, or a property outside the advertised standard or registered extension capability
- **THEN** validation rejects that payload without narrowing support for standard BPMN entities

### Requirement: Unified assistant capability manifest
The diagram tool SHALL expose one versioned capability manifest that defines operation shapes, standard BPMN entity and connection capabilities, typed property constraints, structural prerequisites, diagram applicability, and preview, apply, undo, and coordinated rollback support. Provider schemas and guidance, server validation, browser preflight, preview descriptions, modeler execution, and conformance tests SHALL derive from or verify against that manifest. A proposal SHALL NOT pass one validation tier and then fail another because those tiers advertise different entity or operation coverage.

#### Scenario: Provider receives structured-generation constraints
- **WHEN** the service requests a structured proposal
- **THEN** the provider receives a schema and concise capability guidance generated from the same manifest used to validate and execute the returned plan

#### Scenario: Runtime tiers disagree
- **WHEN** startup or conformance testing detects different manifest versions, operation shapes, entity capabilities, or property constraints between server and browser
- **THEN** structured assistance is disabled with an actionable compatibility error before project context is sent or a proposal is generated

#### Scenario: Advertised entity lacks lifecycle support
- **WHEN** an entity capability cannot be previewed, applied, undone, or restored through supported services
- **THEN** the compatibility gate fails instead of advertising a partially implemented assistant capability

### Requirement: Structured proposal preflight diagnostics
The application SHALL simulate each correlated proposal against its revision-bound snapshot before preview and SHALL return all detectable proposal-contract errors in one structured diagnostic set. Each diagnostic SHALL include a stable code, human-readable message, affected operation or element when known, severity, whether it is repairable, and machine-readable expected correction when available. The preflight SHALL distinguish an operation that cannot produce valid executable modeler input from a design-quality finding about otherwise valid BPMN.

#### Scenario: Proposal has several repairable defects
- **WHEN** a proposal creates an undocumented activity, creates a message flow without edge-owned Markdown, and references one missing endpoint
- **THEN** preflight returns all three diagnostics together without changing any diagram or document

#### Scenario: Proposal uses valid partial BPMN
- **WHEN** a valid standard BPMN model intentionally uses an implicit start, omits an end event, or represents an incomplete design slice
- **THEN** preflight does not reject it merely for lacking explicit start or end events

#### Scenario: Requested complete process is disconnected
- **WHEN** the user requests a complete connected process and the simulated result contains newly added unreachable activities or no path satisfying the requested trigger and outcome
- **THEN** preflight reports repairable design-completeness diagnostics for the missing connections or requested boundary events

#### Scenario: Proposal cannot be safely executed
- **WHEN** an operation has an unresolved reference, invalid required relationship, duplicate identity, stale revision, locked target, or property value incompatible with the capability manifest
- **THEN** preflight classifies the proposal as invalid and prevents preview approval or application

### Requirement: Bounded automatic proposal repair
When a provider returns a correlated proposal with repairable non-security diagnostics, the service SHALL make one automatic repair attempt using the original request, current snapshot, rejected candidate, current capability manifest, and complete diagnostic set. The repair provider SHALL return a complete replacement proposal rather than a patch, and the application SHALL run the replacement through the same schema, preflight, revision, scope, and security validation before exposing it. Automatic repair SHALL NOT mutate project content or weaken validation rules.

#### Scenario: Automatic repair supplies a missing contract
- **WHEN** the first candidate creates a message flow but omits its required edge-owned Markdown
- **THEN** the service requests one repaired replacement and returns it for preview only if the replacement includes a valid contract and passes complete validation

#### Scenario: Automatic repair replaces an invalid operation
- **WHEN** the candidate uses an operation shape or structural relationship that is inconsistent with the capability manifest but can be represented safely
- **THEN** the repair request identifies the mismatch and requires a full manifest-conforming replacement proposal

#### Scenario: Candidate contains a security violation
- **WHEN** the candidate contains executable code, raw XML, path escape, credential material, or another non-repairable security violation
- **THEN** the service rejects it without returning the unsafe payload to a repair prompt or making it approvable

### Requirement: User-triggered suggestion repair
If automatic repair does not produce a valid proposal, the open assistant invocation SHALL retain an opaque, size-bounded repair record and SHALL show an inline actionable error card containing the summarized diagnostics, a **Fix suggestion** action, and a **Continue interview** action. Activating **Fix suggestion** SHALL request a complete replacement from the current durable snapshot and retained invocation context, then validate it normally. Closing the invocation SHALL discard the repair record, and no rejected candidate SHALL be approvable or mutate project content.

#### Scenario: Automatic repair remains invalid
- **WHEN** the bounded automatic repair attempt fails validation
- **THEN** the dialog shows the combined actionable diagnostics and exposes **Fix suggestion** without losing the current interview

#### Scenario: User fixes the suggestion
- **WHEN** the user activates **Fix suggestion** while the source revision remains current
- **THEN** the service uses the retained repair context to generate a full replacement and shows the normal proposal preview only after that replacement passes validation

#### Scenario: Diagram changes before user-triggered repair
- **WHEN** an affected diagram or document changes after the rejected candidate was generated
- **THEN** the service discards the stale candidate state, refreshes the scoped snapshot, and regenerates against the current revision instead of repairing stale operations

#### Scenario: User continues the interview instead
- **WHEN** the user activates **Continue interview** from a repair error card
- **THEN** the rejected candidate becomes unavailable for approval, the diagnostic summary remains current-invocation context, and the composer returns to interview mode

