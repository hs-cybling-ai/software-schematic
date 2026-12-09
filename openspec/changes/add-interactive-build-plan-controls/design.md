## Context

See proposal.md for motivation. `project_runtime.rs` currently keeps build records in memory and persists immutable manifest, mutable progress, and evidence JSON files. Claims are sequential and revision checked. `main.js` polls runtime plan summaries every second and renders an overall build status; it already opens composed diagrams and displays implementation contracts. The graph represents saved schematic entities and relationships. No task-linked execution tracing UI was found; this change supplies a bounded event timeline, not a dependency on an assumed tracing service. Existing working-tree changes implement `graph-status-modification-policy` and must remain intact.

## Goals / Non-Goals

**Goals:** Preserve scoped, immutable planning while making execution state durable in the graph, visible in the editor, and steerable through the same runtime contract on both supported hosts. Make stopping optional work and advancing through verified base functionality a first-class action.

**Non-Goals:** Build a general scheduler, distributed trace collector, host process killer, autonomous replanner, or parallel executor. Do not change schematic business statuses to represent execution progress. Do not introduce automatic time-based abandonment or lower acceptance criteria when the developer requests movement.

## Decisions

### 1. Graph authority with immutable plan content and mutable execution records

Add graph records for BuildPlan, BuildTask, BuildControl, BuildQuestion, BuildAnswer, and bounded BuildEvent, with project/plan-scoped IDs. Relationships express HAS_TASK, DEPENDS_ON, TARGETS, HAS_QUESTION, ANSWERS, and event/task correlation. TARGETS uses canonical entity identity and retains diagram path/element ID as a navigation locator; tasks can reference multiple entities, including child compositions. Minimum acceptance criteria and exclusions are captured once in the immutable plan; absent legacy criteria require a bounded baseline established before execution rather than inferred completion.

The runtime remains the sole writer. An accepted mutation commits state, monotonic progress revision, and its event atomically. HTTP and MCP share the same service operations, project checks, scope checks, and revision preconditions. Retain files as compatibility exports or migration inputs, never a second writable authority. Graph refresh must replace only schematic-derived records and preserve workflow records; workflow mutations must not change scope-contract fingerprints. Use a dedicated durable Grafeo workflow snapshot at `.ss/workflows/builds.grafeo`: inspection confirmed the schematic database itself is an in-memory derived snapshot. Build a complete candidate workflow graph, fsync its snapshot, and atomically rename it before publishing runtime state; the single runtime mutex provides revision arbitration. TARGETS references canonical SchematicTarget identity records and current source locators are resolved against the derived schematic graph. This avoids adding disk/WAL dependencies and keeps rebuilds separate from execution authority. If the graph adapter lacks the required atomicity, add that storage primitive before enabling controls rather than doing dual writes.

Alternative: file authority plus a graph projection is simpler but does not satisfy graph-backed durable control without split-brain risk. Replacing immutable task definitions on each toggle would also destroy reproducibility.

### 2. Explicit cooperative control and acknowledgments

Keep plan execution state, requested control, and worker acknowledgment distinct. Pause sets `pause_requested`, blocks further claims immediately, and is acknowledged by the adapter at its next checkpoint, releasing/checkpointing the active claim before `paused` is shown. Resume validates the captured scope, records a new control revision, and resumes only through the normal claim path. A nonresponsive host remains visibly “Pause requested; awaiting worker”; the runtime cannot undo an already-running shell command or stop arbitrary agent edits.

Both adapters check controls before each bounded implementation action, before and after checks or long-running tool calls, and before contracts/completion. Control acknowledgment is bound to the current claim and control revision. A heartbeat reports last contact and active duration; an absent heartbeat shows disconnected/unknown rather than a running animation indefinitely. Restart preserves pause requests, releases invalid execution claims safely, and requires fresh claims without silently resuming paused work. Stale worker writes and double claims are rejected.

Alternative: pausing only between tasks cannot address a drifting active task. OS-level interruption is host-specific and offers no reliable repository recovery contract.

### 3. Toggle scheduling separately from task outcome

Store `enabled` independently of pending/active/complete/failed/stale/blocked state. Disabled incomplete prerequisites block their dependents with a visible explanation. Disabling an active task requests a cooperative checkpoint, retains partial evidence, and leaves it incomplete. Re-enabling restores normal eligibility but grants no extra scope or permission. Completed task evidence is immutable; disable controls for completed work and explain that it is already done. All-disabled work displays “No enabled work,” never “Complete.” Whole-plan completion still requires every required task and its evidence; a genuinely smaller deliverable needs an explicitly versioned replacement plan.

Alternative: treating disabled as complete would conceal missing base functionality and permit invalid integration completion.

### 4. MVP handoff is a constrained instruction, not a completion override

Each task exposes minimum behavior, acceptance checks, and exclusions. “Finish MVP and move on” persists a claim-bound instruction to stop optional additions, finish only the required baseline, run its checks, publish required evidence/contracts, then claim the next enabled dependency-ready item. If the baseline cannot pass, report a specific blocker or question and do not claim success. Optional ideas become non-executable follow-up notes; turning them into work requires explicit replanning. Show active duration and time since last progress so the user can spot drift without inventing an automatic timeout policy.

Alternative: automatic budget cutoffs could abandon necessary work; a manual complete button could manufacture success. Neither is part of MVP.

### 5. One plan panel and contextual node overlays

Extend the existing runtime poll with a revision-based plan detail fetch. Offer a scope/version selector, compact summary and pause/resume action, ordered task rows, linked child nodes, task toggles, MVP action, questions, and expandable events/evidence. Keep row disclosure, task navigation, and toggle actions separate so one click cannot accidentally alter execution. Use text/icons plus color, keyboard-operable controls, accessible labels, and announced control results. Preserve user selection and expanded rows across polls; show connection failures without optimistic success.

Clicking a task targets its primary entity; child links target their exact entity. Reuse diagram tabs, composed-diagram navigation, selection, and centering. Missing/deleted locators show an unresolved link rather than selecting a similarly named node. Node overlays indicate current task and unresolved questions without rewriting business statuses. Selecting a schematic node filters/highlights linked plan items. A task timeline correlates claim, checkpoint, question, control, check, contract, and completion events by plan/task/entity; do not collect prompts, reasoning transcripts, secrets, or full tool output.

### 6. Questions use the same durable protocol

The adapter publishes a bounded question with affected entity IDs, blocking flag, and concise options/context. The UI shows it on task rows and affected nodes and accepts an answer. A blocking question checkpoints that task and prevents its continuation until an answer is observed at the matching revision; unrelated dependency-ready work can proceed after the active claim is safely released. Nonblocking questions do not stop work. Answers cannot authorize new scope or bypass the existing open/locked modification policy; changed scope requires replanning. Persist question, answer, and acknowledgment events for traceability.

## Risks / Trade-offs

- [Schematic refresh deletes workflow records or invalidates itself] → Isolate namespaces, preserve stable links, exclude workflow state from scope hashes, and test refresh during builds.
- [User expects an immediate hard stop] → Display request and acknowledgment separately, expose last contact, and document checkpoint boundaries.
- [Concurrent tabs or hosts overwrite controls] → Compare-and-swap revision checks, atomic events, and conflict responses carrying current state.
- [New UI conflicts with permission-policy work] → Build on its automatic/ask/block rules and test toggles and answers against protected nodes.
- [History grows without bounds] → Bound question payloads and event pages, retain completion evidence, and prune only according to documented workflow retention rules.

## Migration Plan

1. Add versioned workflow graph schema and transactions without changing current plan execution.
2. Import validated legacy manifests, progress, and evidence idempotently by project and plan ID; retain IDs, semantic versions, scope fingerprints, and original evidence. Preserve old files as backups. Reject conflicting duplicates with an actionable diagnostic.
3. Verify record counts and content, record migration completion, then switch the runtime to graph authority. Fail closed if migration or graph access fails; never expose an empty plan list as successful recovery.
4. Enable shared controls and both adapters before exposing UI controls. Old adapters that cannot acknowledge controls must be refused new claims with upgrade guidance.
5. Verify restart, graph refresh, stale scope, and migration retry behavior. Rollback before cutover uses untouched files; after graph writes begin, export and verify current state before any file-based downgrade. Never resume from a stale backup.

### Safe initial scheduling

Create every new plan as a paused draft with every manifest work item in disabledTasks. Save those controls atomically with the plan before exposing it to HTTP/MCP clients. Task selection uses revision-checked SetEnabled controls while paused, followed by an explicit Resume. Repeating plan creation for an unchanged scope returns its current record without implicitly resuming it. Existing saved plans retain their controls. Disabled prerequisites continue to block dependents and disabled work remains incomplete.
