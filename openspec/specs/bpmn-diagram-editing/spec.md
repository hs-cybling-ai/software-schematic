# BPMN Diagram Editing

## Purpose

Provide local, editable BPMN diagram rendering, mutation tracking, XML persistence, and isolated diagnostics.

## Requirements

### Requirement: BPMN modeler loading
The application SHALL load supported BPMN XML files into an editable `bpmn-js` modeler backed by bundled local assets.

#### Scenario: Valid BPMN file opens
- **WHEN** the user opens a valid supported BPMN XML file
- **THEN** the system renders its diagram in a BPMN modeler with editing controls enabled

#### Scenario: Invalid BPMN file opens
- **WHEN** the BPMN importer rejects the selected file
- **THEN** the system reports the import failure, does not mark the tab dirty, and leaves the source file unchanged

### Requirement: BPMN mutation tracking
The application SHALL mark a BPMN tab dirty when a modeler command changes its diagram and SHALL retain the modeler session while the tab remains open.

#### Scenario: User edits BPMN content
- **WHEN** the user creates, changes, moves, or removes a BPMN element
- **THEN** the tab becomes dirty and the edit remains available when the user switches away from and back to the tab

#### Scenario: BPMN file is only viewed
- **WHEN** the user opens and navigates a BPMN diagram without changing model content
- **THEN** the tab remains clean

### Requirement: BPMN XML export
The application SHALL serialize the current BPMN model to valid BPMN XML through `bpmn-js` before a save is written.

#### Scenario: Edited BPMN diagram is saved
- **WHEN** the native layer requests export from a valid edited BPMN session
- **THEN** the web editor returns serialized BPMN XML corresponding to the current canvas state

#### Scenario: BPMN serialization fails
- **WHEN** `bpmn-js` cannot serialize the current model
- **THEN** the web editor returns a correlated failure and no file write occurs

### Requirement: BPMN editor diagnostics
The application SHALL present import warnings and runtime failures produced by the BPMN adapter without disabling unrelated tabs.

#### Scenario: Import completes with warnings
- **WHEN** `bpmn-js` loads a BPMN file and returns non-fatal warnings
- **THEN** the affected tab makes those warnings available while remaining editable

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
- **THEN** the adapter reports the correlated failure and the coordinated recovery path restores all affected diagrams and documents for the failed dependency group; independent approved magic groups remain applied
