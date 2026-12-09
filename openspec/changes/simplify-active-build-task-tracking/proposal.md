## Why

The build screen cannot reliably answer what the AI is doing during long runs: checked boxes mean enabled rather than completed, coarse schematic work items hide hours of activity, and the selected historical plan can obscure the running build. Users need a simple, trustworthy task list and an effective way to skip or guide work.

## What Changes

- Default to the actively executing build with an explicit scope, version, and live execution state; keep one active plan per chat session and preserve saved revisions.
- Replace enabled checkboxes, pills, and expanded schematic groups with a compact upload-style queue using separate scheduling switches and per-task verification bars. Only verified completed tasks have checked completion indicators.
- Decompose schematic work items into durable, human-readable implementation steps with stable identifiers, bounded outcomes, and acceptance criteria; show implementation, verification, and finalization work.
- Show the current step, latest factual activity, elapsed time, and last contact, distinguishing activity updates from completed work and disconnected workers.
- Provide plainly labeled Skip task, Restore task, Guide task, and existing pause/MVP controls with persisted requests and visible worker acknowledgment. Skipped work remains incomplete and dependencies remain enforced.
- Use ordinary schematic text links beside task descriptions; put technical scope, evidence, permissions, and history in optional details.
- Update both managed build adapters and runtime APIs so progress and guidance are real persisted execution state rather than UI-only presentation.

## Capabilities

### New Capabilities

- `active-build-task-tracking`: Simple active-build presentation, completion semantics, readable execution steps, live activity, and acknowledged user guidance. This builds on the implemented interactive controls in the completed but unsynced `add-interactive-build-plan-controls` change; it does not recreate that capability under its existing name.

### Modified Capabilities

- `versioned-build-plans`: Add durable execution-step decomposition and truthful task/finalization progress while preserving immutable scope, work-item claims, evidence, and permission authority.
- `diagram-delivery-skills`: Require plan/build adapters to prepare readable granular steps, report current activity and step results, and consume user guidance at checkpoints.

## Impact

Affects `software-schematic-web/src/build-plan.js`, plan selection/polling in `src/main.js`, responsive styles and tests; CLI protocol, runtime persistence, workflow graph serialization, plan/control HTTP and MCP schemas, and managed Codex/Claude delivery skills. Existing plans require backward-compatible loading and explicit legacy progress handling. Saved revisions retain chat ownership, approvals, and evidence; separate chats can execute independently. The Build screen switches chats by name without changing execution. Resuming checks the captured spec and source snapshot before reusing authority. No new external dependency or scope-authority relaxation is intended. The mobile target is the repository's responsive web build screen; no separate native mobile implementation is present in this repository.
