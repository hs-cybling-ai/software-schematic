## ADDED Requirements

### Requirement: Discoverable standard BPMN entity capabilities
The BPMN adapter SHALL expose a versioned description of every standard BPMN 2.0 diagram entity and relationship that its bundled modeler can create, replace, attach, connect, update, move, remove, serialize, undo, and restore through supported public services. Capability discovery SHALL include the typed structural prerequisites and standard properties needed for valid construction and SHALL NOT impose a narrower hand-maintained Software Schematic entity-type allowlist.

#### Scenario: Modeler supports a standard entity
- **WHEN** the bundled modeler can complete the required lifecycle for a standard BPMN diagram entity
- **THEN** the adapter advertises that entity and its construction constraints to the shared capability manifest

#### Scenario: Standard entity requires a parent or attachment
- **WHEN** a lane, boundary event, event subprocess, data association, or another standard entity requires a particular parent, host, or endpoint relationship
- **THEN** the adapter advertises that relationship as typed construction data rather than classifying the entity type itself as unsupported

#### Scenario: Capability cannot be reversed safely
- **WHEN** the modeler can render an entity but cannot create, undo, serialize, or restore it through the coordinated editing boundary
- **THEN** the adapter reports the missing lifecycle capability as a compatibility defect and does not silently claim complete assistant support

### Requirement: Generic typed BPMN modeler mutations
The BPMN adapter SHALL execute manifest-conforming typed mutations for standard BPMN shape, connection, attachment, containment, and property relationships through supported modeler services. It SHALL preserve BPMN semantics and diagram interchange state during serialization and SHALL participate in existing dirty-state, automatic-save, undo, rollback, and assistant-revert behavior without accepting raw XML as a mutation operation.

#### Scenario: Assistant creates a non-task BPMN entity
- **WHEN** an approved typed proposal creates a standard gateway, event, participant, lane, data entity, artifact, or other advertised BPMN diagram entity
- **THEN** the adapter creates it through modeler services with its required relationships and the saved BPMN XML can be reopened successfully

#### Scenario: Assistant creates a specialized connection
- **WHEN** an approved typed proposal connects advertised endpoints with a standard sequence, message, association, data-association, or other advertised BPMN connection
- **THEN** the adapter applies the connection through modeler services and preserves its standard semantic properties and diagram interchange information

#### Scenario: Coordinated operation fails
- **WHEN** any generic BPMN mutation fails during staged application
- **THEN** the adapter reports the correlated failure and the coordinated recovery path restores all affected diagrams and documents

