## 1. Durable graph workflow foundation

- [x] 1.1 Define versioned plan/task/control/question/answer/event contracts, immutable MVP criteria, canonical target links, and control-capability negotiation in the delivery protocol; verify serialization compatibility, payload bounds, and invalid state rejection with focused Rust tests.
- [x] 1.2 Add graph workflow schema and atomic revision-checked mutations through the project's graph persistence layer, adding the required transaction primitive if absent; verify a failed mutation writes neither state nor event and concurrent commands cannot overwrite each other.
- [x] 1.3 Preserve workflow records and task links across schematic graph refresh and exclude workflow updates from scope fingerprints; verify an unrelated schematic edit preserves plan authority and an in-scope edit still makes the plan stale.
- [x] 1.4 Implement idempotent file-to-graph migration and graph-authoritative runtime reads/writes with preserved backup files and explicit conflict diagnostics; verify interrupted retries, duplicate/conflicting imports, graph failure, and unchanged IDs/versions/evidence using legacy fixtures.

## 2. Runtime control and execution protocol

- [x] 2.1 Add shared HTTP/MCP plan detail, control, question/answer, acknowledgment, heartbeat, and event-page operations with project/scope checks; verify equivalent behavior across transports and stale revision responses containing current state.
- [x] 2.2 Implement cooperative pause/resume and restart recovery with requested versus acknowledged states and fresh claim validation; verify pause blocks new claims immediately, acknowledgments are claim-bound, stale workers cannot mutate, and restart never resumes paused work implicitly.
- [x] 2.3 Add enable/disable scheduling independent of task outcome, active-task checkpointing, dependency blocking, and completed-task protection; verify all-disabled plans remain incomplete and enabling cannot bypass open-item permissions or locked exclusions from graph-status-modification-policy.
- [x] 2.4 Add claim-bound MVP handoff instructions and baseline verification gates with non-executable follow-up notes; verify failed acceptance checks prevent completion and replay outside scope cannot enter the queue or generated contracts.
- [x] 2.5 Implement durable node-linked questions, revision-bound answers and acknowledgment, and blocking-task release; verify unanswered blocking questions prevent task continuation while unrelated ready work remains claimable and scope-expanding answers require replanning.

## 3. Build adapter integration

- [x] 3.1 Update generated Codex and Claude build adapters to negotiate control support, check controls at bounded action/check/publication boundaries, heartbeat, checkpoint, and acknowledge pause/disable/MVP requests; verify generated guidance parity and rejection of legacy claims lacking control support.
- [x] 3.2 Teach both adapters to consume immutable baseline criteria, publish focused questions and evidence/events, observe answers, and defer optional refinements; verify representative adapter protocol sequences for successful handoff, failed baseline, and a blocking question.

## 4. Schematic plan panel

- [x] 4.1 Add a selectable plan panel with scope/version, task hierarchy, child links, state labels/icons, acceptance criteria, exclusions, duration/last contact, and evidence; verify rendering of running/completed/disabled/blocked/stale/disconnected states and preserved selection across polling.
- [x] 4.2 Wire revision-checked pause/resume, incomplete-task toggles, and MVP handoff controls with request/acknowledgment feedback; verify conflicts and network failures never show uncommitted success and toggle clicks do not trigger navigation.
- [x] 4.3 Reuse diagram tabs and composition navigation to reveal/select/center primary task or exact child targets and highlight tasks for a selected node; verify nested diagrams, duplicate labels, and missing targets without changing schematic business status.
- [x] 4.4 Add node/task question indicators and answer UI plus an expandable paginated execution timeline with node/evidence links; verify question resolution, blocked-task visibility, event ordering, and bounded page loading.
- [x] 4.5 Verify keyboard operation, text/icon status cues, live control feedback, and usable layout alongside the diagram at supported viewport sizes through focused browser checks.

## 5. End-to-end validation and delivery

- [x] 5.1 Exercise a migrated multi-task plan across runtime restart, graph refresh, two competing clients, pause/resume, active disable, and missing node navigation; verify durable state, single claims, and preserved completion evidence.
- [x] 5.2 Exercise the MVP drift scenario: request handoff while an optional replay idea is present, fail then pass a baseline check, answer a node-linked question, and advance to the next eligible task; verify optional work stays deferred and whole-plan completion requires all required evidence.
- [x] 5.3 Update delivery/MCP/graph documentation with cooperative control limits, graph migration and safe rollback, question semantics, and MVP handoff; run relevant Rust and web checks and the web asset packaging workflow, then verify bundled assets expose the same controls as the source app.

## 6. Safe staging before activation

- [x] 6.1 Persist new plans paused with all tasks disabled, preserve controls on repeated creation, document explicit selection and activation, and verify durable claim refusal and selective activation.
