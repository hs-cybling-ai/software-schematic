## ADDED Requirements

### Requirement: Reference deletion confirmation
Before user deletion removes a BPMN call activity or externally composed subprocess, a CMMN Process Task, or a CMMN Case Task package reference, the editor SHALL present one accessible confirmation for the complete deletion selection, including references removed through selected containers. Keyboard and context-menu deletion SHALL use the same confirmation. The dialog SHALL identify the occurrences, occurrence-owned documentation, resolved target diagrams and documentation, and remaining callers outside the selection. It SHALL offer Cancel, Remove reference only, and Remove reference and archive unused content, with preservation as the default. Inline subprocesses without an external target SHALL NOT be described as owning an external composition.

#### Scenario: Cancel deletion
- **WHEN** a user deletes a reference and cancels the confirmation
- **THEN** the diagram, documentation, discovery state, and target files remain unchanged

#### Scenario: Delete several references
- **WHEN** a user deletes a selection containing several references to the same target
- **THEN** one dialog groups the shared target, counts remaining callers after the entire selection is removed, and requests one decision

#### Scenario: Retain target content
- **WHEN** the user chooses Remove reference only
- **THEN** selected occurrences are removed durably while their documentation and target content remain, and the dialog explains that retained files do not recreate deleted occurrences

#### Scenario: Shared target is retained
- **WHEN** another occurrence outside the deletion selection still references a selected target
- **THEN** the dialog identifies that caller and prevents archival of the shared target while still allowing removal of the selected occurrences and archival of their unshared local documentation

#### Scenario: Target is missing or unresolved
- **WHEN** a deleted reference has no existing resolved target
- **THEN** the confirmation states that no target content will be archived and permits reference removal without creating a target

### Requirement: Recoverable deletion interaction
The editor SHALL report reference deletion and archival as complete only after durable success. It SHALL preserve or recover the prior state on failure and offer actionable retry or reconciliation. Open editors and pending saves SHALL NOT recreate archived files. Undo and redo of confirmed deletion SHALL coordinate diagram, documentation, archive, and discovery state under current revision checks; conflicting newer content SHALL remain intact. The user SHALL be able to list archives and explicitly restore an archive without overwriting existing content.

#### Scenario: Archive commit fails
- **WHEN** a confirmed deletion cannot durably archive selected content
- **THEN** the previous diagram and content remain available or recoverable and the editor reports failure without claiming deletion succeeded

#### Scenario: Undo archive deletion
- **WHEN** the user undoes a completed archive deletion and affected revisions are unchanged
- **THEN** the removed occurrences, archived content, and prior discovery state are restored together

#### Scenario: Restore conflicts with a newer file
- **WHEN** an undo or archive restore would overwrite newer active content
- **THEN** the operation stops with an explicit conflict and preserves both newer content and archived content
