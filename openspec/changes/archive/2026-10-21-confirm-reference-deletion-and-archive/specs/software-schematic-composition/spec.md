## ADDED Requirements

### Requirement: Reference-aware composition archival
Reference removal SHALL distinguish occurrence-owned `docs/<element-id>.md` from target-owned diagram, `main.md`, and element documentation. Explicitly confirmed archival SHALL preserve original bytes and paths in a recoverable archive outside active schematic discovery. The system SHALL archive a resolved target only when a fresh project-wide reference check finds no remaining caller after the selected removal. It SHALL deduplicate targets, handle cycles, preserve independently referenced descendants, and never recursively archive a package subtree merely because its package link is removed. Archive operations SHALL use confined canonical identities, current revisions, and an idempotent operation identity; concurrent edits or reference changes SHALL invalidate stale confirmation. The root anchor SHALL NOT be archived by reference deletion.

#### Scenario: Last caller is removed and archived
- **WHEN** the user confirms archival while removing the last caller of a BPMN composition
- **THEN** the selected occurrence documentation and the target's owned diagram and documentation are archived recoverably, and that target is excluded from active diagram listings and graph discovery

#### Scenario: Another diagram retains a caller
- **WHEN** any other active diagram still calls the target
- **THEN** removing the selected caller preserves the target and its documentation

#### Scenario: Package includes independent descendants
- **WHEN** a removed CMMN package link targets a folder containing child compositions
- **THEN** archival affects only the confirmed target-owned files and preserves child compositions unless separately selected and proven unreferenced

#### Scenario: Caller is added during confirmation
- **WHEN** a new caller or changed file revision appears after the deletion preview
- **THEN** commit rejects the stale preview without removing or archiving content and requires refreshed confirmation

#### Scenario: Repeated commit or interrupted commit
- **WHEN** a commit is retried after an uncertain response or the process restarts during archival
- **THEN** the operation resolves to one committed deletion or a recoverable prior state without duplicate archives or content loss

### Requirement: Deliberate reference removal survives discovery
The application SHALL persist intentional removal of discovery-generated package links by source diagram and canonical target identity. Retaining target files SHALL NOT cause startup, reload, diagram discovery, or graph refresh to recreate a deliberately removed link. Existing authored references in other diagrams SHALL remain unchanged. Retained content SHALL remain explicitly navigable, and the user SHALL be able to restore a suppressed package link deliberately. Archived content SHALL remain outside active discovery until explicitly restored.

#### Scenario: Deleted package link stays deleted
- **WHEN** the user removes a root CMMN package link while retaining the package files and restarts the application
- **THEN** startup does not recreate that link and the retained package remains available through explicit navigation

#### Scenario: Other callers remain visible
- **WHEN** one reference to a shared target is removed
- **THEN** other authored occurrences remain visible and continue to open the shared target

#### Scenario: User restores a retained package link
- **WHEN** the user explicitly requests that a retained package be shown again in its source diagram
- **THEN** the suppression is cleared for that source and target and exactly one package link is restored
