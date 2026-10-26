## Context

See proposal.md for motivation. The browser currently stores turns in memory, returns generation errors to interview mode, and requires an assistant response plus a separate Suggest changes action before generation. Rust already has typed proposals, semantic preflight, and a single automatic repair attempt; failed repair records are process-local and removed on close or restart. Existing working-tree changes implement the earlier repair proposal and must be audited rather than overwritten.

## Goals / Non-Goals

**Goals:** Make question budgeting enforceable, checkpoint design work before provider calls, and provide a bounded route from request to preview or recoverable error across BPMN and CMMN.

**Non-Goals:** Guarantee provider/network availability, waive semantic validation, apply unapproved changes, or redesign external design interviews. Reliability means failures cannot crash the editor, erase captured work, or erase independent valid changes.

## Decisions

### Server-owned question budget and workflow state

Introduce a versioned magic-session record with opaque ID, project/scope identity, revision, checkpoint sequence, question count (0–4), outstanding question, bounded user inputs, decision summary, documentation drafts, assumptions, proposal outcome, diagnostics, and phase. A structured conversational response contains either one clarification question or readiness to propose. Enforce the budget in the server and UI; freeform prompt guidance alone cannot stop bundled questions. A question is a requested independent clarification, not merely a question-mark count. Provider question payloads must contain one requested detail; reject/regenerate malformed interview output once, then proceed to suggestions with assumptions. Opening descriptions do not consume the budget. Count a question before showing it; retries reuse the same question ID. Persist each answer before starting the next provider call. At four answers, sufficient context, or Draw now, transition directly to generation. Continue from a preview accepts user refinements but does not reset the invocation budget.

Use explicit phases: capturing, interviewing, generating, repairing, preview, applying, applied, recoverable-error, suspended. Every async branch ends in an actionable state; request/session sequence checks discard late cancelled responses. This replaces the current unconditional finally transition back to interview. Approval remains required to commit the preview.

### Project-local durable capture, separate from authored documents

Store records and human-readable Markdown design notes in `.ss/workflows/magic/<opaque-session-id>/` using confined server-derived paths, atomic replacement, flushed writes, checkpoint versions, and the existing authenticated project runtime. Save the initial request, each answer, design summary, and generated documentation before attempting proposal application. Persist generated Markdown as draft material even when the accompanying diagram plan fails validation; unsafe malformed payloads are not saved as executable/applicable candidates. Runtime storage is authoritative; a browser pending-write cache provides emergency export if persistence fails, without silently claiming that work is saved.

Persist bounded user-authored inputs and structured summaries, not unrestricted provider transcripts or copied context corpora. Reject over-limit input before clearing the composer; expose export rather than silently truncate or evict unfinished work. Keep records until explicit deletion, with a bounded capacity that blocks new capture with an actionable save error when full. Applied documentation continues to use normal node/edge/diagram ownership and atomic application; draft notes never become schematic source inputs.

Alternatives: browser-only storage cannot reliably survive cleared storage or move between sessions; saving drafts directly into authored Markdown would mutate design content before approval. Project-local recovery preserves both ownership and approval semantics.

### Recovery is object-scoped and revision-aware

Key sessions by project identity, diagram identity, invocation kind, and stable selected object ID (or diagram identity for diagram magic). Reopening the same magic action automatically restores that object’s session. Another object never receives its answers, question count, documentation, or proposal. Start fresh explicitly resets only the selected object’s session. Close suspends the session and cancels outstanding requests. Resume validates schema/project/scope, refreshes source context, retains questions/decisions/docs, and removes application authority from stale proposals. Old process-local repair tokens are not durable authority: persist safe candidate and diagnostic data in the session, then issue a new scoped token or regenerate after restart. Idempotent checkpoint and apply IDs prevent duplicate answers or commits on replay. Unsupported/corrupt records leave the editor working and offer safe export of readable content.

### Extend existing repair and error handling

Audit the Rust and browser validators and adapter execution against the reported task-type and missing-start cases. Use the current capability manifest to generate supported task types; preserve contract errors, locked elements, scope, and revision protection. Distinguish valid partial-process completeness warnings from complete-process repair requests. Keep one automatic full replacement repair; no unbounded retry loop. Persist repair outcomes before rendering them. If repair fails, keep documentation and provide Retry drawing, Export notes, and Close without more interview requirements.

Convert provider failures, parsing errors, browser validation exceptions, missing tokens, and staging/apply failures to a structured redacted outcome. Each phase has cancellation and a deadline. Reuse coordinated rollback; if restore itself fails, freeze further application, preserve before-state and drafts, and present recovery guidance without falsely reporting success. Verify save acknowledgement before launching dependent generation or commit operations.

## Risks / Trade-offs

- [Incomplete design after four questions] → List assumptions/unresolved items; allow user-supplied refinements without extending questions or declaring incomplete work build-ready.
- [Storage unavailable] → Retain pending input, stop dependent operations, show unsaved status, and offer local Markdown export/retry.
- [Provider keeps producing invalid output] → One automatic repair followed by recoverable error; retain the design so retries do not start over.
- [Durable notes retain private project data] → Local authenticated confined storage, credential redaction, explicit deletion, bounded records, and source-manifest exclusion.
- [Interrupted application] → Per-group before-state capture and rollback plus durable outcome/checkpoint reconciliation; do not automatically replay mutations on resume.

## Migration Plan

1. Reproduce reported failures using deterministic provider fixtures and audit current uncommitted repair work.
2. Add versioned durable magic sessions and checkpoint/export/resume routes alongside existing workflow storage.
3. Add structured question responses and server budget enforcement, then switch magic UI transitions and controls.
4. Extend repair recovery and eliminate thrown-error paths that strand or clear sessions; retain compatibility for non-magic callers.
5. Reconcile conflicting explicit-suggestion, close-discard, endpoint questioning, and fresh-invocation documentation for magic, preserving stricter build-readiness checks and independent external interview behavior.
6. Run focused Rust, browser, and end-to-end failure/restart suites; rebuild bundled web assets through the normal build process.

Rollback disables the new magic entry flow while leaving recovery files readable/exportable. Unknown session versions are rejected without deletion. No persisted diagram format migration is required.

### Dependency-group execution and partial valid output

Replace whole-proposal rejection for local object defects with an explicit dependency graph: each object’s creation, properties, and owned documentation form a group; hosts, compositions, and connections form dependency relationships. Invalid nodes remove their dependent connections and groups; independent nodes remain. Keep global security/revision guards first. Validate/stage groups before preview, show omissions, and approve the exact valid subset. Capture and roll back per-group before-state on apply-time error, then continue independent groups using serialized revision updates. Save per-group outcomes and stable IDs so retry regenerates only missing work. Keep composition creation and its parent linkage together, while its child objects remain independent groups; never strip a required host or make dangling connections. A total provider or storage outage can prevent drawing, but must preserve context and offer recovery rather than crash.

### Prevent invalid components at generation

Construct provider schemas and examples from the shared capability manifest, including subtype-specific required properties and valid parent/host/connection relationships. Validate the projected result before exposing an approvable group. Feed precise construction diagnostics into bounded repair rather than making the user understand BPMN validation terminology. Omission is the final recovery fallback, never an instruction to routinely generate broken objects.
