## 1. Reproduce and establish shared contracts

- [x] 1.1 Audit the existing repair change and current working tree; record deterministic reproductions for invalid task, missing start, browser validation, and lost-session failures, verified with failing regression fixtures.
- [x] 1.2 Define versioned magic-session, question/readiness, checkpoint, and error contracts with project/scope/revision identity and idempotency; verify serialization and compatibility fixtures.

## 2. Durable capture and recovery

- [x] 2.1 Implement confined atomic checkpoint storage under `.ss/workflows/magic/` for bounded inputs, decisions, documentation drafts, proposals, and safe diagnostics; verify restart and interrupted-write recovery plus source-manifest exclusion.
- [x] 2.2 Add authenticated save/list/resume/export/delete routes, capacity handling, project/schema validation, and explicit lifecycle retention; verify mismatched projects, corrupt records, capacity exhaustion, and Markdown export.
- [x] 2.3 Persist initial requests and answers before provider calls, and generated draft documentation before application; verify failed writes retain input and prevent dependent operations while allowing export/retry.
- [x] 2.4 Restore saved sessions with fresh snapshots and stale-proposal invalidation; verify replay does not duplicate questions or apply changes twice and expired repair tokens can recover after restart.

## 3. Bounded interview and automatic drawing

- [x] 3.1 Implement structured one-question responses and server-enforced four-question budget with early readiness; verify zero-to-four question paths, bundled/fifth question rejection, and retry/resume budget continuity.
- [x] 3.2 Update browser phases, progress display, Draw now, and automatic generation after the final answer; verify users reach Suggested updates without an extra click and approval still gates mutation.
- [x] 3.3 Replace unlimited Continue interview behavior with user-driven refinements that preserve the question budget; verify regeneration works after four questions and unresolved gaps remain visible.
- [x] 3.4 Add automatic same-object resume/Start fresh, saved/unsaved status, export, and delete controls for BPMN/CMMN magic actions; verify accessible keyboard controls and close/reopen recovery.

## 4. Recoverable generation and application

- [x] 4.1 Audit manifest-supported task generation and classify missing-start diagnostics by partial versus complete process intent; verify invalid types repair safely and valid partial BPMN previews without a hard completeness rejection.
- [x] 4.2 Preserve safe failed candidates, documentation, and diagnostics through the existing single automatic repair; verify exhausted repair exposes Retry drawing/Export/Close with no repeated interview requirement.
- [x] 4.3 Normalize provider, parsing, timeout, cancellation, missing-token, and browser-validation failures; verify all phases terminate with usable controls and late responses cannot replace another session's state.
- [x] 4.4 Integrate durable apply outcomes with staging/rollback and before-state recovery; verify failure restores the failed group while independent valid objects persist and a failed restore never reports success or allows unsafe replay.

## 5. Integration and delivery

- [x] 5.1 Run end-to-end request → at most four questions → preview → approval on BPMN and CMMN, including subprocesses and owned Markdown; verify committed diagrams and docs survive reload.
- [x] 5.2 Run failure/restart integration scenarios covering provider outage, malformed output, repeated invalid proposal, stale revision, disk-write failure, close/reopen, and application rollback; verify no editor crash, lost acknowledged documentation, or falsely reported success.
- [x] 5.3 Reconcile magic-specific explicit-transition, close-discard, deep-interview, endpoint questioning, and recovery documentation while preserving external workflow compatibility; verify docs and spec scenarios match observed behavior.
- [x] 5.4 Run relevant Rust/browser checks and rebuild bundled web assets with the normal project commands; verify generated assets match source and existing unrelated working-tree changes remain intact.

## 6. Object isolation and independent creation

- [x] 6.1 Key durable context by project, diagram, invocation kind, and stable selected object identity; verify reopening the same object resumes automatically and selecting a different object shares no interview context.
- [x] 6.2 Implement dependency-group preflight and previews with skipped-object diagnostics and preserved draft documentation; verify one invalid task does not remove independent valid nodes and dangling connections are omitted.
- [x] 6.3 Implement per-group staging, rollback, serialized revision tracking, and precise outcomes; verify an apply failure leaves independent created objects intact and a retry does not duplicate them.
- [x] 6.4 Reconcile legacy whole-proposal atomicity and ephemeral/fresh-context requirements with object-scoped recovery and valid-subset creation; verify relevant specs, UI wording, and integration fixtures agree.

- [x] 6.5 Tighten capability-derived generation schemas and prompts for task/event construction and required structural fields; verify representative supported components pass preflight and no invalid component reaches insertion.

## Verification evidence

- Rust library suite: 111 tests, run serially. Magic API fixtures exercise BPMN/CMMN automatic drawing after four answers, early drawing, duplicate checkpoint replay, stale checkpoints, provider failure, saved application recovery, and restart/object isolation.
- Browser suite: 104 tests. Regression fixtures cover invalid task salvage, unsafe/stale rejection, dependency ordering, owned subprocesses (including CMMN ProcessTask → BPMN), application/rollback/checkpoint failures, export and retry input retention.
- Storage fixtures cover atomic interrupted-write recovery, project mismatch, capacity exhaustion, oversize failed saves, corrupt-record Markdown export, and unsent composer persistence. Runtime authentication uses the existing authenticated project-runtime contract; recovery data is outside schematic source discovery.
- Live editor smoke test with a temporary fake-provider project: four questions → automatic Suggested updates → approval → reload → task and owned Markdown retained. Reopening the same diagram resumed the saved four-question session; Draw now regenerated directly. This exposed and verified the CMMN CasePlanModel parenting correction.
- Capability-schema fixtures reject unsupported types, preserve valid fragments without a start event, and classify a complete process missing its trigger as repairable. Generated assets rebuilt with the normal npm build, followed by the Rust binary build.
- Strict OpenSpec validation passes. Existing unrelated working-tree changes were retained.

Provider availability and physical disk failures cannot be guaranteed away; they terminate in recovery controls, preserve acknowledged checkpoints, and prevent dependent mutation when a checkpoint cannot be saved.
