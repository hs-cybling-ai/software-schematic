## MODIFIED Requirements

### Requirement: Implementation Status
The SSW editor SHALL let a user assign exactly one Implementation Status of `new`, `locked`, `modify`, or `open` to each eligible BPMN or CMMN node or edge. The statuses SHALL mean, respectively, that development must create the represented work/content, must not change the element, is allowed and expected to change the element, or requires explicit user permission before any agent modification. An element with no assigned or recognized status SHALL be treated as `open`. Status SHALL guide agents and SHALL NOT prevent manual editing. The editor SHALL persist recognized non-default status as SSW diagram XML metadata, restore every eligible element's status presentation when the diagram is rendered or rerendered without requiring selection, and include status changes in undo/redo, dirty state, and automatic save. Green `new` and orange `modify` elements SHALL permit automatic development; white `open` elements SHALL require explicit permission before modification; gray `locked` elements SHALL block agent modification and remain readable context.

The automatic/ask/block policy SHALL permit in-scope `new` and `modify` work automatically, require explicit user permission before each proposed modification to an `open` item, and prohibit all agent modifications to `locked` items. Missing or unrecognized status SHALL use the `open` permission rule. Permission SHALL identify the item and bounded proposed changes; scope selection, Play, plan creation, and generic requests to build SHALL NOT count as permission. New changes beyond the approved scope SHALL require another explicit decision. Permission SHALL NOT bypass graph boundaries or revision checks or change the persisted status.

#### Scenario: User selects an eligible element
- **WHEN** the user selects a BPMN or CMMN node or edge in the active editor
- **THEN** the selected-item metadata displays its current status and a textual explanation of its development-scope meaning

#### Scenario: User marks development scope
- **WHEN** the user changes an eligible element from `open` to `new` or `modify`
- **THEN** the model records the status through its command stack, renders it green or orange, marks the diagram dirty, and automatically persists it in diagram XML

#### Scenario: Persisted status is reopened
- **WHEN** a saved BPMN or CMMN diagram containing `new`, `modify`, or `locked` metadata is opened
- **THEN** every eligible element restores the same status, color, and accessible meaning as part of initial canvas rendering before the user selects or otherwise interacts with an element

#### Scenario: Diagram is rerendered from XML
- **WHEN** an open tab reimports its BPMN or CMMN XML after a supported reload, rename, conflict-resolution, or revert workflow
- **THEN** every eligible element's status presentation is rebuilt from the reimported model before further user interaction

#### Scenario: User clears development scope
- **WHEN** the user changes an element from `new` or `modify` to `open`
- **THEN** the saved model removes or normalizes the default status metadata and the element now requires explicit permission before any agent modification

#### Scenario: Unsupported element is selected
- **WHEN** the current selection is a label, unsupported diagram root, or no element
- **THEN** the status control is unavailable and no element status changes

#### Scenario: Open modification awaits explicit permission
- **WHEN** an in-scope open item needs a proposed modification
- **THEN** the workflow explains the item and proposed changes and makes no modification until the user explicitly approves those changes
