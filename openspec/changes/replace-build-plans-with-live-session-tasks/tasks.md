## 1. Durable session and executable task loop

- [x] 1.1 Add unique project/chat session identity, mutable tasks uniquely keyed by canonical node and scope of change, task revisions, attempts, durable controller questions/answers, and evidence to delivery_protocol.rs and workflow_graph.rs; verify repeated starts and runtime restart recover one queue with stable task IDs.
- [x] 1.2 Implement session start/add-scope, task claim/result, and wait-for-work operations in project_runtime.rs and expose them through HTTP/MCP; verify a bounded implementation can write source, submit focused check evidence, and take the next task without creating a plan.
- [x] 1.3 Add the continuous dependency-aware dispatcher with capacity based on available native host background workers (runtime bound 32), real worker acknowledgement, and task-local blockers; verify two independent tasks execute simultaneously and a blocked third task does not halt them.

- [x] 1.4 Add goal-driven controller sessions and the managed task command for direct goal tasks, with optional BPMN system-pool references and attached Markdown configuration context; verify tasks require no fabricated node, survive unrelated design updates, retain IDs on updates, and use the shared worker loop.

## 2. Remote writers and integration

- [x] 2.1 Define authenticated provider registration, capabilities, dispatch, events, cancellation, reconnect, and result operations with source/base provenance and idempotent attempt IDs; verify duplicate messages do not duplicate dispatch or accepted results and wrong-project results are rejected.
- [x] 2.2 Coordinate current task/source results through native host workspaces and existing source tools; verify stale attempts cannot complete newer work and document that native host coordination handles overlapping writes without a custom code-delivery service.
- [x] 2.3 Provide Codex guidance using the existing MCP connection and native workers, including phone/remote chat: verify no web status toggle, Play click, approval click, or browser answer is required to design, authorize, execute, or inspect tasks.
- [x] 2.4 Provide the same host-neutral task loop for Dot using native execution/state-sharing features where available; verify missing native concurrency is reported without requiring custom cloud API setup or a web-app action.
- [x] 2.5 Add durable lease recovery, provider reconnect, native host interruption/reconnect handling and cooperative session stop; verify a disconnected old attempt cannot publish after reassignment and pause is not acknowledged while a remote command remains active.

## 3. Design reconciliation

- [x] 3.1 Connect saved graph/document changes to idempotent targeted task reconciliation; verify every saved authored edit opens the affected node for evaluation, behavioral additions revise/add work, formatting-only changes close with a no-work result, and generated evidence/status writes do not cause loops. Add typed headless design updates for chat-authorized changes and verify human-readable change summaries and automatic evaluation with no browser registered.
- [x] 3.2 Evaluate associated task scopes on node updates, retain valid running/completed tasks with their IDs, remove invalid tasks, add missing scopes, retain historical evidence, and invalidate only actual interface dependents; verify valid in-flight work survives a design edit, invalid scope results are rejected, and unrelated workers keep executing and node deletion does not automatically delete implementation code.
- [x] 3.3 Replace the legacy status/permission model across XML, graph, runtime/MCP, editor, and migration with open/green, in-progress/orange, and closed/white. Verify opening triggers MD/linked-context evaluation, active tasks alone produce orange, already-running documented behavior closes without code tasks, and all current work satisfied closes white. Map legacy new/modify to open and legacy context-only open/locked to closed.
- [x] 3.4 Preserve selected-boundary traversal and group BPMN flows within the existing service; verify closed neighbors remain context-only, shared descendants are deduplicated, and stale attempt results cannot close a newly edited node.
- [x] 3.5 Implement automatic reopen on saved design-skill/Markdown updates and generation-checked lifecycle aggregation across node tasks; verify blocked/queued nodes remain green, another executing task keeps its node orange, manual close revokes authority, and runtime restart reconciles execution status.
- [x] 3.6 Implement correlated controller questions and remote Codex-app/Dot answer exchange; verify the blocked worker takes another ready task, app answers resume affected work without Play, duplicate questions are avoided, and stale answers cannot authorize superseded design.

## 4. Replace guidance and legacy authority

- [x] 4.1 Replace all managed design/plan/build guidance bodies and historical upgrade fixtures with the short coordinator/worker loop; remove old version menus, exhaustive readiness gates, mandatory microsteps, per-action rereads, blanket contract generation, and separate whole-session finalization. Verify generated adapters contain no active obsolete instructions and report customized conflicts accurately.
- [x] 4.2 Add High-thinking controller coordination and Low-thinking concurrent native implementation subagents for Codex/Dot and asynchronous monitoring while design conversation continues; verify the controller asks required questions while the originating worker takes another task, minimal node documentation suffices, unmodeled persistence/failure/hardening work is omitted, and missing execution capability is visible.
- [x] 4.3 Add update --clear-build-plans for the platform-cybling-ai deployment, stopping the old daemon and clearing broken plans/version selectors/Play records with a backup before live-session import; elsewhere migrate legacy records once into current chat sessions using current saved design and compatible evidence, revoke old claims, retain read-only history, and make plan entry points reconcile current tasks; verify neither semantic-version selectors nor old write APIs can activate historical work.

## 5. Live queue and end-to-end delivery

- [x] 5.1 Retain the compact task-list UI while binding it to sessions, multiple actual workers, provider/phase/activity, dispatch failures, dependencies, controller questions, and pause controls; wire Play to start/resume execution and Stop to session-wide cooperative stop, remove executable revision selection and all individual task pause/on-off/skip controls, and verify queued or disconnected work never appears as active coding. Bind the Build tab to the selected node: green queued tasks, orange actual execution, white no current tasks, with completed history retained outside the current-node view.
- [x] 5.2 Demonstrate one live pool session with concurrent native coding, a behavioral documentation edit during execution, rejection of only the obsolete result, successful unaffected integration, execution of the revised task, automatic open/orange/closed lifecycle, no-work closure for already satisfied behavior, a controller question answered through the shared session interface while other work continues, and automatic waiting/resumption without a new plan. Record the run and focused check outcomes; verify the task and chat-design interfaces with no browser session; ordinary remote use requires no custom provider API.
- [x] 5.3 Rebuild bundled web assets and run affected runtime/transport/adapter/UI checks once; verify rollback instructions restore the matching runtime, guidance, and workflow snapshot after workers are quiesced.

## 6. BPMN flow images

- [x] 6.1 Discover and connect the available BPMN-to-image tool through the controller’s rendering capability; verify a large saved multi-node update produces an actual BPMN image in chat with revision and lifecycle colors, without blocking code dispatch or reopening nodes.
- [x] 6.2 Verify unsupported/failed rendering returns a concise limitation and live diagram link while implementation continues; verify the renderer returns the saved image artifact path for chat delivery.

Remote Codex acceptance is not a completion requirement, per developer direction. Completed local native runs and runtime/transport/UI checks provide implementation verification; no actual phone-app or Dot interaction is claimed.
