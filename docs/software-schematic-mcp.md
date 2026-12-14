# Project-local schematic MCP

The project MCP attaches to the single project daemon and verifies project identity. It supports ordinary local and remote Codex/Dot chat without a required action in the web app.

- `get_project_model`, `get_entity`, `get_neighbors`, and `search_model` inspect the reachable saved model.
- `get_live_sessions` reads controller goals, current tasks, native worker activity, questions, and shared implementation-worker instructions.
- `control_live_session` opens a goal-driven session, adds design scope or goal tasks, starts/stops execution, registers native workers, claims tasks, records activity/results, reconciles node/scope changes, and exchanges controller questions/answers.
- `edit_live_design` previews an outline grouped by node names with specific design-language scope changes. After approval in chat, apply with the preview document revisions to save BPMN/Markdown headlessly. IDs, revisions, and paths are internal tool data, not the approval message.
- `edit_live_design` with `changes: [{"type":"resetBpmnLayout","diagramRef":"<canonical node or diagram reference>"}]` restores default 36×36 events and 50×50 gateways around their existing centers, and automatically recomputes orthogonal edge routes and cardinal docking points around saved shapes and external labels. External labels use the standard 90px width with wrapped text; edge labels are placed after all routes are known, avoiding shapes, other labels, and edge segments. The caller supplies no geometry. Preview and apply use the same revision guards and publication verification as other edits. IDs, semantic XML, Markdown, statuses, and task scopes are preserved; a layout-only reset does not start build work. Missing/invalid geometry, unrouteable endpoints (including self loops), or a diagram exceeding the bounded routing grid fail before saving. `render_live_flow` renders the saved DI waypoints and label bounds for visual verification.
- Add `"reflow":true` to `resetBpmnLayout` to use pinned `bpmn-auto-layout` 2.0.0-alpha.2 to automatically arrange processes and collaborations left to right, separate parallel outcomes, reroute connections, place labels, and fit the pool around its content. This mode moves nodes but transfers only generated geometry into the original XML, preserving semantic content, IDs, Markdown and statuses. It requires Node.js 22.12+ on the service PATH; its embedded helper runs in isolation with a 30-second deadline. Endpoint incoming/outgoing references are populated only on the library’s temporary working copy. Boundary events are positioned on their host activities and their outgoing flows are routed by the engine. Expanded and collapsed subprocesses, including nested subprocesses, are supported. Lanes (including nested lanes), feedback cycles, self-loops and cycles through boundary attachments are supported. Lane membership is preserved and the engine routes return flows. Omit the flag for a size/routing-only reset.
- `get_delivery_capabilities` advertises `automaticBpmnLayout` for the required structural-layout pipeline and `bpmnCollaborationLayout` for multiple pools and message flows.
- BPMN creation and structural node/pool/connection additions or removals in `edit_live_design` automatically run `bpmn-auto-layout` once per affected diagram after the batch, in both preview and apply. There is no opt-out or separate reset requirement. Only generated geometry is transferred, preserving authored semantics and attached Markdown. Engine failures, unsupported diagrams or a missing Node.js runtime reject the complete edit before any diagram, linked CMMN anchor or Markdown is saved. Label/Markdown/status-only updates preserve geometry. The adapter supports multiple processes with separate pools, empty process pools, black-box pools and message flows. Sequence flows stay within one process. Message flows connect activities/events/pools in different pools of the same collaboration; gateway endpoints, within-pool messages and cross-process sequence flows fail before saving. The engine owns all pool, shape, edge and external-label geometry. Boundary events must attach to an activity in the same process. Subprocesses can be expanded or collapsed and may contain nested subprocesses. Boundary events can also attach to subprocesses. Lanes, nested lanes, feedback cycles and self-loops are supported; invalid lane memberships and cross-scope sequence flows fail before saving.
- Publication verification waits up to 120 seconds for exact saved revisions; a large queued refresh can exceed 30 seconds. A timeout means saved-but-unverified, not that saving failed. `verify_live_publication` accepts `documents: [{path, revision}]` and checks disk and the published graph without saving, refreshing, or restarting work. For recovery, read the intended nodes with `get_live_node_definition`, confirm their content, and verify the relevant current `expectedRevisions`. This confirms current publication only; it does not retroactively finish task binding from an earlier failed apply. Never reapply an old edit or bypass a genuine revision mismatch.
- `render_live_flow` returns a saved BPMN SVG artifact, revision, and image content for sharing in chat; rendering never blocks coding.

`build` and web Play use the same `execute` operation. Native host workers implement ready tasks concurrently at Low thinking; the High-thinking controller remains available for design decisions. Goal tasks can be added with `task` without a diagram node. Systems are BPMN pools. Historical plan records are read-only and executable plan mutations return migration guidance.

Open/green means evaluate node Markdown and linked context; in-progress/orange means actual task execution; closed/white means skip until opened or updated. Design-task identity is canonical node plus scope of change. Valid tasks retain their identity through edits; invalid scopes are removed automatically. There are no per-task pause/on-off/skip controls.

HTTP live operations use `/api/runtime/live-sessions` over loopback without authentication. Optional project/generation identity guards reject stale or wrong-project requests; they are not credentials. Native MCP connects directly to its loopback HTTP endpoint without a token handshake. Cold startup allows up to 180 seconds for graph/workflow loading, within the configured 240-second MCP host startup timeout. Workflow state is persisted atomically as a Grafeo snapshot in `.ss/workflows/sessions.grafeo`. No provider credentials, arbitrary executable task payloads, or custom cloud execution integration are stored there. The native host coordinates actual source edits and background-agent lifecycle.

Build goals persist in each live session as `goals` records with stable IDs, status, and previous texts. `addGoal`, repeated `open`, and legacy `setGoal` preserve existing active goals. `listGoals` lists active and historical records. `refocusGoal` updates one explicit active ID; `replaceGoals` supersedes only explicit active IDs; `completeGoal` retains the completed record. `get_live_sessions` and worker claims expose the collection; the legacy `goal` string summarizes all active goals. The Build panel lists active goals and expandable history. Existing single-goal sessions migrate without removing tasks or evidence.

Goals can precede design. `open`/`addGoal` arm unpaused continuous sessions without creating speculative tasks. Verified `edit_live_design` publication binds affected scopes and queues gap evaluation; the worker engine starts ready implementation work without another `execute` request. Explicit pauses remain in force. The Build panel shows waiting for published design when goals exist without scopes/tasks, and the project service remains available while waiting for design.

Codex connects directly to the project daemon using native Streamable HTTP MCP.
The project registration contains a loopback `url`, with no stdio command or
stdio-to-TCP bridge. The endpoint port is saved in `.ss/run/mcp-http-port.json`
and remains stable across daemon restarts. A port collision fails startup rather
than silently moving the registered endpoint.

Run `./ssw` once in the project to start its detached project-wide service.
Later invocations reuse that service. All project threads connect directly to
its native MCP endpoint; no per-thread process is needed. Closing the browser,
terminal, or a chat does not stop the service, and idle time does not shut it down.
Use `./ssw stop` to stop it explicitly. There is no login agent or OS-wide service
installation. `./ssw --no-open` starts/reuses the same service without opening the
browser. Diagnostics are `.ss/run/service.log` and `.ss/run/service-error.log`.

Generated Codex registration requires a live connection at thread startup
(`required = true`, `startup_readiness = "connection"`) and sets
`default_tools_approval_mode = "auto"` for this project-local server, including
newly added tools. Per-tool automatic approvals remain explicit. These transport
settings do not replace design authorization in chat. When migrating an existing
thread from stdio, Codex must reload its MCP registration; an already-closed
stdio transport cannot become an HTTP connection in place.

The legacy `ssw mcp` command remains available for older clients, but generated
Codex configuration does not use it. Interrupted mutations must never be replayed
automatically; read the current model and revisions before retrying a saved edit.

Use `control_live_session` with `action: "deleteQuestion"`, `sessionId`, and `questionId` to remove an obsolete question and its answer-publication tracking. This is idempotent and does not publish or undo documentation, complete tasks, or clear their blockers. The task panel exposes Delete question and Manage questions, including records linked to completed or cancelled tasks. Reanalyze blocked tasks explicitly when appropriate.
