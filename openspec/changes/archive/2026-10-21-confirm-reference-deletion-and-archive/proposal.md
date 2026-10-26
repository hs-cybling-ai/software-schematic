## Why

Deleting a reference node currently leaves its target diagram and documentation behind without explaining their ownership. Startup also recreates missing root CMMN package links from files on disk, so an intentionally removed node can return; deletion must remain durable while preserving shared subprocess content.

## What Changes

- Intercept user deletion of BPMN composition references and CMMN Process/Case Task references, including keyboard, context-menu, and multi-selection deletion.
- Show one confirmation with the removed occurrences, their local documentation, resolved targets, and other live callers. Offer Cancel, Remove reference only, and Remove reference and archive unused content.
- Preserve shared target content whenever other references remain; archive only targets with no remaining callers and explicitly selected local documentation.
- Store recoverable archives outside active schematic discovery, with a manifest and explicit restore operation. Permanent deletion is outside this change.
- Persist deliberate removal of automatically discovered package links so reload and discovery cannot silently recreate them. Provide an explicit way to show a retained package link again.
- Coordinate diagram saves, archival, undo/redo, revision conflicts, open tabs, and graph invalidation so partial failures cannot resurrect or lose content.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `software-schematic-editor`: Confirm reference deletion and expose shared ownership, archival, and recovery choices consistently across user deletion entry points.
- `software-schematic-composition`: Define reference-aware recoverable archival, preservation of shared targets, and durable suppression of deleted discovery-generated links.

## Impact

Browser modeler deletion hooks and adapters, `main.js` startup package discovery, server composition/file operations and revision coordination, archive persistence under `.ss/`, active diagram enumeration, graph refresh and reference resolution, and regression tests. Existing authored diagrams and documentation are retained by default. No new external dependency or platform service change is required.
