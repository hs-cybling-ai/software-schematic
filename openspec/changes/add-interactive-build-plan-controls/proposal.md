## Why

Developers cannot currently steer a build from the schematic while seeing its durable task progress, implementation questions, and evidence together. A graph-backed plan panel should make the shortest working MVP visible and controllable, preventing agents from polishing one node or adding features such as replay while essential work waits.

## What Changes

- Store plans, tasks, dependencies, execution controls, node-linked questions, and bounded execution events in the graph database, retaining immutable versioned scope contracts and migrating existing file-backed plans.
- Add a plan panel showing ordered tasks, linked child nodes, running/completed/blocked/disabled states, minimum acceptance criteria, elapsed active time, questions, and verification evidence.
- Reveal and focus the correct schematic diagram when a task or linked child node is clicked, including nested compositions.
- Add acknowledged cooperative pause/resume, task enable/disable, and “Finish MVP and move on” controls enforced by the runtime and consumed by both build adapters.
- Connect task execution events and evidence to node navigation as the MVP tracing surface; expose implementation questions and answers beside their affected nodes.
- Keep optional follow-ups outside the executable queue unless explicitly replanned; never equate skipping with completion or task toggles with permission to modify protected nodes.

## Capabilities

### New Capabilities

- `interactive-build-plan-controls`: Graph-backed visual plan steering, node navigation, execution trace links, questions, and MVP-focused cooperative control.

### Modified Capabilities

- `versioned-build-plans`: Move durable plan authority into the graph while retaining immutable manifests, revision checks, migration compatibility, and separate mutable execution records.

## Impact

Affects Rust delivery protocol, project runtime, graph persistence/query layer, HTTP/MCP plan operations, generated Codex/Claude build adapters, and the web editor's main UI, navigation, and styling. Existing file-backed plans require an idempotent migration. Coordinate with the active `graph-status-modification-policy` change so enabling tasks never bypasses open-item permission or locked-item exclusions. No general observability platform, forced host-process cancellation, autonomous scope expansion, or parallel executor is included.

New plans must be staged safely: persist them paused with all linked tasks disabled before publication. Selecting tasks and explicitly resuming activates only the chosen work, allowing a grant fix to be staged without opening unrelated work.
